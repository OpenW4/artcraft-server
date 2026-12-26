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
    #[serde(default)]
    pub msi_sha256: String,
}

impl Release {
    pub fn is_local(&self) -> bool {
        self.version.contains("+local.")
    }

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

pub fn upstream_version(version: &str) -> &str {
    version
        .split_once("+local.")
        .map_or(version, |(base, _)| base)
}

pub fn version_key(version: &str) -> Result<[u64; 4]> {
    let revision = match version.split_once("+local.") {
        Some((_, revision)) => {
            let revision = revision.parse()?;
            ensure!(revision > 0, "revisión local inválida");
            revision
        }
        None => 0,
    };
    let parts: Vec<u64> = upstream_version(version)
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let [major, minor, patch]: [u64; 3] = parts
        .try_into()
        .ok()
        .context("versión del catálogo inválida")?;
    Ok([major, minor, patch, revision])
}

pub fn releases(root: &std::path::Path) -> Result<Vec<Release>> {
    let mut catalog = bundled()?;
    match std::fs::File::open(root.join("editor-catalog.json")) {
        Ok(file) => {
            use std::io::Read;
            let cached: Vec<Release> = serde_json::from_reader(file.take(2 * 1024 * 1024))?;
            for release in cached {
                ensure!(
                    !release.is_local()
                        && catalog
                            .iter()
                            .any(|item| item.app == release.app && item.owner == release.owner),
                    "editor desconocido"
                );
                version_key(&release.version)?;
                ensure!(
                    valid_digest(&release.sha256)
                        && (release.msi_sha256.is_empty() || valid_digest(&release.msi_sha256)),
                    "SHA-256 inválido"
                );
                if !catalog
                    .iter()
                    .any(|item| item.app == release.app && item.version == release.version)
                {
                    catalog.push(release);
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    sort(&mut catalog);
    Ok(catalog)
}

pub fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn sort(releases: &mut [Release]) {
    releases.sort_by_cached_key(|release| {
        (
            release.app.clone(),
            std::cmp::Reverse(version_key(&release.version).ok()),
        )
    });
}

pub fn bundled() -> Result<Vec<Release>> {
    let mut releases: Vec<Release> = serde_json::from_str(include_str!("../paquetes-x64.json"))
        .context("catálogo incluido inválido")?;
    let mut seen = HashSet::new();
    for release in &releases {
        version_key(&release.version)?;
        ensure!(
            seen.insert((&release.app, &release.version)),
            "versión duplicada en el catálogo"
        );
        if release.is_local() {
            ensure!(
                release.msi_sha256.is_empty(),
                "una compilación local solo admite ZIP"
            );
        }
        for digest in std::iter::once(&release.sha256)
            .chain((!release.is_local()).then_some(&release.msi_sha256))
        {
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

#[cfg(test)]
#[test]
fn local_revision_sorts_between_the_original_and_next_upstream_release() -> Result<()> {
    assert!(version_key("0.23.2")? < version_key("0.23.2+local.1")?);
    assert!(version_key("0.23.2+local.1")? < version_key("0.23.3")?);
    assert_eq!(upstream_version("0.23.2+local.1"), "0.23.2");
    assert!(version_key("0.23.2+local.0").is_err());
    Ok(())
}
