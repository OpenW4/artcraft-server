use anyhow::{Context, Result};
use artcraft_server::{
    engine::PackageFormat,
    ipc::{self, Action},
    jobs::Workflow,
};
use clap::{Parser, Subcommand};
use std::{env, fs, path::PathBuf};

#[derive(Parser)]
#[command(
    name = "craftctl",
    version,
    about = "Administra el motor local de ArtCraft"
)]
struct Options {
    #[arg(long, global = true, value_name = "DIRECTORIO")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Mostrar versión y directorio del motor.
    Status,
    /// Consultar aplicaciones detectadas y administradas.
    List,
    /// Abre la versión gráfica administrada de una aplicación.
    Open { app: String },
    /// Enviar, consultar o recuperar trabajos sin interfaz gráfica.
    #[command(subcommand)]
    Jobs(Jobs),
    /// Administrar el permiso de lectura del asistente y de MCP.
    #[command(subcommand)]
    Automation(Automation),
    /// Actualiza una aplicación a una versión verificada del catálogo.
    Update {
        app: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long, value_enum)]
        format: Option<PackageFormat>,
        #[arg(long)]
        from_dir: Option<PathBuf>,
    },
    /// Activa una versión anterior conservada sin descargarla de nuevo.
    Rollback {
        app: String,
        #[arg(long)]
        version: Option<String>,
    },
    /// Lista las instalaciones conservadas en orden de activación.
    History { app: String },
    /// Instalar una versión fijada en el catálogo.
    Install {
        /// wordcraft, gridcraft, deckcraft, pdfcraft o notecraft.
        app: String,
        /// Versión exacta del catálogo. Por defecto, la más reciente.
        #[arg(long)]
        version: Option<String>,
        /// Formato del paquete administrado.
        #[arg(long, value_enum)]
        format: Option<PackageFormat>,
        /// Directorio que contiene el ZIP o MSI oficial para instalar sin red.
        #[arg(long)]
        from_dir: Option<PathBuf>,
        /// Verificar y reinstalar el paquete aunque ya esté activo.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum Jobs {
    /// Enviar uno o varios archivos al mismo flujo.
    Submit {
        #[arg(value_enum)]
        workflow: Workflow,
        #[arg(required = true, value_name = "ENTRADA")]
        inputs: Vec<PathBuf>,
    },
    /// Enumerar los trabajos más recientes.
    List {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Consultar un trabajo y sus artefactos confirmados.
    Show { id: String },
    /// Interrumpir un trabajo en cola o en curso.
    Cancel { id: String },
    /// Reintentar conservando los pasos confirmados.
    Retry { id: String },
}

#[derive(Subcommand)]
enum Automation {
    Scope,
    Allow { directory: PathBuf },
    Revoke,
}

fn resolve_jobs(command: Jobs) -> Result<Action> {
    Ok(match command {
        Jobs::Submit { workflow, inputs } => {
            let cwd = env::current_dir()?;
            let inputs = inputs.into_iter().map(|path| cwd.join(path)).collect();
            Action::JobsSubmit { workflow, inputs }
        }
        Jobs::List { limit } => Action::JobsList { limit },
        Jobs::Show { id } => Action::JobsShow { id },
        Jobs::Cancel { id } => Action::JobsCancel { id },
        Jobs::Retry { id } => Action::JobsRetry { id },
    })
}

fn main() -> Result<()> {
    let options = Options::parse();
    let root = options.data_dir.map(Ok).unwrap_or_else(ipc::default_root)?;
    let action = match options.command {
        Command::Status => Action::Status,
        Command::List => Action::List,
        Command::Open { app } => {
            let path = ipc::request(&root, Action::AppExecutable { app })?;
            let path: PathBuf = serde_json::from_value(path)?;
            let pid = artcraft_server::engine::launch_app(&path)?;
            println!("{}", serde_json::json!({"pid": pid}));
            return Ok(());
        }
        Command::Jobs(command) => resolve_jobs(command)?,
        Command::Automation(Automation::Scope) => Action::AutomationPolicy,
        Command::Automation(Automation::Allow { directory }) => Action::AutomationSetRoot {
            read_root: Some(fs::canonicalize(directory)?),
        },
        Command::Automation(Automation::Revoke) => Action::AutomationSetRoot { read_root: None },
        Command::History { app } => Action::History { app },
        Command::Rollback { app, version } => Action::Rollback { app, version },
        Command::Update {
            app,
            version,
            format,
            from_dir,
        } => Action::Update {
            app,
            version,
            format,
            source: from_dir
                .map(fs::canonicalize)
                .transpose()
                .context("directorio de paquetes inaccesible")?,
        },
        Command::Install {
            version,
            format,
            app,
            from_dir,
            force,
        } => Action::Install {
            version,
            format,
            app,
            source: from_dir
                .map(fs::canonicalize)
                .transpose()
                .context("directorio de paquetes inaccesible")?,
            force,
        },
    };
    let result = ipc::request(&root, action)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
