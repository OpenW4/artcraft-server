use crate::{
    executable::scrub_command,
    jobs::{Operation, Step},
    process_group::ProcessGroup,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

const MAX_STDOUT: u64 = 16 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(180);

pub(crate) struct Headless;

impl Headless {
    pub(crate) fn run(
        &self,
        step: &Step,
        cli: &Path,
        input: &Path,
        work: &Path,
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<PathBuf> {
        ensure!(input.exists(), "falta la entrada o un artefacto confirmado");
        let output = work.join(step.operation.output_name());
        let result_from_stdout = matches!(
            step.operation,
            Operation::DeckInspect | Operation::PdfInspect | Operation::NoteTree
        );
        let stdout = if result_from_stdout {
            output.clone()
        } else {
            work.join("stdout.log")
        };
        let stderr = work.join("stderr.log");
        let mut command = Command::new(cli);
        scrub_command(&mut command);
        match step.operation {
            Operation::WordToPdf => {
                command
                    .arg("convert")
                    .arg(input)
                    .arg(&output)
                    .arg("--strict");
            }
            Operation::GridCsvToXlsx => {
                command.arg("convert").arg(input).arg(&output);
            }
            Operation::DeckInspect | Operation::PdfInspect => {
                command.arg("info").arg(input);
            }
            Operation::NoteTree => {
                command.arg("--notebooks").arg(input).arg("tree");
            }
        }
        command
            .current_dir(work)
            .stdin(Stdio::null())
            .stdout(File::create(&stdout)?)
            .stderr(File::create(&stderr)?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        ensure!(!cancelled()?, "trabajo cancelado");
        let group = ProcessGroup::new()?;
        let mut child = command.spawn().context("no se pudo iniciar la CLI")?;
        if let Err(error) = group.attach(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        let clock = Instant::now();
        let status = loop {
            if let Some(status) = child.wait_timeout(Duration::from_millis(200))? {
                break status;
            }
            if cancelled()? {
                #[cfg(windows)]
                drop(group);
                child.wait()?;
                bail!("trabajo cancelado");
            }
            if clock.elapsed() >= TIMEOUT {
                #[cfg(windows)]
                drop(group);
                child.wait()?;
                bail!("la CLI excedió {} segundos", TIMEOUT.as_secs());
            }
        };
        #[cfg(windows)]
        drop(group);
        if !status.success() {
            let mut detail = Vec::new();
            File::open(&stderr)?.take(4096).read_to_end(&mut detail)?;
            if detail.is_empty() && !result_from_stdout {
                File::open(&stdout)?.take(4096).read_to_end(&mut detail)?;
            }
            bail!(
                "CLI terminó con {status}: {}",
                String::from_utf8_lossy(&detail).trim()
            );
        }
        validate_output(step.operation, &output)?;
        Ok(output)
    }
}

fn validate_output(operation: Operation, output: &Path) -> Result<()> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(output)
        .context("la CLI no produjo el artefacto esperado")?;
    match operation {
        Operation::WordToPdf => expect_prefix(&mut file, b"%PDF-")?,
        Operation::GridCsvToXlsx => expect_prefix(&mut file, b"PK\x03\x04")?,
        Operation::DeckInspect | Operation::PdfInspect | Operation::NoteTree => {
            ensure!(
                file.metadata()?.len() <= MAX_STDOUT,
                "salida de texto demasiado grande"
            );
            let mut data = String::new();
            (&mut file).take(MAX_STDOUT + 1).read_to_string(&mut data)?;
            match operation {
                Operation::DeckInspect => {
                    let json: Value =
                        serde_json::from_str(&data).context("DeckCraft no devolvió JSON")?;
                    ensure!(
                        json["slides"].is_array(),
                        "faltan las diapositivas en el informe"
                    );
                }
                Operation::PdfInspect => {
                    let json: Value =
                        serde_json::from_str(&data).context("PdfCraft no devolvió JSON")?;
                    ensure!(
                        json["pages"].as_u64().is_some(),
                        "falta el recuento de páginas en el informe"
                    );
                }
                _ => {}
            }
        }
    }
    file.sync_all()?;
    Ok(())
}

fn expect_prefix(file: &mut File, prefix: &[u8]) -> Result<()> {
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = vec![0; prefix.len()];
    file.read_exact(&mut bytes)?;
    ensure!(bytes == prefix, "formato de artefacto inesperado");
    Ok(())
}
