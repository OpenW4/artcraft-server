use crate::ipc::{self, Action};
use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
};

const VERSION: &str = "2025-06-18";
const MAX_LINE: u64 = 256 * 1024;

pub fn serve(root: &Path) -> Result<()> {
    let mut reader = io::stdin().lock();
    let mut writer = io::stdout().lock();
    let mut initialized = false;
    loop {
        let mut line = Vec::new();
        if (&mut reader)
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if line.len() as u64 > MAX_LINE {
            return Ok(());
        }
        let response = match serde_json::from_slice::<Value>(&line) {
            Ok(request) => dispatch(root, &request, &mut initialized),
            Err(_) => Some(error(Value::Null, -32700, "JSON inválido")),
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut writer, &response)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
}

fn dispatch(root: &Path, request: &Value, initialized: &mut bool) -> Option<Value> {
    if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
        return Some(error(Value::Null, -32600, "Solicitud JSON-RPC inválida"));
    }
    let id = request.get("id")?.clone();
    if !(id.is_string() || id.is_number()) {
        return Some(error(
            Value::Null,
            -32600,
            "Identificador JSON-RPC inválido",
        ));
    }
    let method = request["method"].as_str().unwrap_or_default();
    let result = match method {
        "initialize" => {
            let Some(version) = request["params"]["protocolVersion"].as_str() else {
                return Some(error(id, -32602, "Falta protocolVersion"));
            };
            let version = match version {
                "2024-11-05" | "2025-03-26" | VERSION => version,
                _ => VERSION,
            };
            *initialized = true;
            json!({
                "protocolVersion":version, "capabilities":{"tools":{}},
                "serverInfo":{"name":"artcraft-server","version":env!("CARGO_PKG_VERSION")},
                "instructions":"Solicita confirmación antes de ejecutar una previsualización."
            })
        }
        "ping" => json!({}),
        _ if !*initialized => return Some(error(id, -32002, "Inicializa la sesión primero")),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let params = &request["params"];
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "Falta el nombre de la herramienta"));
            };
            if !matches!(
                name,
                "automation_scope" | "preview_word_pdf" | "execute_preview" | "automation_job"
            ) {
                return Some(error(id, -32602, "Herramienta desconocida"));
            }
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call(root, name, args) {
                Ok(value) => {
                    json!({"content":[{"type":"text","text":value.to_string()}], "isError":false})
                }
                Err(error) => {
                    json!({"content":[{"type":"text","text":format!("{error:#}")}], "isError":true})
                }
            }
        }
        _ => return Some(error(id, -32601, "Método no disponible")),
    };
    Some(json!({"jsonrpc":"2.0", "id":id, "result":result}))
}

fn tools() -> Value {
    json!([
        {"name":"automation_scope","description":"Consulta las carpetas permitidas del motor.",
         "inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"preview_word_pdf","description":"Prepara WordCraft → PdfCraft para un DOCX autorizado. Devuelve una vista previa y su identificador.",
         "inputSchema":{"type":"object","properties":{"input":{"type":"string"}},"required":["input"],"additionalProperties":false}},
        {"name":"execute_preview","description":"Ejecuta una vista previa de un solo uso después de obtener confirmación del usuario.",
         "inputSchema":{"type":"object","properties":{"preview_id":{"type":"string"},"confirm":{"type":"boolean","const":true}},"required":["preview_id","confirm"],"additionalProperties":false}},
        {"name":"automation_job","description":"Consulta el estado de un trabajo enviado por automatización.",
         "inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"],"additionalProperties":false}}
    ])
}

fn call(root: &Path, name: &str, args: Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PreviewArgs {
        input: PathBuf,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ExecuteArgs {
        preview_id: String,
        confirm: bool,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StatusArgs {
        id: String,
    }
    let action = match name {
        "automation_scope" if args.as_object().is_some_and(|args| args.is_empty()) => {
            Action::AutomationPolicy
        }
        "preview_word_pdf" => {
            let PreviewArgs { input } = serde_json::from_value(args)?;
            Action::AutomationPreview { input }
        }
        "execute_preview" => {
            let ExecuteArgs {
                preview_id,
                confirm,
            } = serde_json::from_value(args)?;
            Action::AutomationExecute {
                preview_id,
                confirm,
            }
        }
        "automation_job" => {
            let StatusArgs { id } = serde_json::from_value(args)?;
            Action::AutomationStatus { id }
        }
        _ => bail!("argumentos no permitidos"),
    };
    ipc::request(root, action)
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
