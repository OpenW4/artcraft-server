use crate::{
    automation::Automation,
    data_root::DataRoot,
    engine::{Engine, PackageFormat},
    jobs::Workflow,
    packages::ManagedPackages,
    queue::Queue,
    store::Store,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_MESSAGE: u64 = 1024 * 1024;
const PROTOCOL: u32 = 1;
const REQUEST_DEADLINE: Duration = Duration::from_secs(5);
const RESPONSE_DEADLINE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Status,
    Shutdown,
    List,
    AppExecutable {
        app: String,
    },
    AppTarget {
        app: String,
    },
    Dashboard,
    AutomationPolicy,
    AutomationSetRoot {
        read_root: Option<PathBuf>,
    },
    AutomationPreview {
        input: PathBuf,
    },
    AutomationExecute {
        preview_id: String,
        confirm: bool,
    },
    AutomationStatus {
        id: String,
    },
    JobsSubmit {
        workflow: Workflow,
        inputs: Vec<PathBuf>,
    },
    JobsList {
        limit: u32,
    },
    JobsShow {
        id: String,
    },
    JobsCancel {
        id: String,
    },
    JobsRetry {
        id: String,
    },
    History {
        app: String,
    },
    Rollback {
        app: String,
        version: Option<String>,
    },
    PanelUpdate {
        app: String,
        version: String,
        format: Option<PackageFormat>,
        source: Option<PathBuf>,
    },
    Update {
        app: String,
        version: Option<String>,
        format: Option<PackageFormat>,
        source: Option<PathBuf>,
    },
    Install {
        version: Option<String>,
        format: Option<PackageFormat>,
        app: String,
        source: Option<PathBuf>,
        force: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct Request {
    protocol: u32,
    token: String,
    action: Action,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
enum Response {
    Ok(Value),
    Error(String),
}

pub fn default_root() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\ArtCraftServer")
            && let Ok(value) = key.get_value::<String, _>("DataDir")
            && Path::new(&value).is_absolute()
        {
            return Ok(PathBuf::from(value));
        }
    }
    let appdata = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA no está definido")?;
    Ok(PathBuf::from(appdata).join("ArtCraftServer"))
}

fn endpoint(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    format!("artcraft-server-{digest:x}")
}

struct TimedReader<'a> {
    stream: &'a mut Stream,
    deadline: Instant,
}

impl Read for TimedReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        #[cfg(windows)]
        {
            use std::{
                os::windows::io::{AsHandle, AsRawHandle},
                ptr,
            };
            use windows_sys::Win32::System::Pipes::PeekNamedPipe;

            let Stream::NamedPipe(pipe) = self.stream;
            loop {
                if Instant::now() >= self.deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "plazo de lectura IPC agotado",
                    ));
                }
                let mut available = 0;
                // Each pipe is read by only one thread; PeekNamedPipe does not consume bytes.
                let result = unsafe {
                    PeekNamedPipe(
                        pipe.inner().as_handle().as_raw_handle(),
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut available,
                        ptr::null_mut(),
                    )
                };
                if result == 0 {
                    return Err(io::Error::last_os_error());
                }
                if available != 0 {
                    let size = buffer.len().min(available as usize);
                    return pipe.read(&mut buffer[..size]);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            self.stream.set_recv_timeout(Some(
                self.deadline.saturating_duration_since(Instant::now()),
            ))?;
            self.stream.read(buffer)
        }
        #[cfg(target_os = "macos")]
        {
            // Use a short, normalized socket timeout while keeping the frame's
            // absolute deadline. A socket timeout must never disable that deadline.
            loop {
                let remaining = self.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "plazo de lectura IPC agotado",
                    ));
                }
                let milliseconds = remaining.as_millis().clamp(1, 1000) as u64;
                self.stream
                    .set_recv_timeout(Some(Duration::from_millis(milliseconds)))?;
                match self.stream.read(buffer) {
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock
                                | io::ErrorKind::TimedOut
                                | io::ErrorKind::Interrupted
                        ) => {}
                    result => return result,
                }
            }
        }
    }
}

fn read_frame<T: DeserializeOwned>(stream: &mut Stream, timeout: Duration) -> Result<T> {
    let mut message = Vec::new();
    let stream = TimedReader {
        stream,
        deadline: Instant::now() + timeout,
    };
    BufReader::new(stream.take(MAX_MESSAGE + 1)).read_until(b'\n', &mut message)?;
    ensure!(
        message.len() as u64 <= MAX_MESSAGE && message.ends_with(b"\n"),
        "mensaje IPC incompleto o demasiado grande"
    );
    Ok(serde_json::from_slice(&message)?)
}

