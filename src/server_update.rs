use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const UPGRADE_CODE: &str = "{CD55060A-9336-4FE9-AE16-9C2FCA942A45}";
const FEED: Option<&str> = option_env!("ARTCRAFT_UPDATE_FEED");
const SIGNERS: Option<&str> = option_env!("ARTCRAFT_UPDATE_SIGNERS");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    url: String,
    sha256: String,
    size: u64,
}

fn system_tool(relative: &str) -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("SystemRoot").context("falta SystemRoot")?)
            .join("System32")
            .join(relative),
    )
}

fn download(url: &str, path: &Path, max: u64) -> Result<()> {
    let protocols = if cfg!(feature = "update-test") && url.starts_with("http://127.0.0.1:") {
        "=http"
    } else {
        ensure!(
            url.starts_with("https://"),
            "la actualización requiere HTTPS"
        );
        "=https"
    };
    let output = Command::new(system_tool("curl.exe")?)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "4",
            "--proto",
            protocols,
            "--proto-redir",
            protocols,
            "--connect-timeout",
            "15",
            "--max-time",
            "240",
            "--max-filesize",
            &max.to_string(),
            "--output",
        ])
        .arg(path)
        .arg("--")
        .arg(url)
        .output()?;
    ensure!(
        output.status.success(),
        "falló la descarga: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    ensure!(
        fs::metadata(path)?.len() <= max,
        "descarga demasiado grande"
    );
    Ok(())
}

fn version(value: &str) -> Result<[u16; 3]> {
    let numbers: Vec<_> = value
        .split('.')
        .map(str::parse::<u16>)
        .collect::<std::result::Result<_, _>>()?;
    let parts: [u16; 3] = numbers.try_into().ok().context("versión MSI inválida")?;
    ensure!(
        parts[0] <= 255
            && parts[1] <= 255
            && format!("{}.{}.{}", parts[0], parts[1], parts[2]) == value,
        "versión MSI inválida"
    );
    Ok(parts)
}

fn verify(path: &Path, release: &Release, pins: &str) -> Result<()> {
    ensure!(
        fs::metadata(path)?.len() == release.size,
        "tamaño de MSI incorrecto"
    );
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    ensure!(
        format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&release.sha256),
        "SHA-256 de MSI incorrecto"
    );
    let output = Command::new(system_tool(r"WindowsPowerShell\v1.0\powershell.exe")?)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1')
$file = $env:ARTCRAFT_VERIFY_MSI
$s = Get-AuthenticodeSignature -LiteralPath $file
if ($s.Status -ne 'Valid') { throw ('Authenticode: ' + $s.Status) }
$hash = [Security.Cryptography.SHA256]::Create()
$pin = [BitConverter]::ToString($hash.ComputeHash($s.SignerCertificate.RawData)).Replace('-', '')
if ($pin -notin ($env:ARTCRAFT_VERIFY_PINS -split ',')) { throw 'Firmante MSI no autorizado' }
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.OpenDatabase($file, 0)
function Read-Property($name) {
    $view = $db.OpenView(('SELECT `Value` FROM `Property` WHERE `Property` = ''{0}''' -f $name))
    $view.Execute()
    $row = $view.Fetch()
    if ($null -eq $row) { throw ('Falta ' + $name) }
    $row.StringData(1)
}
if ((Read-Property 'UpgradeCode') -ne $env:ARTCRAFT_VERIFY_UPGRADE -or
    (Read-Property 'ProductVersion') -ne $env:ARTCRAFT_VERIFY_VERSION -or
    $db.SummaryInformation(0).Property(7) -notmatch '^x64;') { throw 'Identidad MSI incorrecta' }
