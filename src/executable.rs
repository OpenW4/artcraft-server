use crate::catalog::Release;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};

const CHILD_SECRETS: [&str; 5] = [
    "ARTCRAFT_AI_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GH_TOKEN",
    "GITHUB_TOKEN",
];

pub(crate) fn scrub_command(command: &mut Command) {
    for key in CHILD_SECRETS {
        command.env_remove(key);
    }
}

#[cfg(windows)]
pub(crate) fn child_environment(overrides: &[(&str, String)]) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut variables: Vec<_> = std::env::vars_os()
        .filter(|(key, _)| {
            !CHILD_SECRETS
                .into_iter()
                .any(|secret| key.to_string_lossy().eq_ignore_ascii_case(secret))
                && !overrides
                    .iter()
                    .any(|(name, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
        })
        .collect();
    variables.extend(
        overrides
            .iter()
            .map(|(name, value)| ((*name).into(), value.as_str().into())),
    );
    variables.sort_by_cached_key(|(key, _)| key.to_string_lossy().to_uppercase());
    let mut block = Vec::new();
    for (key, value) in variables {
        block.extend(key.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

pub(crate) fn managed_directory(root: &Path, parts: &[&str]) -> Result<PathBuf> {
    let mut current = root.to_owned();
    for part in parts {
        ensure!(
            Path::new(part)
                .file_name()
                .is_some_and(|name| name == *part),
            "nombre de directorio administrado inválido"
        );
        current.push(part);
        match fs::create_dir(&current) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        ensure!(
            current.is_dir() && fs::canonicalize(&current)? == current,
            "directorio administrado redirigido: {}",
            current.display()
        );
    }
    Ok(current)
}

pub(crate) fn package_path(
    root: &Path,
    release: &Release,
    path: &Path,
    gui: bool,
) -> Result<PathBuf> {
    let package = root
        .join("packages")
        .join(&release.app)
        .join(&release.version);
    ensure!(
        fs::canonicalize(&package).ok().as_ref() == Some(&package),
        "directorio de paquete ausente o redirigido"
    );
    let metadata = fs::symlink_metadata(path).context("falta el ejecutable administrado")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "el ejecutable administrado es un enlace o punto de reanálisis"
        );
    }
    ensure!(
        metadata.is_file(),
        "el ejecutable administrado no es un archivo regular"
    );
    let path = fs::canonicalize(path)?;
    let filename = if gui { release.gui() } else { release.cli() };
    ensure!(
        path.starts_with(&package)
            && path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(&filename)),
        "ejecutable fuera del paquete administrado de {}",
        release.app
    );
    Ok(path)
}

pub(crate) fn pinned_digest(expected: Option<&str>) -> Result<&str> {
    let expected = expected.context(
        "falta la huella verificada del ejecutable. Reinstala esa versión desde su paquete oficial",
    )?;
    ensure!(
        expected.len() == 64 && expected.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "huella del ejecutable inválida"
    );
    Ok(expected)
}

// The caller keeps the returned handle until Windows has opened the process image.
pub(crate) fn lock_verified(path: &Path, expected: Option<&str>) -> Result<File> {
    let expected = pinned_digest(expected)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        options.share_mode(FILE_SHARE_READ);
    }
    let mut file = options
        .open(path)
        .context("no se pudo abrir el ejecutable para verificarlo")?;
    ensure!(
        hash_reader(&mut file)?.eq_ignore_ascii_case(expected),
        "SHA-256 del ejecutable incorrecto: {}",
        path.display()
    );
    Ok(file)
}

pub(crate) fn hash_file(path: &Path) -> Result<String> {
    hash_reader(File::open(path)?)
}

fn hash_reader(mut file: impl Read) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn verified_lease_rejects_changes_until_release() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("fixture.exe");
        fs::write(&path, b"archivo de ensayo")?;
        let expected = hash_file(&path)?;
        let lease = lock_verified(&path, Some(&expected))?;
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        drop(lease);
        fs::write(&path, b"contenido de ensayo distinto")?;
        assert!(lock_verified(&path, Some(&expected)).is_err());
        assert!(lock_verified(&path, None).is_err());
        Ok(())
    }

    #[test]
    fn children_do_not_inherit_listed_credentials() {
        let mut command = Command::new("unused");
        scrub_command(&mut command);
        for key in CHILD_SECRETS {
            assert!(
                command
                    .get_envs()
                    .any(|(name, value)| name == key && value.is_none())
            );
        }
    }
}
