use crate::{automation::Automation, data_root::DataRoot};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const DATABASES: [&str; 2] = ["inventory.sqlite3", "jobs.sqlite3"];
const SETTINGS: [&str; 5] = [
    "automation.json",
    "disable-server-updates",
    "live-preferences.json",
    "editor-catalog.json",
    "disable-editor-updates",
];
const TREES: [&str; 2] = ["packages", "jobs"];
const MANIFEST: &str = "artcraft-backup.json";
const MAX_MANIFEST: u64 = 16 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    server_version: String,
    source: PathBuf,
    #[serde(default)]
    directories: BTreeSet<String>,
    files: BTreeMap<String, FileRecord>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FileRecord {
    size: u64,
    sha256: String,
}

#[derive(Serialize)]
pub struct BackupInfo {
    pub files: usize,
    pub bytes: u64,
    pub source: PathBuf,
    pub server_version: String,
}

#[derive(Serialize)]
pub struct RestoreInfo {
    pub restored: BackupInfo,
    pub previous: Option<PathBuf>,
}

impl Manifest {
    fn info(&self) -> BackupInfo {
        BackupInfo {
            files: self.files.len(),
            bytes: self.files.values().map(|file| file.size).sum(),
            source: self.source.clone(),
            server_version: self.server_version.clone(),
        }
    }
}

pub fn create(root: &Path, destination: &Path) -> Result<BackupInfo> {
    let store = DataRoot::lock(root)?;
    ensure!(store.path.is_dir(), "el almacén de datos no existe");
    let _legacy_lock = store.engine_lock()?;
    let destination = outside(&store, destination)?;
    ensure!(!destination.exists(), "ya existe un archivo con ese nombre");
    let parent = destination
        .parent()
        .context("falta el directorio de destino")?;
    let sqlite = tempfile::tempdir_in(parent)?;
    let mut output = NamedTempFile::new_in(parent)?;
    let mut zip = ZipWriter::new(output.as_file_mut());
    let mut manifest = Manifest {
        format: 1,
        server_version: env!("CARGO_PKG_VERSION").into(),
        source: store.path.clone(),
        directories: BTreeSet::new(),
        files: BTreeMap::new(),
    };

    for name in DATABASES {
        let original = store.path.join(name);
        regular(&fs::symlink_metadata(&original)?)?;
        let db = Connection::open_with_flags(&original, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        let snapshot = sqlite.path().join(name);
        db.backup(MAIN_DB, &snapshot, None)?;
        append(&mut zip, &mut manifest.files, &snapshot, name)?;
    }
    for name in SETTINGS.into_iter().chain(TREES) {
        let path = store.path.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => add_tree(&mut zip, &mut manifest, &store.path, &path)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }

    let record = serde_json::to_vec(&manifest)?;
    ensure!(
        record.len() as u64 <= MAX_MANIFEST,
        "demasiados archivos para el manifiesto de copia"
    );
    zip.start_file(MANIFEST, options())?;
    zip.write_all(&record)?;
    zip.finish()?;
    output.as_file().sync_all()?;
    output
        .persist_noclobber(destination)
        .context("no se pudo publicar la copia sin sobrescribir otro archivo")?;
    Ok(manifest.info())
}

pub fn verify(archive: &Path) -> Result<BackupInfo> {
    let (mut zip, manifest) = open_archive(archive)?;
    for (name, record) in &manifest.files {
        verify_file(&mut zip, name, record, io::sink())?;
    }
    Ok(manifest.info())
}

pub fn restore(root: &Path, archive: &Path, confirmed: bool) -> Result<RestoreInfo> {
    ensure!(confirmed, "confirma la sustitución del almacén");
    let store = DataRoot::lock(root)?;
    let legacy = if store.path.exists() {
        Some(store.engine_lock()?)
    } else {
        None
    };
    let archive = outside(&store, archive)?;
    let (mut zip, manifest) = open_archive(&archive)?;
    ensure!(
        same_path(&manifest.source, &store.path),
        "la copia pertenece a otro directorio de datos: {}",
        manifest.source.display()
    );

    let parent = store.path.parent().context("falta el directorio padre")?;
    let staging = tempfile::Builder::new()
        .prefix(".artcraft-restore-")
        .tempdir_in(parent)?;
    for name in &manifest.directories {
        fs::create_dir_all(staging.path().join(name))?;
    }
    for (name, record) in &manifest.files {
        let path = staging.path().join(name);
        fs::create_dir_all(path.parent().context("ruta de restauración inválida")?)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        verify_file(&mut zip, name, record, &mut file)?;
        file.sync_all()?;
    }
    validate_state(staging.path())?;

    if store.previous.exists() {
        retain_previous(parent, &store.previous)?;
    }
    // The sibling lock stays held while Windows renames the data directory.
    drop(legacy);
    let previous = if store.path.exists() {
        fs::rename(&store.path, &store.previous)
            .context("no se pudo conservar el almacén anterior")?;
        Some(store.previous.clone())
    } else {
        None
    };
    if let Err(error) = fs::rename(staging.path(), &store.path) {
        if previous.is_some() {
            fs::rename(&store.previous, &store.path).with_context(|| {
                format!(
                    "falló la restauración ({error}). El almacén anterior está en {}",
                    store.previous.display()
                )
            })?;
        }
        return Err(error).context("no se pudo activar el almacén restaurado");
    }
    let previous = previous.map(|path| retain_previous(parent, &path).unwrap_or(path));
    Ok(RestoreInfo {
        restored: manifest.info(),
        previous,
    })
}

fn retain_previous(parent: &Path, previous: &Path) -> Result<PathBuf> {
    let folder = tempfile::Builder::new()
        .prefix(".artcraft-previous-")
        .tempdir_in(parent)?;
    let target = folder.path().join("data");
    fs::rename(previous, &target)?;
    let _ = folder.keep();
    Ok(target)
}

fn outside(store: &DataRoot, path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let parent = fs::canonicalize(path.parent().context("destino sin directorio padre")?)?;
    let path = parent.join(path.file_name().context("nombre de copia inválido")?);
    ensure!(
        !parent
            .ancestors()
            .any(|p| same_path(p, &store.path) || same_path(p, &store.previous)),
        "elige un archivo fuera del almacén y de su copia anterior"
    );
    Ok(path)
}

fn same_path(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        left.to_string_lossy().to_lowercase() == right.to_string_lossy().to_lowercase()
    } else {
        left == right
    }
}

