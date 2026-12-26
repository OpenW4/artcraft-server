pub(crate) fn status() -> serde_json::Value {
    #[cfg(all(windows, target_arch = "x86_64"))]
    return windows::status();
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    serde_json::json!([])
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) use windows::{request_update, schedule};

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use crate::{
        catalog::{self, PackageFormat, Release, valid_digest, version_key},
        data_root::DataRoot,
        engine::{Installation, Inventory},
        packages,
        store::Store,
    };
    use anyhow::{Context, Result, ensure};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use std::{
        collections::BTreeMap,
        fs::File,
        io::Write,
        path::{Path, PathBuf},
        process::Command,
        sync::{Arc, Mutex},
        thread,
        time::Duration,
    };

    static STATUS: Mutex<BTreeMap<String, Value>> = Mutex::new(BTreeMap::new());

    pub(super) fn status() -> Value {
        json!(
            STATUS
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .values()
                .collect::<Vec<_>>()
        )
    }

    fn report(app: &str, phase: &str, progress: u8, error: Option<String>) {
        STATUS
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                app.to_owned(),
                json!({"app": app, "phase": phase, "progress": progress, "error": error}),
            );
    }

    fn reserve(app: &str) -> bool {
        let mut status = STATUS.lock().unwrap_or_else(|error| error.into_inner());
        if status.get(app).is_some_and(|item| {
            matches!(
                item["phase"].as_str(),
                Some("checking" | "updating" | "waiting")
            )
        }) {
            return false;
        }
        status.insert(
            app.into(),
            json!({"app": app, "phase": "checking", "progress": 0}),
        );
        true
    }

    pub(crate) fn request_update(
        root: &Path,
        locks: Arc<(DataRoot, File)>,
        app: &str,
        version: &str,
        format: Option<PackageFormat>,
        source: Option<PathBuf>,
    ) -> Result<Value> {
        let catalog = catalog::releases(root)?;
        let release = catalog
            .into_iter()
            .find(|item| item.app.eq_ignore_ascii_case(app) && item.version == version)
            .context("la versión solicitada no figura en el catálogo verificado")?;
        let store = Store::open(root)?;
        let before = store
            .active(&release.app)?
            .context("instala la aplicación antes de actualizarla")?;
        ensure!(
            version_key(&release.version)? > version_key(&before.version)?,
            "la versión solicitada debe ser posterior a la activa"
        );
        ensure!(
            !before.version.contains("+local.") || release.is_local(),
            "esta aplicación requiere un paquete compatible con ArtCraft Server"
        );
        let format = if release.is_local() {
            PackageFormat::Zip
        } else {
            format.unwrap_or(before.format)
        };
        ensure!(
            !release.digest(format).is_empty(),
            "el formato no tiene SHA-256 verificado"
        );
        if let Some(path) = &source {
            ensure!(
                path.is_absolute() && path.is_dir(),
                "indica una carpeta de paquetes válida"
            );
        }
        let source = if source.is_none() {
            let cache = root.join("editor-packages");
            if cache.join(release.asset(format)).is_file() {
                Some(cache)
            } else if release.is_local() {
                return Ok(json!({"accepted": false, "needs_source": true}));
            } else {
                None
            }
        } else {
            source
        };
        if store
            .pending_editor_updates()?
            .iter()
            .any(|(app, _, _)| app == &release.app)
        {
            return Ok(json!({"accepted": false}));
        }
        if !reserve(&release.app) {
            return Ok(json!({"accepted": false}));
        }
        let root = root.to_owned();
        let app = release.app.clone();
        match thread::Builder::new()
            .name(format!("update-{app}"))
            .spawn(move || {
                let _locks = locks;
                let result = (|| -> Result<()> {
                    let mut store = Store::open(&root)?;
                    let staged =
                        packages::stage(&root, &release, format, source.as_deref(), |progress| {
                            report(&release.app, "updating", progress, None);
                        })?;
                    store.save_editor_update(&release.app, &before, &staged)?;
                    wait_for_activation(&root, &mut store, vec![(release.clone(), before, staged)]);
                    Ok(())
                })();
                if let Err(error) = result {
                    report(&release.app, "failed", 0, Some(format!("{error:#}")));
                }
            }) {
            Ok(_) => Ok(json!({"accepted": true})),
            Err(error) => {
                report(&app, "failed", 0, Some(error.to_string()));
                Err(error.into())
            }
        }
    }

    #[derive(Deserialize)]
    struct Published {
        tag_name: String,
        draft: bool,
        prerelease: bool,
        assets: Vec<Asset>,
    }

    #[derive(Deserialize)]
    struct Asset {
        name: String,
        state: String,
        digest: Option<String>,
    }

    fn latest(trusted: &Release) -> Result<Option<Release>> {
        let system = std::env::var_os("SystemRoot").context("SystemRoot no está definido")?;
        let response = Command::new(PathBuf::from(system).join(r"System32\curl.exe"))
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--connect-timeout",
                "8",
                "--max-time",
                "20",
                "--max-filesize",
                "2097152",
                "--header",
                "Accept: application/vnd.github+json",
                "--user-agent",
                "ArtCraft-Server",
            ])
            .arg(format!(
                "https://api.github.com/repos/{}/{}/releases/latest",
                trusted.owner, trusted.app
            ))
            .output()?;
        ensure!(response.status.success(), "catálogo oficial inaccesible");
        let published: Published = serde_json::from_slice(&response.stdout)?;
        let Some(version) = published.tag_name.strip_prefix('v') else {
            return Ok(None);
        };
        if published.draft
            || published.prerelease
            || version.contains('+')
            || version_key(version).is_err()
        {
            return Ok(None);
        }
        let mut release = Release {
            version: version.into(),
            sha256: String::new(),
            msi_sha256: String::new(),
            ..trusted.clone()
        };
        let digest = |format| {
            published
                .assets
                .iter()
                .find(|asset| asset.state == "uploaded" && asset.name == release.asset(format))
                .and_then(|asset| asset.digest.as_deref()?.strip_prefix("sha256:"))
                .filter(|value| valid_digest(value))
                .map(str::to_ascii_lowercase)
        };
        let Some(zip) = digest(PackageFormat::Zip) else {
            return Ok(None);
        };
        release.msi_sha256 = digest(PackageFormat::Msi).unwrap_or_default();
        release.sha256 = zip;
        Ok(Some(release))
    }

    fn remember(root: &Path, release: &Release) -> Result<()> {
        let mut catalog = catalog::releases(root)?;
        if catalog
            .iter()
            .any(|item| item.app == release.app && item.version == release.version)
        {
            return Ok(());
        }
        let built = catalog::bundled()?;
        catalog.retain(|item| {
            !built
                .iter()
                .any(|row| row.app == item.app && row.version == item.version)
        });
        catalog.push(release.clone());
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut file, &catalog)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(root.join("editor-catalog.json"))?;
        Ok(())
    }

    fn in_use(executable: &Path) -> Result<bool> {
        let expected = executable.canonicalize()?;
        let filename = expected
            .file_name()
            .context("nombre de ejecutable ausente")?;
        use std::os::windows::ffi::OsStringExt;
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::{
            Foundation::{
                ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE,
            },
            System::Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            System::Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        };
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            ensure!(
                snapshot != INVALID_HANDLE_VALUE,
                "no se pudo comprobar si el editor está abierto"
            );
            let snapshot = OwnedHandle::from_raw_handle(snapshot);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            ensure!(
                Process32FirstW(snapshot.as_raw_handle(), &mut entry) != 0,
                "no se pudo enumerar los procesos"
            );
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = std::ffi::OsString::from_wide(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case(filename) {
                    let process =
                        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                    if process.is_null() {
                        if GetLastError() != ERROR_INVALID_PARAMETER {
                            return Ok(true);
                        }
                    } else {
                        let process = OwnedHandle::from_raw_handle(process);
                        let mut image = vec![0_u16; 32768];
                        let mut len = image.len() as u32;
                        if QueryFullProcessImageNameW(
                            process.as_raw_handle(),
                            0,
                            image.as_mut_ptr(),
                            &mut len,
                        ) == 0
                        {
                            return Ok(true);
                        }
                        let path =
                            PathBuf::from(std::ffi::OsString::from_wide(&image[..len as usize]));
                        if path
                            .canonicalize()?
                            .as_os_str()
                            .eq_ignore_ascii_case(expected.as_os_str())
                        {
                            return Ok(true);
                        }
                    }
                }
                if Process32NextW(snapshot.as_raw_handle(), &mut entry) == 0 {
                    ensure!(
                        GetLastError() == ERROR_NO_MORE_FILES,
                        "enumeración de procesos incompleta"
                    );
                    return Ok(false);
                }
            }
        }
    }

    fn prepare(
        root: &Path,
        store: &Store,
        trusted: &Release,
    ) -> Result<Option<(Release, Installation, Installation)>> {
        let Some(active) = store.active(&trusted.app)? else {
            return Ok(None);
        };
        // Local builds integrate the panel's preferences and are updated explicitly.
        if active.version.contains("+local.") {
            return Ok(None);
        }
        let Some(remote) = latest(trusted)? else {
            return Ok(None);
        };
        let catalog = catalog::releases(root)?;
        let release = catalog
            .iter()
            .find(|item| item.app == remote.app && item.version == remote.version)
            .unwrap_or(&remote);
        if version_key(&release.version)? <= version_key(&active.version)?
            || release.digest(active.format).is_empty()
        {
            return Ok(None);
        }
        let staged = packages::stage(root, release, active.format, None, |progress| {
            report(&release.app, "updating", progress, None);
        })?;
        remember(root, release)?;
        Ok(Some((release.clone(), active, staged)))
    }

    pub(crate) fn schedule(root: &Path, locks: Arc<(DataRoot, File)>) {
        let root = root.to_owned();
        thread::spawn(move || {
            let _locks = locks;
            if let Err(error) = run(&root) {
                eprintln!("Actualización de editores: {error:#}");
            }
        });
    }

    fn run(root: &Path) -> Result<()> {
        let mut store = Store::open(root)?;
        let mut pending = Vec::new();
        let catalog = catalog::releases(root)?;
        for (app, previous, staged) in store.pending_editor_updates()? {
            let Some(release) = catalog
                .iter()
                .find(|entry| entry.app == app && entry.version == staged.version)
            else {
                store.clear_editor_update(&app, &staged)?;
                continue;
            };
            if !reserve(&app) {
                continue;
            }
            let packages = packages::ManagedPackages(root.to_owned());
            use crate::engine::Packages;
            if let Err(error) = packages.verify(&staged, release) {
                store.clear_editor_update(&app, &staged)?;
                report(&app, "failed", 0, Some(format!("{error:#}")));
                continue;
            }
            pending.push((release.clone(), previous, staged));
        }
        activate_ready(root, &mut store, &mut pending);
        let mut seen = std::collections::HashSet::new();
        for trusted in catalog::bundled()? {
            if root.join("disable-editor-updates").exists() {
                break;
            }
            if !seen.insert(trusted.app.clone()) {
                continue;
            }
            if pending
                .iter()
                .any(|(candidate, _, _)| candidate.app == trusted.app)
                || !reserve(&trusted.app)
            {
                continue;
            }
            match prepare(root, &store, &trusted) {
                Ok(Some(update)) => {
                    store.save_editor_update(&update.0.app, &update.1, &update.2)?;
                    pending.push(update);
                    activate_ready(root, &mut store, &mut pending);
                }
                Ok(None) => {
                    let mut status = STATUS.lock().unwrap_or_else(|error| error.into_inner());
                    if status
                        .get(&trusted.app)
                        .is_some_and(|item| item["phase"] == "checking")
                    {
                        status.remove(&trusted.app);
                    }
                }
                Err(error) => report(&trusted.app, "failed", 0, Some(format!("{error:#}"))),
            }
        }
        wait_for_activation(root, &mut store, pending);
        Ok(())
    }

    fn wait_for_activation(
        root: &Path,
        store: &mut Store,
        mut pending: Vec<(Release, Installation, Installation)>,
    ) {
        while !pending.is_empty() {
            activate_ready(root, store, &mut pending);
            if !pending.is_empty() {
                thread::sleep(Duration::from_millis(500));
            }
        }
    }

    fn activate_ready(
        root: &Path,
        store: &mut Store,
        pending: &mut Vec<(Release, Installation, Installation)>,
    ) {
        pending.retain(|(release, before, staged)| {
            let result: Result<Option<bool>> = (|| {
                let _launch = crate::data_root::lock_editor(root, &release.app)?;
                let current = store.active(&release.app)?;
                if current.as_ref() == Some(staged) {
                    return Ok(Some(true));
                }
                if current.as_ref() != Some(before) {
                    return Ok(Some(false));
                }
                if in_use(&before.gui)? {
                    return Ok(None);
                }
                store
                    .activate_if(&release.app, staged, Some(before))
                    .map(Some)
            })();
            if !matches!(result, Ok(None))
                && let Err(error) = store.clear_editor_update(&release.app, staged)
            {
                report(&release.app, "failed", 0, Some(format!("{error:#}")));
                return false;
            }
            match result {
                Ok(None) => {
                    report(&release.app, "waiting", 100, None);
                    true
                }
                Ok(Some(true)) => {
                    report(&release.app, "complete", 100, None);
                    false
                }
                Ok(Some(false)) => {
                    report(&release.app, "superseded", 100, None);
                    false
                }
                Err(error) => {
                    report(&release.app, "failed", 0, Some(format!("{error:#}")));
                    false
                }
            }
        });
    }

    #[test]
    fn an_active_local_build_does_not_report_an_update_warning() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut store = Store::open(root.path())?;
        let app = "pinned-editor";
        let local = Installation {
            version: "1.0.0+local.1".into(),
            sha256: "a".repeat(64),
            cli: "editor-cli.exe".into(),
            gui: "editor.exe".into(),
            format: PackageFormat::Zip,
            cli_sha256: None,
            gui_sha256: None,
        };
        store.activate(app, &local)?;
        let trusted = Release {
            owner: "invalid-test-owner".into(),
            app: app.into(),
            version: "2.0.0".into(),
            sha256: "b".repeat(64),
            msi_sha256: String::new(),
        };
        assert!(prepare(root.path(), &store, &trusted)?.is_none());
        assert!(!STATUS.lock().unwrap().contains_key(app));
        assert_eq!(store.active(app)?.unwrap().version, local.version);
        Ok(())
    }

    #[test]
    fn activation_waits_for_a_running_editor_and_retains_its_receipt() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().canonicalize()?;
        let mut store = Store::open(&root)?;
        let process = std::env::current_exe()?;
        let app = process.file_stem().unwrap().to_string_lossy().into_owned();
        let receipt = |version: &str, cli: &str| Installation {
            version: version.into(),
            sha256: version.into(),
            cli: cli.into(),
            gui: process.clone(),
            format: PackageFormat::Zip,
            cli_sha256: None,
            gui_sha256: None,
        };
        let before = receipt("1.0.0", "old.exe");
        let staged = receipt("1.0.1", "new.exe");
        store.activate(&app, &before)?;
        let release = Release {
            owner: "test".into(),
            app: app.clone(),
            version: staged.version.clone(),
            sha256: staged.sha256.clone(),
            msi_sha256: String::new(),
        };
        let mut pending = vec![(release, before.clone(), staged.clone())];
        store.save_editor_update(&app, &before, &staged)?;
        let mut store = Store::open(&root)?;
        assert_eq!(store.pending_editor_updates()?.len(), 1);
        activate_ready(&root, &mut store, &mut pending);
        assert_eq!(pending.len(), 1);
        assert_eq!(store.active(&app)?.unwrap().cli, before.cli);
        assert!(store.activate_if(&app, &staged, Some(&before))?);
        assert!(!store.activate_if(&app, &staged, Some(&before))?);
        let history = store.history(&app)?;
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].cli, before.cli);
        Ok(())
    }
}
