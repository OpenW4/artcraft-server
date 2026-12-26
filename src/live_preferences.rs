use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Preferences shared with managed editors that support reloading at runtime.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePreferences {
    pub user: String,
    pub language: String,
    pub scale: u16,
    pub theme: String,
}

pub(crate) fn path(root: &Path) -> Result<PathBuf> {
    Ok(fs::canonicalize(root)?.join("live-preferences.json"))
}

impl LivePreferences {
    pub fn publish(&self, root: &Path) -> Result<()> {
        self.write(root, false)
    }

    pub fn initialize(&self, root: &Path) -> Result<()> {
        self.write(root, true)
    }

    fn write(&self, root: &Path, initialize: bool) -> Result<()> {
        ensure!(
            self.user.chars().count() <= 80 && !self.user.chars().any(char::is_control),
            "Nombre de usuario inválido"
        );
        ensure!(
            matches!(self.language.as_str(), "es" | "en"),
            "Idioma inválido"
        );
        ensure!(
            matches!(self.scale, 100 | 125 | 150 | 175 | 200),
            "Escala inválida"
        );
        ensure!(
            matches!(self.theme.as_str(), "system" | "light" | "dark"),
            "Tema inválido"
        );
        fs::create_dir_all(root)?;
        let destination = path(root)?;
        let mut temporary = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut temporary, self)?;
        temporary.as_file().sync_all()?;
        if initialize {
            match temporary.persist_noclobber(destination) {
                Ok(_) => {}
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
        } else {
            temporary.persist(destination)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn publishing_replaces_the_shared_snapshot_only_after_validation() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut prefs = LivePreferences {
        user: "Alicia".into(),
        language: "es".into(),
        scale: 125,
        theme: "dark".into(),
    };
    prefs.publish(root.path())?;
    let destination = path(root.path())?;
    let saved = fs::read(&destination)?;
    prefs.scale = 150;
    prefs.initialize(root.path())?;
    assert_eq!(fs::read(&destination)?, saved);
    prefs.theme = "invalid".into();
    assert!(prefs.publish(root.path()).is_err());
    assert_eq!(fs::read(&destination)?, saved);
    prefs.theme = "light".into();
    prefs.publish(root.path())?;
    let current: LivePreferences = serde_json::from_slice(&fs::read(destination)?)?;
    assert_eq!((current.scale, current.theme.as_str()), (150, "light"));
    Ok(())
}
