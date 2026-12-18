use crate::{catalog::Release, process_group::ProcessGroup};
use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

pub(crate) fn unpack(
    msi: &Path,
    destination: &Path,
    log: &Path,
    release: &Release,
) -> Result<(PathBuf, PathBuf)> {
    let windows = env::var_os("SystemRoot").context("SystemRoot no está definido")?;
    let mut command = Command::new(PathBuf::from(windows).join(r"System32\msiexec.exe"));
    command
        .arg("/a")
        .arg(msi_path(msi)?)
        .args(["/qn", "/norestart", "/L*v"])
        .arg(msi_path(log)?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let property = format!("TARGETDIR=\"{}\"", msi_path(destination)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Windows Installer expects the quotes around the property value.
        command.raw_arg(property).creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    command.arg(property);

    let group = ProcessGroup::new()?;
    let mut child = command
        .spawn()
        .context("no se pudo iniciar Windows Installer")?;
    if let Err(error) = group.attach(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let Some(status) = child.wait_timeout(Duration::from_secs(300))? else {
        #[cfg(windows)]
        drop(group);
        child.wait()?;
        bail!(
            "la preparación MSI excedió 300 segundos. Registro: {}",
            log.display()
        );
    };
    ensure!(
        status.success(),
        "Windows Installer terminó con {status}. Registro: {}",
        log.display()
    );
    let cli = find_cli(destination, &release.cli())?;
    let gui = cli.with_file_name(release.gui());
    ensure!(
        gui.is_file(),
        "el MSI no contiene la interfaz junto a la CLI"
    );
    ensure!(
        !fs::symlink_metadata(&gui)?.is_symlink(),
        "ejecutable GUI MSI inválido"
    );
    Ok((cli, gui))
}

fn msi_path(path: &Path) -> Result<String> {
    let text = path.to_str().context("ruta MSI no UTF-8")?;
    ensure!(!text.contains('"'), "ruta MSI inválida");
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return Ok(format!(r"\\{unc}"));
    }
    Ok(text.strip_prefix(r"\\?\").unwrap_or(text).to_owned())
}

fn find_cli(root: &Path, filename: &str) -> Result<PathBuf> {
    let mut pending = vec![root.to_owned()];
    let mut result = None;
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let path = entry.path();
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    fs::symlink_metadata(&path)?.file_attributes() & 0x400 == 0,
                    "punto de reanálisis en la imagen MSI"
                );
            }
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file() && entry.file_name().eq_ignore_ascii_case(filename) {
                ensure!(
                    result.replace(path).is_none(),
                    "CLI duplicada en la imagen MSI"
                );
            }
        }
    }
    result.context("la imagen MSI no contiene la CLI")
}