"#,
        ])
    .env_remove("PSModulePath")
    .env("ARTCRAFT_VERIFY_MSI", path)
        .env("ARTCRAFT_VERIFY_PINS", pins)
        .env("ARTCRAFT_VERIFY_VERSION", &release.version)
        .env("ARTCRAFT_VERIFY_UPGRADE", UPGRADE_CODE)
        .output()
        .context("no se pudo comprobar Authenticode")?;
    ensure!(
        output.status.success(),
        "MSI rechazado: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

fn installed_data(root: &Path, exe: &Path) -> Result<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\ArtCraftServer")?;
    let data: String = key.get_value("DataDir")?;
    let bin: String = key.get_value("InstallDir")?;
    ensure!(
        fs::canonicalize(&data)? == fs::canonicalize(root)?
            && fs::canonicalize(bin)?
                == fs::canonicalize(exe.parent().context("ruta del servidor inválida")?)?,
        "solo se actualizan instalaciones MSI registradas"
    );
    Ok(PathBuf::from(data))
}

pub fn schedule(root: &Path) {
    if FEED.is_none() || SIGNERS.is_none() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(root) = installed_data(root, &exe) else {
        return;
    };
    let helper = exe.with_file_name("artcraft-maintenance.exe");
    std::thread::spawn(move || {
        let interval = if cfg!(feature = "update-test") {
            2
        } else {
            6 * 60 * 60
        };
        std::thread::sleep(Duration::from_secs(if cfg!(feature = "update-test") {
            2
        } else {
            60
        }));
        loop {
            let _ = run_helper(&root, &helper, &exe);
            std::thread::sleep(Duration::from_secs(interval));
        }
    });
}

fn run_helper(root: &Path, helper: &Path, engine: &Path) -> Result<()> {
    // Windows Installer must be able to replace every executable in INSTALLFOLDER.
    let staging = tempfile::tempdir_in(root)?;
    let runner = staging.path().join("artcraft-update.exe");
    fs::copy(helper, &runner)?;
    Command::new(&runner)
        .creation_flags(CREATE_NO_WINDOW)
        .args(["update", "--data-dir"])
        .arg(root)
        .arg("--engine")
        .arg(engine)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(())
}

pub fn check(root: &Path, engine: &Path) -> Result<()> {
    let (Some(feed), Some(pins)) = (FEED, SIGNERS) else {
        return Ok(());
    };
    ensure!(
        pins.split(',')
            .all(|pin| pin.len() == 64 && pin.bytes().all(|c| c.is_ascii_hexdigit())),
        "configuración de certificados inválida"
    );
    let root = installed_data(root, engine)?;
    if root.join("disable-server-updates").exists() {
        return Ok(());
    }
    let directory = root.join("server-updates");
    fs::create_dir_all(&directory)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("update.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let staging = tempfile::tempdir_in(&directory)?;
    let manifest = staging.path().join("latest.json");
    download(feed, &manifest, 32 * 1024)?;
    let release: Release = serde_json::from_reader(File::open(manifest)?)?;
    if version(&release.version)? <= version(env!("CARGO_PKG_VERSION"))? {
        return Ok(());
    }
    ensure!(
        (1..=256 * 1024 * 1024).contains(&release.size),
        "tamaño de manifiesto inválido"
    );
    let package = staging.path().join("ArtCraftServer-x64.msi");
    download(&release.url, &package, release.size)?;
    verify(&package, &release, pins)?;
    let log = directory.join("msi-update.log");
    let status = Command::new(system_tool("msiexec.exe")?)
        .creation_flags(CREATE_NO_WINDOW)
        .arg("/i")
        .arg(&package)
        .args(["/qn", "REBOOT=ReallySuppress", "/L*v"])
        .arg(&log)
        .status()?;
    if !status.success() && installed_data(&root, engine).is_ok() {
        // A major upgrade can stop the engine before Windows Installer rolls it back.
        let _ = Command::new(engine.with_file_name("artcraft-maintenance.exe"))
            .creation_flags(CREATE_NO_WINDOW)
            .args(["start", "--data-dir"])
            .arg(&root)
            .status();
    }
    ensure!(
        status.success(),
        "Windows Installer devolvió {status}; consulta {}",
        log.display()
    );
    Ok(())
}
