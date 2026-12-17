use crate::jobs::{Artifact, Job, State, Step, Workflow};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use std::{path::Path, time::Duration};

const COLUMNS: &str = "id, workflow, state, input, steps, artifacts, attempts, recoveries,
    cancel_requested, error, created_at, updated_at, automation";

pub(crate) struct JobStore(Connection);

impl JobStore {
    pub fn open(root: &Path) -> Result<Self> {
        let db = Connection::open(root.join("jobs.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             CREATE TABLE IF NOT EXISTS jobs (
                 id TEXT PRIMARY KEY, workflow TEXT NOT NULL,
                 state TEXT NOT NULL CHECK(state IN ('queued','running','completed','failed','cancelled')),
                 input TEXT NOT NULL, steps TEXT NOT NULL, artifacts TEXT NOT NULL DEFAULT '[]',
                 attempts INTEGER NOT NULL DEFAULT 0, recoveries INTEGER NOT NULL DEFAULT 0,
                 cancel_requested INTEGER NOT NULL DEFAULT 0, error TEXT,
                 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
                 updated_at INTEGER NOT NULL DEFAULT (unixepoch())
             );
             CREATE INDEX IF NOT EXISTS jobs_queue ON jobs(state, created_at);",
        )?;
        let has_origin: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('jobs') WHERE name='automation')",
            [],
            |row| row.get(0),
        )?;
        if !has_origin {
            db.execute_batch("ALTER TABLE jobs ADD COLUMN automation INTEGER NOT NULL DEFAULT 0;")?;
        }
        Ok(Self(db))
    }

    pub fn insert(
        &mut self,
        workflow: Workflow,
        steps: &[Step],
        jobs: &[(String, std::path::PathBuf)],
        automation: bool,
    ) -> Result<Vec<Job>> {
        let transaction = self.0.transaction()?;
        let workflow = serde_json::to_string(&workflow)?;
        let steps = serde_json::to_string(steps)?;
        let mut inserted = Vec::with_capacity(jobs.len());
        for (id, input) in jobs {
            transaction.execute(
                "INSERT INTO jobs (id,workflow,state,input,steps,automation) VALUES (?1,?2,'queued',?3,?4,?5)",
                params![
                    id,
                    workflow,
                    input.to_str().context("ruta de entrada no UTF-8")?,
                    steps, automation
                ],
            )?;
            inserted.push(read_job(&transaction, id)?);
        }
        transaction.commit()?;
        Ok(inserted)
    }

    pub fn get(&self, id: &str) -> Result<Job> {
        read_job(&self.0, id)
    }

    pub fn list(&self, limit: u32) -> Result<Vec<Job>> {
        ensure!(
            (1..=100).contains(&limit),
            "el límite debe estar entre 1 y 100"
        );
        let sql = format!("SELECT {COLUMNS} FROM jobs ORDER BY rowid DESC LIMIT ?1");
        let mut statement = self.0.prepare(&sql)?;
        statement
            .query_map([limit], decode)?
            .map(|row| Ok(row?))
            .collect()
    }

    pub fn recover(&self) -> Result<()> {
        self.0.execute(
            "UPDATE jobs
             SET state=CASE cancel_requested WHEN 1 THEN 'cancelled' ELSE 'queued' END,
                 recoveries=recoveries+1, updated_at=unixepoch()
             WHERE state='running'",
            [],
        )?;
        Ok(())
    }

    pub fn claim(&mut self) -> Result<Option<Job>> {
        let transaction = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id: Option<String> = transaction
            .query_row(
                "SELECT id FROM jobs WHERE state='queued' ORDER BY rowid LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        transaction.execute(
            "UPDATE jobs SET state='running', updated_at=unixepoch() WHERE id=?1",
            [&id],
        )?;
        let job = read_job(&transaction, &id)?;
        transaction.commit()?;
        Ok(Some(job))
    }

    pub fn cancelled(&self, id: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT cancel_requested FROM jobs WHERE id=?1",
            [id],
            |row| row.get(0),
        )?)
    }

    pub fn start_step(&self, id: &str) -> Result<Option<u64>> {
        Ok(self
            .0
            .query_row(
                "UPDATE jobs SET attempts=attempts+1, updated_at=unixepoch()
             WHERE id=?1 AND state='running' AND cancel_requested=0 RETURNING attempts",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn checkpoint(&self, id: &str, artifacts: &[Artifact], complete: bool) -> Result<bool> {
        let state = if complete { "completed" } else { "running" };
        let changes = self.0.execute(
            "UPDATE jobs SET artifacts=?2, state=?3, updated_at=unixepoch()
             WHERE id=?1 AND state='running' AND cancel_requested=0",
            params![id, serde_json::to_string(artifacts)?, state],
        )?;
        Ok(changes == 1)
    }

    pub fn fail(&self, id: &str, error: &str) -> Result<()> {
        self.0.execute(
            "UPDATE jobs SET state=CASE cancel_requested WHEN 1 THEN 'cancelled' ELSE 'failed' END,
                 error=CASE cancel_requested WHEN 1 THEN NULL ELSE ?2 END, updated_at=unixepoch()
             WHERE id=?1 AND state='running'",
            params![id, error],
        )?;
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<Job> {
        let changes = self.0.execute(
            "UPDATE jobs SET cancel_requested=1,
                 state=CASE state WHEN 'queued' THEN 'cancelled' ELSE state END, updated_at=unixepoch()
             WHERE id=?1 AND state IN ('running','queued')",
            [id],
        )?;
        let job = self.get(id)?;
        ensure!(
            changes == 1 || job.state == State::Cancelled,
            "el trabajo ya terminó"
        );
        Ok(job)
    }

    pub fn retry(&self, id: &str) -> Result<Job> {
        let changes = self.0.execute(
            "UPDATE jobs SET state='queued', cancel_requested=0, error=NULL, updated_at=unixepoch()
             WHERE id=?1 AND state IN ('failed','cancelled')",
            [id],
        )?;
        let job = self.get(id)?;
        ensure!(
            changes == 1,
            "solo se pueden reintentar trabajos fallidos o cancelados"
        );
        Ok(job)
    }
}

fn read_job(db: &Connection, id: &str) -> Result<Job> {
    let sql = format!("SELECT {COLUMNS} FROM jobs WHERE id=?1");
    db.query_row(&sql, [id], decode)
        .optional()?
        .context("trabajo desconocido")
}

fn decode(row: &Row<'_>) -> rusqlite::Result<Job> {
    fn json<T: serde::de::DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
        let value: String = row.get(index)?;
        serde_json::from_str(&value).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                index,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })
    }
    let state = State::parse(&row.get::<_, String>(2)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, error.into())
    })?;
    Ok(Job {
        id: row.get(0)?,
        workflow: json(row, 1)?,
        state,
        input: row.get::<_, String>(3)?.into(),
        steps: json(row, 4)?,
        artifacts: json(row, 5)?,
        attempts: row.get(6)?,
        recoveries: row.get(7)?,
        cancel_requested: row.get(8)?,
        error: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        automation: row.get(12)?,
    })
}
