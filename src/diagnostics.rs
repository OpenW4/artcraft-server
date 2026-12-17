use crate::{
    automation::Automation,
    ipc::{self, Action},
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write, path::Path, time::Duration};
use tempfile::NamedTempFile;

pub fn collect(root: &Path) -> Value {
    let inventory = inspect(root, "inventory.sqlite3", |db| {
        let mut statement = db.prepare("SELECT cli, gui FROM active")?;
        let mut rows = statement.query([])?;
        let mut active = 0;
        let mut missing = 0;
        while let Some(row) = rows.next()? {
            let cli: String = row.get(0)?;
            let gui: String = row.get(1)?;
            active += 1;
            if !Path::new(&cli).is_file() || !Path::new(&gui).is_file() {
                missing += 1;
            }
        }
        Ok(json!({"active": active, "missing_executables": missing}))
    });
    let queue = inspect(root, "jobs.sqlite3", |db| {
        let mut statement = db.prepare("SELECT state, count(*) FROM jobs GROUP BY state")?;
        let counts = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
            })?
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
        Ok(json!(counts))
    });
    let policy = Automation::open(root);
    let status_root = root.to_owned();
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = sender.send(ipc::request(&status_root, Action::Status).ok());
    });
    let connected = receiver.recv_timeout(Duration::from_secs(2)).ok().flatten();

    json!({
        "format": 1,
        "tool_version": env!("CARGO_PKG_VERSION"),
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "engine": {"connected": connected.is_some(), "version": connected.and_then(|info| info.get("version").cloned())},
        "inventory": inventory,
        "queue": queue,
        "automation": match policy {
            Ok(policy) => json!({"valid": true, "read_permission_configured": !policy.policy()["read_root"].is_null()}),
            Err(_) => json!({"valid": false}),
        },
        "automatic_updates_paused": root.join("disable-server-updates").exists(),
    })
}

fn inspect(
    root: &Path,
    name: &str,
    inspect: impl FnOnce(&Connection) -> rusqlite::Result<Value>,
) -> Value {
    let path = root.join(name);
    if !path.is_file() {
        return json!({"status": "missing"});
    }
    let result = (|| {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        let integrity: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        if integrity != "ok" {
            return Ok(json!({"status": "corrupt"}));
        }
        Ok::<_, rusqlite::Error>(json!({"status": "ok", "data": inspect(&db)?}))
    })();
    result.unwrap_or_else(|_| json!({"status": "unavailable"}))
}

pub fn export_report(report: &Value, destination: &Path) -> Result<()> {
    let path = std::path::absolute(destination)?;
    let mut file = NamedTempFile::new_in(path.parent().context("falta el directorio de destino")?)?;
    serde_json::to_writer_pretty(&mut file, report)?;
    file.write_all(b"\n")?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)
        .context("no se pudo guardar el diagnóstico sin sobrescribir un archivo")?;
    Ok(())
}
