use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum PackageFormat {
    #[default]
    Zip,
    Msi,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Release {
    pub owner: String,
    pub app: String,
    pub version: String,
    pub sha256: String,
    pub msi_sha256: String,
}

impl Release {
    pub fn asset(&self, format: PackageFormat) -> String {
        let suffix = match format {
            PackageFormat::Zip => "-portable.zip",
            PackageFormat::Msi => ".msi",
        };
        format!("{}-{}-windows-x64{suffix}", self.app, self.version)
    }

    pub fn url(&self, format: PackageFormat) -> String {
        format!(
            "https://github.com/{}/{}/releases/download/v{}/{}",
            self.owner,
            self.app,
            self.version,
            self.asset(format)
        )
    }

    pub fn digest(&self, format: PackageFormat) -> &str {
        match format {
            PackageFormat::Zip => &self.sha256,
            PackageFormat::Msi => &self.msi_sha256,
        }
    }

    pub fn cli(&self) -> String {
        format!("{}-cli.exe", self.app)
    }

    pub fn gui(&self) -> String {
        format!("{}.exe", self.app)
    }
}

pub fn version_key(version: &str) -> Result<[u64; 3]> {
    let parts: Vec<u64> = version
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    parts
        .try_into()
        .ok()
        .context("versión del catálogo inválida")
}

pub fn releases() -> Result<Vec<Release>> {
    let mut releases: Vec<Release> = serde_json::from_str(include_str!("../paquetes-x64.json"))
        .context("catálogo incluido inválido")?;
    let mut seen = HashSet::new();
    for release in &releases {
        version_key(&release.version)?;
        ensure!(
            seen.insert((&release.app, &release.version)),
            "versión duplicada en el catálogo"
        );
        for digest in [&release.sha256, &release.msi_sha256] {
            ensure!(
                digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "SHA-256 inválido en el catálogo"
            );
        }
    }
    ensure!(
        seen.iter()
            .map(|(app, _)| *app)
            .collect::<HashSet<_>>()
            .len()
            == 5,
        "el catálogo debe contener las cinco aplicaciones"
    );
    releases.sort_by_cached_key(|release| {
        (
            release.app.clone(),
            std::cmp::Reverse(version_key(&release.version).ok()),
        )
    });
    Ok(releases)
}
