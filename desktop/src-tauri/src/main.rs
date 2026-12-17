#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assistant;

use artcraft_server::{
    engine::PackageFormat,
    ipc::{self, Action},
    jobs::Workflow,
};
use serde_json::Value;
use std::{
    env,
    fs::OpenOptions,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use tauri::State;

struct Desktop {
    root: PathBuf,
}

type CommandResult<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(|error| error.to_string())?
}

async fn request(root: PathBuf, action: Action) -> CommandResult<Value> {
    blocking(move || ipc::request(&root, action).map_err(|error| format!("{error:#}"))).await
}

#[tauri::command]
async fn snapshot(state: State<'_, Desktop>) -> CommandResult<Value> {
    request(state.root.clone(), Action::Dashboard).await
}

#[tauri::command]
async fn submit(
    state: State<'_, Desktop>,
    workflow: Workflow,
    inputs: Vec<PathBuf>,
) -> CommandResult<Value> {
    request(state.root.clone(), Action::JobsSubmit { workflow, inputs }).await
}

#[tauri::command]
async fn change_job(state: State<'_, Desktop>, id: String, retry: bool) -> CommandResult<Value> {
    let action = if retry {
        Action::JobsRetry { id }
    } else {
        Action::JobsCancel { id }
    };
    request(state.root.clone(), action).await
}

#[tauri::command]
async fn manage_package(
    state: State<'_, Desktop>,
    app: String,
    operation: String,
    format: Option<PackageFormat>,
) -> CommandResult<Value> {
    let action = match operation.as_str() {
        "install" => Action::Install {
            app,
            version: None,
            format,
            source: None,
            force: false,
        },
        "update" => Action::Update {
            app,
            version: None,
            format,
            source: None,
        },
        "rollback" => Action::Rollback { app, version: None },
        "open" => {
            let root = state.root.clone();
            let target = request(root.clone(), Action::AppTarget { app }).await?;
            let target = serde_json::from_value(target).map_err(|error| error.to_string())?;
            let pid = blocking(move || {
                artcraft_server::engine::launch_app(&root, &target)
                    .map_err(|error| format!("{error:#}"))
            })
            .await?;
            return Ok(serde_json::json!({"pid": pid}));
        }
        _ => return Err("Operación de paquetes inválida.".into()),
    };
    request(state.root.clone(), action).await
}

#[tauri::command]
async fn start_engine(state: State<'_, Desktop>) -> CommandResult<Value> {
    let root = state.root.clone();
    blocking(move || start(&root)).await
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Maintenance {
    Stop,
    Backup,
    Verify,
    Restore,
    Diagnostics,
}

#[tauri::command]
async fn maintenance(
    state: State<'_, Desktop>,
    action: Maintenance,
    path: Option<PathBuf>,
    confirm: bool,
) -> CommandResult<Value> {
    use artcraft_server::{backup, diagnostics};
    let root = state.root.clone();
    blocking(move || {
        let task = || -> anyhow::Result<Value> {
            let archive = || {
                path.as_deref()
                    .ok_or_else(|| anyhow::anyhow!("elige un archivo de copia"))
            };
            Ok(match action {
                Maintenance::Stop => ipc::request(&root, Action::Shutdown)?,
                Maintenance::Backup => serde_json::to_value(backup::create(&root, archive()?)?)?,
                Maintenance::Verify => serde_json::to_value(backup::verify(archive()?)?)?,
                Maintenance::Restore => {
                    serde_json::to_value(backup::restore(&root, archive()?, confirm)?)?
                }
                Maintenance::Diagnostics => {
                    let report = diagnostics::collect(&root);
                    if let Some(path) = path.as_deref() {
                        diagnostics::export_report(&report, path)?;
                    }
                    report
                }
            })
        };
        task().map_err(|error| format!("{error:#}"))
    })
    .await
}

fn start(root: &Path) -> CommandResult<Value> {
    if let Ok(snapshot) = ipc::request(root, Action::Dashboard) {
        return Ok(snapshot);
    }
    artcraft_server::data_root::prepare_launch_directory(root)
        .map_err(|error| format!("{error:#}"))?;
    let executable = env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("craft-server.exe");
    if !executable.is_file() {
        return Err("Coloca craft-server.exe junto al panel.".into());
    }
    let log_path = root.join("desktop-engine.log");
    let output = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|error| error.to_string())?;
    let mut command = Command::new(executable);
    command
        .env_remove("ARTCRAFT_AI_API_KEY")
        .arg("--data-dir")
        .arg(root)
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|error| error.to_string())?)
        .stderr(output);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("No se pudo iniciar el motor. {error}"))?;
    for _ in 0..60 {
        if let Ok(snapshot) = ipc::request(root, Action::Dashboard) {
            return Ok(snapshot);
        }
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!(
        "El motor no quedó disponible. Consulta {}",
        log_path.display()
    ))
}

#[tauri::command]
async fn assistant_propose(prompt: String) -> CommandResult<Value> {
    blocking(move || assistant::propose(&prompt)).await
}

#[tauri::command]
async fn assistant_scope(
    state: State<'_, Desktop>,
    read_root: Option<PathBuf>,
) -> CommandResult<Value> {
    request(state.root.clone(), Action::AutomationSetRoot { read_root }).await
}

#[tauri::command]
async fn assistant_preview(state: State<'_, Desktop>, input: PathBuf) -> CommandResult<Value> {
    request(state.root.clone(), Action::AutomationPreview { input }).await
}

#[tauri::command]
async fn assistant_execute(state: State<'_, Desktop>, preview_id: String) -> CommandResult<Value> {
    request(
        state.root.clone(),
        Action::AutomationExecute {
            preview_id,
            confirm: true,
        },
    )
    .await
}

fn data_root() -> CommandResult<PathBuf> {
    let mut args = env::args_os().skip(1);
    match args.next() {
        None => ipc::default_root().map_err(|error| format!("{error:#}")),
        Some(flag) if flag == "--data-dir" => {
            let path = args.next().ok_or("Falta el directorio de datos")?;
            let current = env::current_dir().map_err(|error| error.to_string())?;
            Ok(current.join(path))
        }
        _ => Err("Usa --data-dir seguido de un directorio".into()),
    }
}

fn main() {
    let root = data_root().expect("directorio de datos del panel");
    tauri::Builder::default()
        .manage(Desktop { root })
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            submit,
            change_job,
            manage_package,
            start_engine,
            maintenance,
            assistant_propose,
            assistant_scope,
            assistant_preview,
            assistant_execute
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo ejecutar el panel");
}