fn write_frame(stream: &mut Stream, payload: &impl Serialize) -> Result<()> {
    let mut bytes = serde_json::to_vec(payload)?;
    bytes.push(b'\n');
    ensure!(
        bytes.len() as u64 <= MAX_MESSAGE,
        "respuesta IPC demasiado grande"
    );
    stream.write_all(&bytes)?;
    stream.flush()?;
    Ok(())
}

fn authorized(expected: &str, supplied: &str) -> bool {
    expected.len() == supplied.len()
        && expected
            .bytes()
            .zip(supplied.bytes())
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}

fn dispatch(
    engine: &mut Engine<Store, ManagedPackages>,
    queue: &mut Queue,
    automation: &mut Automation,
    locks: &Arc<(DataRoot, fs::File)>,
    request: Request,
    token: &str,
) -> Result<Value> {
    let root = &locks.0.path;
    ensure!(
        authorized(token, &request.token),
        "credenciales IPC inválidas"
    );
    ensure!(
        request.protocol == PROTOCOL,
        "versión de protocolo IPC incompatible"
    );
    engine.reload_catalog(root)?;
    match request.action {
        Action::Shutdown => Ok(json!({"stopping": true})),
        Action::Status => Ok(
            json!({"protocol": PROTOCOL, "version": env!("CARGO_PKG_VERSION"), "root": root, "pid": std::process::id()}),
        ),
        Action::Dashboard => Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "root": root,
            "pid": std::process::id(),
            "apps": engine.inventory()?,
            "editor_update": crate::editor_update::status(),
            "jobs": queue.list(50)?,
            "automation": automation.policy(),
        })),
        Action::AppExecutable { app } => Ok(json!(engine.app_target(&app)?.verified(root)?.0)),
        Action::AppTarget { app } => Ok(json!(engine.app_target(&app)?)),
        Action::AutomationPolicy => Ok(automation.policy()),
        Action::AutomationSetRoot { read_root } => automation.set_root(read_root.as_deref()),
        Action::AutomationPreview { input } => automation.preview(
            &input,
            [
                engine.installation("wordcraft")?,
                engine.installation("pdfcraft")?,
            ],
        ),
        Action::AutomationExecute {
            preview_id,
            confirm,
        } => automation.execute(queue, &preview_id, confirm),
        Action::AutomationStatus { id } => automation.status(queue, &id),
        Action::List => Ok(serde_json::to_value(engine.inventory()?)?),
        Action::JobsSubmit { workflow, inputs } => Ok(serde_json::to_value(queue.submit(
            workflow,
            &inputs,
            false,
            |app| engine.installation(app),
        )?)?),
        Action::JobsList { limit } => Ok(serde_json::to_value(queue.list(limit)?)?),
        Action::JobsShow { id } => Ok(serde_json::to_value(queue.show(&id)?)?),
        Action::JobsCancel { id } => Ok(serde_json::to_value(queue.cancel(&id)?)?),
        Action::JobsRetry { id } => Ok(serde_json::to_value(queue.retry(&id)?)?),
        Action::History { app } => Ok(serde_json::to_value(engine.history(&app)?)?),
        Action::Rollback { app, version } => Ok(serde_json::to_value(
            engine.rollback(&app, version.as_deref())?,
        )?),
        #[cfg(all(windows, target_arch = "x86_64"))]
        Action::PanelUpdate {
            app,
            version,
            format,
            source,
        } => crate::editor_update::request_update(
            root,
            locks.clone(),
            &app,
            &version,
            format,
            source,
        ),
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        Action::PanelUpdate { .. } => {
            bail!("la actualización de aplicaciones requiere Windows x64")
        }
        Action::Update {
            app,
            version,
            format,
            source,
        } => Ok(serde_json::to_value(engine.install(
            &app,
            version.as_deref(),
            format,
            source.as_deref(),
            false,
            true,
        )?)?),
        Action::Install {
            app,
            version,
            format,
            source,
            force,
        } => Ok(serde_json::to_value(engine.install(
            &app,
            version.as_deref(),
            format,
            source.as_deref(),
            force,
            false,
        )?)?),
    }
}

