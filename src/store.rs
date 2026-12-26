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
             CREATE TABLE IF NOT EXISTS editor_updates (
                 app TEXT PRIMARY KEY, previous TEXT NOT NULL, staged TEXT NOT NULL
             );
             INSERT INTO activations(app, cli, receipt)
             SELECT app, cli, json_object('version',version,'sha256',sha256,'cli',cli,'gui',gui,'format','zip')
             FROM active a WHERE NOT EXISTS (
                 SELECT 1 FROM activations h WHERE h.app=a.app AND h.cli=a.cli
             );",
        )?;
        Ok(Self(db))
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(crate) fn save_editor_update(
        &self,
        app: &str,
        previous: &Installation,
        staged: &Installation,
    ) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO editor_updates(app, previous, staged) VALUES (?1, ?2, ?3)",
            params![
                app,
                serde_json::to_string(previous)?,
                serde_json::to_string(staged)?
            ],
        )?;
        Ok(())
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(crate) fn pending_editor_updates(
        &self,
    ) -> Result<Vec<(String, Installation, Installation)>> {
        let mut query = self
            .0
            .prepare("SELECT app, previous, staged FROM editor_updates")?;
        query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .map(|row| {
                let (app, previous, staged) = row?;
                Ok((
                    app,
                    serde_json::from_str(&previous)?,
                    serde_json::from_str(&staged)?,
                ))
            })
            .collect()
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(crate) fn clear_editor_update(&self, app: &str, staged: &Installation) -> Result<()> {
        self.0.execute(
            "DELETE FROM editor_updates WHERE app=?1 AND staged=?2",
            params![app, serde_json::to_string(staged)?],
        )?;
        Ok(())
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
        self.activate_if(app, installation, None)?;
        Ok(())
    }
}

impl Store {
    pub(crate) fn activate_if(
        &mut self,
        app: &str,
        installation: &Installation,
        expected: Option<&Installation>,
    ) -> Result<bool> {
        let cli = installation.cli.to_str().context("ruta CLI no UTF-8")?;
        let gui = installation.gui.to_str().context("ruta GUI no UTF-8")?;
        let receipt = serde_json::to_string(installation)?;
        let transaction = self.0.transaction()?;
        if let Some(expected) = expected {
            let current: Option<(String, String)> = transaction
                .query_row(
                    "SELECT cli, sha256 FROM active WHERE app=?1",
                    [app],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if !current
                .is_some_and(|(cli, sha)| Path::new(&cli) == expected.cli && sha == expected.sha256)
            {
                return Ok(false);
            }
        }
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
        Ok(true)
    }
}
