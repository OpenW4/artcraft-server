use crate::{engine::Installation, jobs::Workflow, queue::Queue};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

const TTL: Duration = Duration::from_secs(600);
const MAX_INPUT: u64 = 128 * 1024 * 1024;

#[derive(Default, Deserialize, Serialize)]
struct Policy {
    read_root: Option<PathBuf>,
}

struct Preview {
    input: NamedTempFile,
    pins: [Installation; 2],
    expires: Instant,
}

pub(crate) struct Automation {
    root: PathBuf,
    policy: Policy,
    previews: HashMap<String, Preview>,
}

impl Automation {
    pub fn open(root: &Path) -> Result<Self> {
        let path = root.join("automation.json");
        let policy = match fs::read(path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).context("política de automatización inválida")?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Policy::default(),
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            root: root.into(),
            policy,
            previews: HashMap::new(),
        })
    }

    pub fn policy(&self) -> Value {
        json!({
            "read_root": self.policy.read_root,
            "write_root": self.root.join("jobs"),
            "workflow": "word-pdf-report",
        })
    }

    pub fn set_root(&mut self, read_root: Option<&Path>) -> Result<Value> {
        let read_root = read_root
            .map(|path| {
                ensure!(
                    path.is_absolute(),
                    "la carpeta de lectura debe ser absoluta"
                );
                let directory = fs::canonicalize(path).context("carpeta de lectura inaccesible")?;
                ensure!(directory.is_dir(), "selecciona una carpeta de lectura");
                ensure!(
                    !directory.starts_with(&self.root),
                    "el almacén del motor queda fuera de la automatización"
                );
                Ok(directory)
            })
            .transpose()?;
        let policy = Policy { read_root };
        let mut staged = NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(&mut staged, &policy)?;
        staged.flush()?;
        staged.as_file().sync_all()?;
        staged.persist(self.root.join("automation.json"))?;
        self.policy = policy;
        self.previews.clear();
        Ok(self.policy())
    }

    pub fn preview(&mut self, path: &Path, pins: [Installation; 2]) -> Result<Value> {
        let allowed = self
            .policy
            .read_root
            .as_ref()
            .context("autoriza primero una carpeta de lectura")?;
        ensure!(path.is_absolute(), "selecciona una ruta DOCX absoluta");
        ensure!(
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("docx")),
            "la entrada debe ser DOCX"
        );
        let path = fs::canonicalize(path).context("entrada inaccesible")?;
        self.check_path(&path, allowed)?;
        self.previews
            .retain(|_, preview| preview.expires > Instant::now());
        ensure!(
            self.previews.len() < 16,
            "hay demasiadas previsualizaciones pendientes"
        );
        let file = open_source(&path)?;
        self.check_path(&handle_path(&file)?, allowed)?;
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file() && metadata.len() <= MAX_INPUT,
            "se requiere un archivo DOCX de hasta 128 MiB"
        );

        let stage = self.root.join("automation-previews");
        fs::create_dir_all(&stage)?;
        let mut snapshot = tempfile::Builder::new()
            .prefix("preview-")
            .suffix(".docx")
            .tempfile_in(stage)?;
        let bytes = io::copy(&mut file.take(MAX_INPUT + 1), &mut snapshot)?;
        ensure!(
            bytes > 0 && bytes <= MAX_INPUT,
            "tamaño de entrada fuera del límite"
        );
        snapshot.as_file().sync_all()?;
        let mut id = [0_u8; 16];
        getrandom::fill(&mut id)
            .map_err(|error| anyhow::anyhow!("no se pudo generar la confirmación: {error}"))?;
        let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        let response = json!({
            "id": id, "input": path, "bytes": bytes,
            "write_root": self.root.join("jobs"),
            "expires_seconds": TTL.as_secs(),
            "steps": [
                {"app": "WordCraft", "version": pins[0].version, "output": "document.pdf"},
                {"app": "PdfCraft", "version": pins[1].version, "output": "pdf-report.json"}
            ]
        });
        self.previews.insert(
            id,
            Preview {
                input: snapshot,
                pins,
                expires: Instant::now() + TTL,
            },
        );
        Ok(response)
    }

    fn check_path(&self, input: &Path, allowed: &Path) -> Result<()> {
        ensure!(
            input.starts_with(allowed) && !input.starts_with(&self.root),
            "entrada fuera de la carpeta autorizada"
        );
        Ok(())
    }

    pub fn execute(&mut self, queue: &mut Queue, id: &str, confirm: bool) -> Result<Value> {
        ensure!(confirm, "se requiere confirmación explícita");
        ensure!(
            self.policy.read_root.is_some(),
            "automatización deshabilitada"
        );
        let preview = self
            .previews
            .remove(id)
            .context("previsualización inexistente, revocada o ya consumida")?;
        ensure!(
            preview.expires > Instant::now(),
            "previsualización caducada"
        );
        let jobs = queue.submit(
            Workflow::WordPdfReport,
            &[preview.input.path().into()],
            true,
            |app| Ok(preview.pins[usize::from(app == "pdfcraft")].clone()),
        )?;
        Ok(serde_json::to_value(jobs)?)
    }

    pub fn status(&self, queue: &Queue, id: &str) -> Result<Value> {
        ensure!(
            self.policy.read_root.is_some(),
            "automatización deshabilitada"
        );
        let job = queue.show(id)?;
        ensure!(
            job.automation,
            "el trabajo no pertenece a la automatización"
        );
        Ok(serde_json::to_value(job)?)
    }
}

fn open_source(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ
    }
    Ok(options.open(path)?)
}

#[cfg(windows)]
fn handle_path(file: &File) -> Result<PathBuf> {
    use std::{
        ffi::OsString,
        os::windows::{ffi::OsStringExt, io::AsRawHandle},
    };
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buffer = vec![0; 32768];
    // A null flags value returns the normalized DOS path for the already open handle.
    let count = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    };
    ensure!(
        count > 0 && (count as usize) < buffer.len(),
        "no se pudo fijar la ruta real de la entrada"
    );
    Ok(OsString::from_wide(&buffer[..count as usize]).into())
}

#[cfg(not(windows))]
fn handle_path(_: &File) -> Result<PathBuf> {
    anyhow::bail!("la automatización de archivos requiere Windows")
}