fn validate_state(root: &Path) -> Result<()> {
    for (name, query) in DATABASES.into_iter().zip([
        "SELECT app, version, sha256, cli, gui FROM active LIMIT 0",
        "SELECT id, workflow, state, input, steps, artifacts, attempts, recoveries FROM jobs LIMIT 0",
    ]) {
        let db = Connection::open_with_flags(root.join(name), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        let status: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        ensure!(status == "ok", "base de datos de copia dañada: {name}");
        db.prepare(query)?;
    }
    Automation::open(root)?;
    Ok(())
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true)
}

fn regular(metadata: &Metadata) -> Result<()> {
    ensure!(
        metadata.is_file() && !is_link(metadata),
        "la copia solo admite archivos regulares"
    );
    Ok(())
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

fn add_tree(
    zip: &mut ZipWriter<&mut File>,
    manifest: &mut Manifest,
    root: &Path,
    path: &Path,
) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        !is_link(&metadata),
        "se encontró un enlace en el almacén: {}",
        path.display()
    );
    let parts = path
        .strip_prefix(root)?
        .iter()
        .map(|name| name.to_str().context("nombre de archivo inválido"))
        .collect::<Result<Vec<_>>>()?;
    let name = parts.join("/");
    if metadata.is_dir() {
        validate_directory(&name)?;
        manifest.directories.insert(name);
        for item in fs::read_dir(path)? {
            add_tree(zip, manifest, root, &item?.path())?;
        }
    } else {
        regular(&metadata)?;
        append(zip, &mut manifest.files, path, &name)?;
    }
    Ok(())
}