#[cfg(windows)]
fn private_pipe(options: ListenerOptions<'_>) -> Result<ListenerOptions<'_>> {
    use interprocess::os::windows::{
        local_socket::ListenerOptionsExt, security_descriptor::SecurityDescriptor,
    };
    use std::process::{Command, Stdio};
    use widestring::U16CString;

    let root = std::env::var_os("SystemRoot").context("SystemRoot no está definido")?;
    let identity = Command::new(PathBuf::from(root).join(r"System32\whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .stdin(Stdio::null())
        .output()
        .context("no se pudo consultar la identidad de Windows")?;
    ensure!(
        identity.status.success(),
        "no se pudo verificar la identidad de Windows"
    );
    let output = String::from_utf8_lossy(&identity.stdout);
    let sid = output
        .rsplit(',')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('"');
    ensure!(
        sid.strip_prefix("S-1-").is_some_and(|tail| !tail.is_empty()
            && tail
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'-')),
        "SID de la cuenta inválido"
    );
    let sddl = U16CString::from_str(format!("D:P(A;;GA;;;{sid})"))?;
    Ok(options.security_descriptor(SecurityDescriptor::deserialize(&sddl)?))
}

pub fn serve(root: &Path) -> Result<()> {
    let data = DataRoot::lock(root)?;
    let root = data.path.clone();
    fs::create_dir_all(&root)?;
    let legacy_lock = data.engine_lock()?;
    // The worker keeps the locks until process exit even when Shutdown is acknowledged.
    let locks = Arc::new((data, legacy_lock));
    let mut engine = Engine::new(&root, Store::open(&root)?, ManagedPackages(root.clone()))?;
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret)
        .map_err(|error| anyhow!("no se pudo generar el token IPC: {error}"))?;
    let token: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    let name = endpoint(&token);
    let options = ListenerOptions::new().name(name.as_str().to_ns_name::<GenericNamespaced>()?);
    #[cfg(windows)]
    let options = private_pipe(options)?;
    let listener = options
        .create_sync()
        .context("no se pudo abrir el canal IPC")?;
    let mut queue = Queue::start(&root, locks.clone())?;
    let mut automation = Automation::open(&root)?;
    let mut token_file = tempfile::NamedTempFile::new_in(&root)?;
    token_file.write_all(token.as_bytes())?;
    token_file.persist(root.join("ipc.token"))?;
    #[cfg(windows)]
    crate::server_update::schedule(&root);

    #[cfg(all(windows, target_arch = "x86_64"))]
    crate::editor_update::schedule(&root, locks.clone());

    eprintln!(
        "ArtCraft Server {} · {}",
        env!("CARGO_PKG_VERSION"),
        root.display()
    );
    loop {
        let mut stream = listener.accept()?;
        let mut shutdown = false;
        let reply = read_frame::<Request>(&mut stream, REQUEST_DEADLINE).and_then(|request| {
            let stopping = matches!(&request.action, Action::Shutdown);
            let result = dispatch(
                &mut engine,
                &mut queue,
                &mut automation,
                &locks,
                request,
                &token,
            );
            shutdown = stopping && result.is_ok();
            result
        });
        let response = match reply {
            Ok(value) => Response::Ok(value),
            Err(error) => Response::Error(format!("{error:#}")),
        };
        if let Err(error) = write_frame(&mut stream, &response) {
            eprintln!("No se pudo responder por IPC: {error:#}");
        }
        if shutdown {
            return Ok(());
        }
    }
}

pub fn request(root: &Path, action: Action) -> Result<Value> {
    let root = fs::canonicalize(root)
        .context("directorio del motor ausente. Ejecuta craft-server primero")?;
    let mut token = String::new();
    fs::File::open(root.join("ipc.token"))
        .context("token IPC ausente. Ejecuta craft-server primero")?
        .take(65)
        .read_to_string(&mut token)?;
    ensure!(
        token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "token IPC inválido"
    );
    let name = endpoint(&token);
    let mut stream = Stream::connect(name.as_str().to_ns_name::<GenericNamespaced>()?)
        .context("motor inaccesible. Comprueba que craft-server esté activo")?;
    write_frame(
        &mut stream,
        &Request {
            protocol: PROTOCOL,
            token,
            action,
        },
    )?;
    match read_frame(&mut stream, RESPONSE_DEADLINE)? {
        Response::Ok(value) => Ok(value),
        Response::Error(error) => bail!("{error}"),
    }
}
