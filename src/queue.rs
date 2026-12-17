use crate::{
    catalog::{self, PackageFormat, Release},
    data_root::DataRoot,
    engine::{Installation, Inventory},
    executable::{lock_verified, package_path},
    headless::Headless,
    job_store::JobStore,
    jobs::{Artifact, Job, Step, Workflow, validate_batch},
    snapshot::{Budget, copy_input},
    store::Store,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::Duration,
};

pub(crate) struct Queue {
    root: PathBuf,
    store: JobStore,
}

impl Queue {
    pub(crate) fn start(root: &Path, locks: Arc<(DataRoot, File)>) -> Result<Self> {
        let jobs = root.join("jobs");
        fs::create_dir_all(&jobs)?;
        let store = JobStore::open(root)?;
        let worker_store = JobStore::open(root)?;
        let inventory = Store::open(root)?;
        let releases = catalog::releases()?;
        store.recover()?;
        let worker_root = jobs.clone();
        let state_root = root.to_owned();
        thread::Builder::new()
            .name("headless-worker".into())
            .spawn(move || {
                let _locks = locks;
                Worker {
                    root: worker_root,
                    state_root,
                    store: worker_store,
                    inventory,
                    releases,
                    adapter: Headless,
                }
                .run();
            })?;
        Ok(Self { root: jobs, store })
    }

    pub(crate) fn submit(
        &mut self,
        workflow: Workflow,
        inputs: &[PathBuf],
        automation: bool,
        mut installed: impl FnMut(&str) -> Result<Installation>,
    ) -> Result<Vec<Job>> {
        validate_batch(inputs)?;
        let steps: Vec<Step> = workflow
            .operations()
            .iter()
            .map(|&operation| {
                let app = installed(operation.app())?;
                Ok(Step {
                    operation,
                    version: app.version,
                    cli: app.cli,
                    package_sha256: app.sha256,
                    cli_sha256: app.cli_sha256,
                })
            })
            .collect::<Result<_>>()?;

        let mut staged = Vec::with_capacity(inputs.len());
        let mut jobs = Vec::with_capacity(inputs.len());
        let mut budget = Budget::default();
        for input in inputs {
            let directory = tempfile::Builder::new()
                .prefix("job-")
                .tempdir_in(&self.root)?;
            let id = directory
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .context("identificador de trabajo inválido")?
                .to_owned();
            let target = directory.path().join(steps[0].operation.input_name());
            copy_input(input, &target, steps[0].operation, &mut budget)
                .with_context(|| format!("copia de entrada {}", input.display()))?;
            jobs.push((id, target));
            staged.push(directory);
        }
        let submitted = self.store.insert(workflow, &steps, &jobs, automation)?;
        for directory in staged {
            let _ = directory.keep();
        }
        Ok(submitted)
    }

    pub(crate) fn list(&self, limit: u32) -> Result<Vec<Job>> {
        self.store.list(limit)
    }

    pub(crate) fn show(&self, id: &str) -> Result<Job> {
        self.store.get(id)
    }

    pub(crate) fn cancel(&self, id: &str) -> Result<Job> {
        self.store.cancel(id)
    }

    pub(crate) fn retry(&self, id: &str) -> Result<Job> {
        self.store.retry(id)
    }
}

struct Worker {
    root: PathBuf,
    state_root: PathBuf,
    store: JobStore,
    inventory: Store,
    releases: Vec<Release>,
    adapter: Headless,
}

impl Worker {
    fn run(mut self) {
        loop {
            match self.store.claim() {
                Ok(Some(mut job)) => {
                    if let Err(error) = self.execute(&mut job) {
                        let reason = format!("{error:#}");
                        if let Err(store_error) = self.store.fail(&job.id, &reason) {
                            // Do not run another job if the current state cannot be recorded.
                            eprintln!(
                                "Cola detenida. Reinicia el motor para recuperar {}: {store_error:#}",
                                job.id
                            );
                            break;
                        }
                    }
                }
                Ok(None) => thread::sleep(Duration::from_millis(200)),
                Err(error) => {
                    eprintln!("No se pudo leer la cola: {error:#}");
                    thread::sleep(Duration::from_secs(2));
                }
            }
        }
    }

    fn execute(&self, job: &mut Job) -> Result<()> {
        let directory = self.root.join(&job.id);
        ensure!(
            !job.steps.is_empty() && job.artifacts.len() < job.steps.len(),
            "plan de trabajo inconsistente"
        );
        for index in job.artifacts.len()..job.steps.len() {
            let step = &job.steps[index];
            let input = job
                .artifacts
                .last()
                .map_or(job.input.as_path(), |result| result.path.as_path());
            let Some(attempt) = self.store.start_step(&job.id)? else {
                bail!("trabajo cancelado")
            };
            let (cli, _lease) = self.executable(step)?;
            let work = tempfile::Builder::new()
                .prefix(&format!("step-{}-", index + 1))
                .tempdir_in(&directory)?;
            let path = self
                .adapter
                .run(step, &cli, input, work.path(), || {
                    self.store.cancelled(&job.id)
                })
                .with_context(|| {
                    format!(
                        "paso {}: {} {}",
                        index + 1,
                        step.operation.app(),
                        step.version
                    )
                })?;
            let bytes = fs::metadata(&path)?.len();
            job.artifacts.push(Artifact {
                step: index + 1,
                app: step.operation.app().into(),
                version: step.version.clone(),
                path,
                bytes,
                attempt,
            });
            let complete = index + 1 == job.steps.len();
            ensure!(
                self.store.checkpoint(&job.id, &job.artifacts, complete)?,
                "trabajo cancelado"
            );
            let _ = work.keep();
            #[cfg(feature = "recovery-test")]
            if !complete
                && index == 0
                && std::env::var_os("ARTCRAFT_TEST_PAUSE_AFTER_FIRST").is_some()
            {
                let marker = self.root.join("recovery-test.ready");
                fs::write(marker, &job.id)?;
                let resume = self.root.join("recovery-test.continue");
                while fs::read_to_string(&resume).ok().as_deref() != Some(job.id.as_str()) {
                    thread::sleep(Duration::from_secs(1));
                }
            }
        }
        Ok(())
    }

    fn executable(&self, step: &Step) -> Result<(PathBuf, File)> {
        let release = self
            .releases
            .iter()
            .find(|release| {
                release.app == step.operation.app()
                    && release.version == step.version
                    && [PackageFormat::Zip, PackageFormat::Msi]
                        .iter()
                        .any(|&format| release.digest(format) == step.package_sha256)
            })
            .context("el paso no coincide con el catálogo de paquetes")?;
        let path = package_path(&self.state_root, release, &step.cli, false)?;
        let previous_digest;
        let expected = if let Some(digest) = &step.cli_sha256 {
            Some(digest.as_str())
        } else {
            // Older jobs may use a verified receipt for the same version and binary.
            previous_digest = self
                .inventory
                .history(&release.app)?
                .into_iter()
                .find(|entry| {
                    entry.cli == step.cli
                        && entry.version == step.version
                        && entry.sha256 == step.package_sha256
                        && entry.cli_sha256.is_some()
                })
                .and_then(|entry| entry.cli_sha256);
            previous_digest.as_deref()
        };
        let file = lock_verified(&path, expected)?;
        Ok((path, file))
    }
}
