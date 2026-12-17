use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
use url::{Host, Url};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    workflow: String,
}

pub(crate) fn propose(prompt: &str) -> Result<Value, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() || prompt.len() > 3000 {
        return Err("Escribe una solicitud de hasta 3000 bytes.".into());
    }
    let model = env::var("ARTCRAFT_AI_MODEL")
        .map_err(|_| "Configura ARTCRAFT_AI_MODEL para conectar un proveedor.".to_owned())?;
    if model.trim().is_empty() {
        return Err("Configura un identificador de modelo.".into());
    }
    let base =
        env::var("ARTCRAFT_AI_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434/v1".into());
    let url = endpoint(&base)?;
    let payload = json!({
        "model": model,
        "messages":[
            {"role":"system","content":"Classify requests for ArtCraft Server. The only supported workflow is word-pdf-report: convert a DOCX to PDF using WordCraft, then inspect the PDF with PdfCraft. If the user wants a PDF conversion/report from Word, select word-pdf-report. Otherwise select unsupported. Only return the specified JSON object. Never claim to have executed anything. Never invent paths."},
            {"role":"user","content":prompt}
        ],
        "temperature":0,
        "max_tokens":120,
        "response_format":{"type":"json_schema","json_schema":{
            "name":"artcraft_draft", "strict":true,
            "schema":{"type":"object","properties":{
                "workflow":{"type":"string","enum":["word-pdf-report","unsupported"]}
            },"required":["workflow"],"additionalProperties":false}
        }}
    });

    let response = post(&url, &payload)?;
    let content = response
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or("El proveedor no devolvió un borrador de texto.")?;
    let draft: Draft =
        serde_json::from_str(content).map_err(|_| "El modelo no devolvió un borrador válido.")?;
    if !matches!(draft.workflow.as_str(), "word-pdf-report" | "unsupported") {
        return Err("El modelo devolvió un borrador fuera del contrato.".into());
    }
    let summary = if draft.workflow == "word-pdf-report" {
        "Convierte el documento a PDF con WordCraft e inspecciona sus páginas con PdfCraft."
    } else {
        "Describe una conversión de Word a PDF con inspección de páginas."
    };
    Ok(json!({"workflow": draft.workflow, "summary": summary, "model": model}))
}

fn endpoint(base: &str) -> Result<Url, String> {
    let url = Url::parse(base).map_err(|_| "La URL del proveedor no es válida.")?;
    let local = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain("localhost")) => true,
        _ => false,
    };
    if (url.scheme() != "https" && !(url.scheme() == "http" && local))
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Usa HTTPS para proveedores externos o HTTP en loopback.".into());
    }
    Url::parse(&format!(
        "{}/chat/completions",
        url.as_str().trim_end_matches('/')
    ))
    .map_err(|_| "No se pudo construir el endpoint del proveedor.".into())
}

fn config_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn post(url: &Url, payload: &Value) -> Result<Value, String> {
    let mut config = format!("data-binary = {}\n", config_string(&payload.to_string()));
    if let Ok(secret) = env::var("ARTCRAFT_AI_API_KEY") {
        if secret.is_empty() || secret.bytes().any(|byte| !byte.is_ascii_graphic()) {
            return Err("La clave del proveedor contiene caracteres inválidos.".into());
        }
        config.push_str(&format!(
            "header = {}\n",
            config_string(&format!("Authorization: Bearer {secret}"))
        ));
    }
    let system = env::var_os("SystemRoot").ok_or("No se encontró el directorio del sistema.")?;
    let mut command = Command::new(PathBuf::from(system).join(r"System32\curl.exe"));
    command
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail",
            "--max-time",
            "65",
            "--connect-timeout",
            "8",
            "--max-filesize",
            "262144",
            "--header",
            "Content-Type: application/json",
            "--config",
            "-",
            "--url",
        ])
        .arg(url.as_str())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_remove("ARTCRAFT_AI_API_KEY");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .map_err(|_| "No se pudo iniciar el cliente HTTP del proveedor.")?;
    let stdin = child
        .stdin
        .take()
        .ok_or("No se pudo preparar la solicitud.")?;
    let mut stdin = stdin;
    let wrote = stdin.write_all(config.as_bytes());
    drop(stdin);
    let output = child
        .wait_with_output()
        .map_err(|_| "No se pudo leer la respuesta del proveedor.")?;
    if wrote.is_err() || !output.status.success() {
        return Err(format!(
            "El proveedor no respondió correctamente (curl {}).",
            output.status.code().unwrap_or(-1)
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|_| "El proveedor devolvió una respuesta ilegible.".into())
}
