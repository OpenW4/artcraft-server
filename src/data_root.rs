use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

pub(crate) struct DataRoot {
    pub path: PathBuf,
    pub previous: PathBuf,
    _guard: File,
}

impl DataRoot {
    pub fn lock(path: &Path) -> Result<Self> {
        let path = if path.exists() {
            fs::canonicalize(path)?
        } else {
            let path = std::path::absolute(path)?;
            let parent = path.parent().context("falta el directorio padre")?;
            fs::create_dir_all(parent)?;
            fs::canonicalize(parent)?.join(path.file_name().context("nombre de almacén inválido")?)
        };
        let parent = path
            .parent()
            .context("el almacén no puede ser la raíz del volumen")?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("nombre de almacén inválido")?;
        let guard = lock_file(&parent.join(format!(".{name}.artcraft-lock")))?;
        let previous = parent.join(format!(".{name}.artcraft-previous"));

        // A crash between the two renames leaves the former store in this location.
        if !path.exists() && previous.exists() {
            fs::rename(&previous, &path).context("no se pudo recuperar el almacén anterior")?;
        }
        ensure!(
            !path.exists() || path.is_dir(),
            "el almacén no es un directorio"
        );
        Ok(Self {
            path,
            previous,
            _guard: guard,
        })
    }

    pub fn engine_lock(&self) -> Result<File> {
        lock_file(&self.path.join("server.lock"))
    }
}

fn lock_file(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()
        .context("detén el motor y cierra cualquier otra operación de mantenimiento")?;
    Ok(file)
}

#[cfg(windows)]
pub(crate) fn lock_editor(root: &Path, app: &str) -> Result<File> {
    let root = fs::canonicalize(root)?;
    let directory = crate::executable::managed_directory(&root, &["editor-locks", app])?;
    let guard = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("activation.lock"))?;
    guard.lock()?;
    Ok(guard)
}

/// Creates the store under the same lifecycle lock used by backups and restores.
pub fn prepare_launch_directory(root: &Path) -> Result<()> {
    if !root.is_dir() {
        let store = DataRoot::lock(root)?;
        fs::create_dir_all(store.path)?;
    }
    Ok(())
}
