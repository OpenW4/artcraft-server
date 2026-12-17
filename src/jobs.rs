use anyhow::{Result, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Workflow {
    WordToPdf,
    GridCsvToXlsx,
    DeckInspect,
    PdfInspect,
    NoteTree,
    WordPdfReport,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Operation {
    WordToPdf,
    GridCsvToXlsx,
    DeckInspect,
    PdfInspect,
    NoteTree,
}

impl Workflow {
    pub(crate) fn operations(self) -> &'static [Operation] {
        use Operation::*;
        match self {
            Self::WordToPdf => &[WordToPdf],
            Self::GridCsvToXlsx => &[GridCsvToXlsx],
            Self::DeckInspect => &[DeckInspect],
            Self::PdfInspect => &[PdfInspect],
            Self::NoteTree => &[NoteTree],
            Self::WordPdfReport => &[WordToPdf, PdfInspect],
        }
    }
}

impl Operation {
    pub(crate) fn app(self) -> &'static str {
        match self {
            Self::WordToPdf => "wordcraft",
            Self::GridCsvToXlsx => "gridcraft",
            Self::DeckInspect => "deckcraft",
            Self::PdfInspect => "pdfcraft",
            Self::NoteTree => "notecraft",
        }
    }

    pub(crate) fn input_name(self) -> &'static str {
        match self {
            Self::WordToPdf => "input.docx",
            Self::GridCsvToXlsx => "input.csv",
            Self::DeckInspect => "input.pptx",
            Self::PdfInspect => "input.pdf",
            Self::NoteTree => "notebooks",
        }
    }

    pub(crate) fn output_name(self) -> &'static str {
        match self {
            Self::WordToPdf => "document.pdf",
            Self::GridCsvToXlsx => "workbook.xlsx",
            Self::DeckInspect => "presentation.json",
            Self::PdfInspect => "pdf-report.json",
            Self::NoteTree => "notebook-tree.txt",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Step {
    pub operation: Operation,
    pub version: String,
    pub cli: PathBuf,
    pub package_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Artifact {
    pub step: usize,
    pub app: String,
    pub version: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub attempt: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Job {
    pub id: String,
    pub workflow: Workflow,
    pub state: State,
    pub input: PathBuf,
    pub steps: Vec<Step>,
    pub artifacts: Vec<Artifact>,
    pub attempts: u64,
    pub recoveries: u64,
    pub cancel_requested: bool,
    pub automation: bool,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl State {
    pub(crate) fn parse(s: &str) -> Result<Self> {
        Ok(serde_json::from_value(serde_json::Value::String(s.into()))?)
    }
}

pub(crate) fn validate_batch(inputs: &[PathBuf]) -> Result<()> {
    ensure!(
        !inputs.is_empty() && inputs.len() <= 20,
        "se requieren de 1 a 20 entradas"
    );
    Ok(())
}
