use crate::{
    catalog::Release,
    engine::{Installation, PackageFormat, Packages},
    msi,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;
use zip::ZipArchive;

const MAX_PACKAGE: u64 = 1024 * 1024 * 1024;
const MAX_UNPACKED: u64 = 2 * MAX_PACKAGE;
const VERSION_CHECK_TIMEOUT: Duration = Duration::from_secs(120);

pub(crate) struct ManagedPackages(pub PathBuf);

impl Packages for ManagedPackages {
    fn install(
        &self,
        release: &Release,
        format: PackageFormat,
        source: Option<&Path>,
    ) -> Result<Installation> {
        install(&self.0, release, format, source)
    }

    fn verify(&self, installation: &Installation, release: &Release) -> Result<()> {
        ensure!(
            installation.version == release.version
                && installation.sha256 == release.digest(installation.format),
            "la instalación no coincide con el catálogo"
        );
        for (path, expected) in [
            (&installation.cli, &installation.cli_sha256),
            (&installation.gui, &installation.gui_sha256),
        ] {
            ensure!(path.is_file(), "falta el ejecutable {}", path.display());
            if let Some(expected) = expected {
                ensure!(
                    &hash_file(path)? == expected,
                    "SHA-256 del ejecutable incorrecto: {}",
                    path.display()
                );
            }
        }
        verify_cli(&installation.cli, release)
    }
}

fn install(
    root: &Path,
    release: &Release,
    format: PackageFormat,
    source: Option<&Path>,
) -> Result<Installation> {
    let archives = root.join("downloads");
    fs::create_dir_all(&archives)?;
    let temporary = tempfile::tempdir_in(&archives)?;
    let archive = temporary.path().join(release.asset(format));
    match source {
        Some(directory) => {
            let input = File::open(directory.join(release.asset(format)))
                .context("no se pudo abrir el paquete indicado")?;
            let size = io::copy(
                &mut input.take(MAX_PACKAGE + 1),
                &mut File::create(&archive)?,
            )?;
            ensure!(size <= MAX_PACKAGE, "paquete demasiado grande");
        }
        None => download(release, format, &archive)?,
    }
    let mut file = File::open(&archive)?;
    let mut hasher = Sha256::new();
    let size = io::copy(
        &mut (&mut file).take(MAX_PACKAGE + 1),
        &mut Sha256Writer(&mut hasher),
    )?;
    ensure!(size <= MAX_PACKAGE, "paquete demasiado grande");
    ensure!(
        format!("{:x}", hasher.finalize()) == release.digest(format),
        "SHA-256 incorrecto para {}",
        release.asset(format)
    );
    file.seek(SeekFrom::Start(0))?;

    let versions = root
        .join("packages")
        .join(&release.app)
        .join(&release.version);
    fs::create_dir_all(&versions)?;
    let stage = tempfile::Builder::new()
        .prefix("package-")
        .tempdir_in(&versions)?;
    let (cli, gui) = match format {
        PackageFormat::Zip => unpack(file, stage.path(), release)?,
        PackageFormat::Msi => {
            drop(file);
            let logs = root.join("msi-logs");
            fs::create_dir_all(&logs)?;
            let log = tempfile::Builder::new()
                .prefix(&release.app)
                .suffix(".log")
                .tempfile_in(logs)?;
            let (_, path) = log.keep()?;
            msi::unpack(&archive, stage.path(), &path, release)?
        }
    };
    verify_cli(&cli, release)?;
    let cli_sha256 = Some(hash_file(&cli)?);
    let gui_sha256 = Some(hash_file(&gui)?);
    let _ = stage.keep();
    Ok(Installation {
        version: release.version.clone(),
        sha256: release.digest(format).into(),
        format,
        cli_sha256,
        gui_sha256,
        cli,
        gui,
    })
}

fn hash_file(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(path)?, &mut Sha256Writer(&mut hasher))?;
    Ok(format!("{:x}", hasher.finalize()))
}

struct Sha256Writer<'a>(&'a mut Sha256);

