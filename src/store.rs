use crate::engine::{Installation, Inventory};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

pub struct Store(Connection);

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let db = Connection::open(root.join("inventory.sqlite3"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS active (
                 app TEXT PRIMARY KEY, version TEXT NOT NULL, sha256 TEXT NOT NULL,
                 cli TEXT NOT NULL, gui TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS activations (
                 id INTEGER PRIMARY KEY, app TEXT NOT NULL, cli TEXT NOT NULL, receipt TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS activation_paths ON activations(app, cli, id);
             INSERT INTO activations(app, cli, receipt)
             SELECT app, cli, json_object('version',version,'sha256',sha256,'cli',cli,'gui',gui,'format','zip')
             FROM active a WHERE NOT EXISTS (
                 SELECT 1 FROM activations h WHERE h.app=a.app AND h.cli=a.cli
             );",
        )?;
        Ok(Self(db))
    }
}

impl Inventory for Store {
    fn active(&self, app: &str) -> Result<Option<Installation>> {
        let receipt: Option<String> = self
            .0
            .query_row(
                "SELECT h.receipt FROM active a JOIN activations h ON h.app=a.app AND h.cli=a.cli
             WHERE a.app=?1 ORDER BY h.id DESC LIMIT 1",
                [app],
                |row| row.get(0),
            )
            .optional()?;
        receipt
            .map(|receipt| Ok(serde_json::from_str(&receipt)?))
            .transpose()
    }

    fn history(&self, app: &str) -> Result<Vec<Installation>> {
        let mut query = self.0.prepare(
            "SELECT receipt FROM activations WHERE id IN (
                SELECT MAX(id) FROM activations WHERE app=?1 GROUP BY cli
             ) ORDER BY id DESC",
        )?;
        query
            .query_map([app], |row| row.get::<_, String>(0))?
            .map(|row| Ok(serde_json::from_str(&row?)?))
            .collect()
    }

    fn activate(&mut self, app: &str, installation: &Installation) -> Result<()> {
        let cli = installation.cli.to_str().context("ruta CLI no UTF-8")?;
        let gui = installation.gui.to_str().context("ruta GUI no UTF-8")?;
        let receipt = serde_json::to_string(installation)?;
        let transaction = self.0.transaction()?;
        transaction.execute(
            "INSERT INTO activations (app,cli,receipt) VALUES (?1,?2,?3)",
            params![app, cli, receipt],
        )?;
        transaction.execute(
            "INSERT INTO active (app,version,sha256,cli,gui) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(app) DO UPDATE SET version=excluded.version,sha256=excluded.sha256,
                 cli=excluded.cli,gui=excluded.gui",
            params![app, installation.version, installation.sha256, cli, gui],
        )?;
        transaction.commit()?;
        Ok(())
    }
}