fn append(
    zip: &mut ZipWriter<&mut File>,
    files: &mut BTreeMap<String, FileRecord>,
    path: &Path,
    name: &str,
) -> Result<()> {
    validate_name(name)?;
    zip.start_file(name, options())?;
    files.insert(name.into(), copy_hash(File::open(path)?, zip)?);
    Ok(())
}

fn open_archive(path: &Path) -> Result<(ZipArchive<File>, Manifest)> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let manifest: Manifest = {
        let entry = zip.by_name(MANIFEST)?;
        ensure!(
            entry.compression() == CompressionMethod::Stored && entry.size() <= MAX_MANIFEST,
            "manifiesto de copia inválido"
        );
        let mut reader = entry.take(MAX_MANIFEST + 1);
        serde_json::from_reader(&mut reader)?
    };
    ensure!(manifest.format == 1, "formato de copia incompatible");
    ensure!(
        zip.len() == manifest.files.len() + 1,
        "la copia contiene entradas no declaradas o duplicadas"
    );
    for name in DATABASES {
        ensure!(
            manifest.files.contains_key(name),
            "falta {name} en la copia"
        );
    }
    let mut names = std::collections::HashSet::new();
    let mut size = 0_u64;
    for name in &manifest.directories {
        validate_directory(name)?;
        ensure!(
            names.insert(name.to_lowercase()),
            "nombre de directorio duplicado: {name}"
        );
    }
    for (name, record) in &manifest.files {
        validate_name(name)?;
        ensure!(
            names.insert(name.to_lowercase()),
            "nombre de archivo duplicado: {name}"
        );
        size = size
            .checked_add(record.size)
            .context("tamaño de copia inválido")?;
    }
    Ok((zip, manifest))
}

fn validate_directory(name: &str) -> Result<()> {
    ensure!(
        name.split('/')
            .next()
            .is_some_and(|first| TREES.contains(&first)),
        "directorio fuera de los datos permitidos: {name}"
    );
    if !TREES.contains(&name) {
        validate_name(name)?;
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 32767 && name.split('/').count() <= 256,
        "ruta de copia demasiado larga"
    );
    let mut parts = name.split('/');
    let first = parts.next().context("entrada vacía")?;
    if DATABASES.contains(&first) || SETTINGS.contains(&first) {
        ensure!(parts.next().is_none(), "entrada de copia inválida: {name}");
        return Ok(());
    }
    ensure!(
        TREES.contains(&first),
        "entrada de copia fuera de los datos permitidos: {name}"
    );
    let mut fields = parts.peekable();
    ensure!(fields.peek().is_some(), "falta el nombre del archivo");
    for part in fields {
        let base = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let reserved = matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix).is_some_and(|digit| {
                matches!(
                    digit,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
        ensure!(
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !reserved
                && !part.chars().any(|c| c.is_control()
                    || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')),
            "nombre de archivo de copia inválido: {name}"
        );
    }
    Ok(())
}

fn verify_file(
    zip: &mut ZipArchive<File>,
    name: &str,
    expected: &FileRecord,
    mut output: impl Write,
) -> Result<()> {
    let entry = zip.by_name(name)?;
    ensure!(
        entry.is_file()
            && entry.compression() == CompressionMethod::Stored
            && entry.size() == expected.size
            && entry.compressed_size() == expected.size,
        "tamaño o formato inválido: {name}"
    );
    let actual = copy_hash(entry, &mut output)?;
    if actual.size != expected.size || actual.sha256 != expected.sha256 {
        bail!("SHA-256 incorrecto: {name}");
    }
    Ok(())
}

fn copy_hash(mut source: impl Read, mut destination: impl Write) -> Result<FileRecord> {
    let mut buffer = vec![0; 256 * 1024];
    let mut digest = Sha256::new();
    let mut size = 0_u64;
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let chunk = &buffer[..count];
        destination.write_all(chunk)?;
        digest.update(chunk);
        size += count as u64;
    }
    Ok(FileRecord {
        size,
        sha256: format!("{:x}", digest.finalize()),
    })
}