impl io::Write for Sha256Writer<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn download(release: &Release, format: PackageFormat, destination: &Path) -> Result<()> {
    let system_root = env::var_os("SystemRoot").context("SystemRoot no está definido")?;
    let curl = PathBuf::from(system_root).join(r"System32\curl.exe");
    let url = release.url(format);
    for attempt in 1..=6 {
        let output = Command::new(&curl)
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "15",
                "--max-time",
                "60",
                "--max-filesize",
                "1073741824",
                "--continue-at",
                "-",
                "--output",
            ])
            .arg(destination)
            .arg(&url)
            .stdin(Stdio::null())
            .output()
            .context("no se pudo ejecutar curl.exe de Windows")?;
        if output.status.success() {
            return Ok(());
        }
        let retryable = matches!(
            output.status.code(),
            Some(6 | 7 | 18 | 22 | 28 | 35 | 52 | 55 | 56)
        );
        if attempt == 6 || !retryable {
            bail!(
                "descarga fallida: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    unreachable!("el último intento devuelve un resultado")
}

fn unpack(file: File, destination: &Path, release: &Release) -> Result<(PathBuf, PathBuf)> {
    let mut archive = ZipArchive::new(file).context("ZIP inválido")?;
    let mut remaining = MAX_UNPACKED;
    let mut cli = None;
    let mut gui = None;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let path = entry
            .enclosed_name()
            .context("ruta de ZIP fuera del destino")?;
        ensure!(
            path.components().all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().contains(':'))),
            "ruta de ZIP inválida"
        );
        ensure!(
            entry
                .unix_mode()
                .is_none_or(|mode| mode & 0o170000 != 0o120000),
            "el ZIP contiene un enlace simbólico"
        );
        let output = destination.join(&path);
        if entry.is_dir() {
            fs::create_dir_all(output)?;
            continue;
        }
        let parent = output.parent().context("archivo ZIP sin directorio")?;
        fs::create_dir_all(parent)?;
        let mut target = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)?;
        let size = entry.size();
        ensure!(size <= remaining, "límite de extracción excedido");
        let actual = io::copy(&mut entry.by_ref().take(size + 1), &mut target)?;
        ensure!(actual == size, "tamaño inesperado al extraer");
        remaining -= actual;
        if let Some(filename) = path.file_name() {
            if filename.eq_ignore_ascii_case(release.cli()) {
                ensure!(
                    cli.replace(output.clone()).is_none(),
                    "CLI duplicada en el ZIP"
                );
            }
            if filename.eq_ignore_ascii_case(release.gui()) {
                ensure!(
                    gui.replace(output).is_none(),
                    "interfaz duplicada en el ZIP"
                );
            }
        }
    }
    let cli = cli.context("CLI ausente del ZIP portátil")?;
    let gui = gui.context("ejecutable gráfico ausente del ZIP portátil")?;
    ensure!(
        cli.parent() == gui.parent(),
        "CLI e interfaz en directorios distintos"
    );
    Ok((cli, gui))
}

fn verify_cli(cli: &Path, release: &Release) -> Result<()> {
    let mut log = tempfile::tempfile()?;
    let mut child = Command::new(cli)
        .arg("--version")
        .current_dir(cli.parent().context("ruta CLI inválida")?)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .spawn()
        .context("no se pudo iniciar la CLI")?;
    let status = match child.wait_timeout(VERSION_CHECK_TIMEOUT)? {
        Some(status) => status,
        None => {
            child.kill().or_else(|error| {
                child
                    .try_wait()
                    .and_then(|value| value.ok_or(error).map(|_| ()))
            })?;
            child.wait()?;
            bail!(
                "la prueba de versión excedió {} segundos",
                VERSION_CHECK_TIMEOUT.as_secs()
            );
        }
    };
    log.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    log.take(4096).read_to_end(&mut bytes)?;
    let response = String::from_utf8_lossy(&bytes);
    let expected = format!("{}-cli {}", release.app, release.version);
    if !status.success() || !response.lines().any(|line| line.trim() == expected) {
        return Err(anyhow!(
            "prueba de versión fallida. Se esperaba {expected}; respuesta {response:?}"
        ));
    }
    Ok(())
}
