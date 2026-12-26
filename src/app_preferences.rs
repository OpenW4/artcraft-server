use anyhow::{Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn note_profile(root: &Path, preferences: &[(&str, String)]) -> Result<PathBuf> {
    use std::io::{ErrorKind, Write};

    let directory = fs::canonicalize(root)?.join("application-settings");
    fs::create_dir_all(&directory)?;
    let profile = directory.join("notecraft.toml");
    let mut text = match fs::read_to_string(&profile) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let original = std::env::var_os("NOTECRAFT_SETTINGS")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("APPDATA")
                        .map(|path| PathBuf::from(path).join("NoteCraft").join("settings.toml"))
                });
            match original.map(fs::read_to_string) {
                Some(Ok(text)) => text,
                Some(Err(error)) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => String::new(),
            }
        }
        Err(error) => return Err(error.into()),
    };
    // Managed binaries are updated by the server so the installed digest stays valid.
    let mut overrides = vec![("update_check_off_at_start", "true".to_owned())];
    for (name, value) in preferences {
        let pair = match (*name, value.as_str()) {
            ("ARTCRAFT_USER_NAME", name) if !name.contains(['\r', '\n']) => {
                ("author_name", name.to_owned())
            }
            ("ARTCRAFT_UI_LANGUAGE", language @ ("en" | "es")) => {
                ("ui_language", language.to_owned())
            }
            ("ARTCRAFT_UI_THEME", theme @ ("system" | "light" | "dark")) => {
                ("theme_mode", theme.to_owned())
            }
            ("ARTCRAFT_UI_SCALE", scale) => {
                let scale = scale.parse::<u16>().context("Escalado inválido.")?;
                let supported = [100_u16, 125, 150, 175, 200];
                let closest = supported
                    .into_iter()
                    .min_by_key(|value| value.abs_diff(scale))
                    .unwrap_or(100);
                ("ui_scale", closest.to_string())
            }
            _ => continue,
        };
        overrides.push(pair);
    }
    text = text
        .lines()
        .filter(|line| {
            !line
                .split_once('=')
                .is_some_and(|(key, _)| overrides.iter().any(|(managed, _)| key.trim() == *managed))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    for (key, value) in overrides {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        text.push_str(&format!("{key} = \"{escaped}\"\n"));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(text.as_bytes())?;
    temporary.persist(&profile)?;
    Ok(profile)
}

pub(crate) fn office_profile(
    root: &Path,
    app: &str,
    preferences: &[(&str, String)],
) -> Result<PathBuf> {
    use serde_json::{Map, Value, json};
    use std::io::{ErrorKind, Write};

    let grid = app == "gridcraft";
    let folder = if grid { "GridCraft" } else { "DeckCraft" };
    let roaming = fs::canonicalize(root)?
        .join("application-settings")
        .join(app);
    let directory = roaming.join(folder);
    fs::create_dir_all(&directory)?;
    let original = std::env::var_os("APPDATA").map(|path| PathBuf::from(path).join(folder));
    let load = |file: &str| -> Result<Map<String, Value>> {
        let path = directory.join(file);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                match original.as_ref().map(|dir| fs::read(dir.join(file))) {
                    Some(Ok(bytes)) => bytes,
                    Some(Err(error)) if error.kind() != ErrorKind::NotFound => {
                        return Err(error.into());
                    }
                    _ => return Ok(Map::new()),
                }
            }
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&bytes)
            .with_context(|| format!("Ajustes inválidos en {}", path.display()))
    };
    let save = |file: &str, values: Map<String, Value>| -> Result<()> {
        let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
        serde_json::to_writer_pretty(&mut temporary, &values)?;
        temporary.write_all(b"\n")?;
        temporary.persist(directory.join(file))?;
        Ok(())
    };
    let mut ui = load("ui.json")?;
    let mut native = load("prefs.json")?;
    for (name, value) in preferences {
        match (*name, value.as_str()) {
            ("ARTCRAFT_UI_LANGUAGE", language @ ("es" | "en")) if grid => {
                ui.insert("language".into(), json!(language));
            }
            ("ARTCRAFT_UI_THEME", theme @ ("system" | "light" | "dark")) if grid => {
                ui.insert("systemTheme".into(), json!(theme == "system"));
                if theme != "system" {
                    ui.insert("dark".into(), json!(theme == "dark"));
                }
            }
            ("ARTCRAFT_UI_THEME", theme @ ("light" | "dark")) => {
                ui.insert("brightness".into(), json!(theme));
            }
            ("ARTCRAFT_UI_THEME", "system") => {
                let dark = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
                    .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
                    .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
                    .is_ok_and(|light| light == 0);
                ui.insert(
                    "brightness".into(),
                    json!(if dark { "dark" } else { "light" }),
                );
            }
            ("ARTCRAFT_UI_SCALE", scale) => {
                let scale = scale
                    .parse::<u16>()
                    .context("Escalado inválido.")?
                    .clamp(75, 200);
                if grid {
                    ui.insert("interfaceScale".into(), json!(scale));
                } else {
                    ui.insert("uiScale".into(), json!(f64::from(scale) / 100.0));
                }
            }
            ("ARTCRAFT_USER_NAME", user) => {
                let key = if grid { "userName" } else { "author" };
                native.insert(key.into(), json!(user));
            }
            _ => {}
        }
    }
    save("ui.json", ui)?;
    save("prefs.json", native)?;
    Ok(roaming)
}

#[cfg(all(test, windows))]
#[test]
fn managed_note_profile_preserves_other_settings() -> Result<()> {
    let root = tempfile::tempdir()?;
    let directory = root.path().join("application-settings");
    fs::create_dir(&directory)?;
    fs::write(
        directory.join("notecraft.toml"),
        "theme_mode = \"light\"\nquick_notes = \"Inbox\"\n",
    )?;
    let profile = note_profile(
        root.path(),
        &[
            ("ARTCRAFT_USER_NAME", "Prueba \"uno\"".into()),
            ("ARTCRAFT_UI_LANGUAGE", "es".into()),
            ("ARTCRAFT_UI_THEME", "dark".into()),
            ("ARTCRAFT_UI_SCALE", "125".into()),
            ("ARTCRAFT_OPEN_MODE", "tab".into()),
        ],
    )?;
    let text = fs::read_to_string(profile)?;
    assert!(text.contains("quick_notes = \"Inbox\""));
    assert!(text.contains(r#"author_name = "Prueba \"uno\"""#));
    assert!(text.contains("ui_language = \"es\""));
    assert!(text.contains("theme_mode = \"dark\""));
    assert!(text.contains("ui_scale = \"125\""));
    assert!(text.contains("update_check_off_at_start = \"true\""));
    assert_eq!(text.matches("theme_mode").count(), 1);
    assert!(!text.contains("OPEN_MODE"));
    Ok(())
}

pub(crate) fn toml_profile(
    root: &Path,
    variable: &str,
    folder: &str,
    preferences: &[(&str, String)],
) -> Result<PathBuf> {
    use std::io::{ErrorKind, Write};
    use toml::{Table, Value};

    let word = folder == "WordCraft";
    let directory = fs::canonicalize(root)?
        .join("application-settings")
        .join(folder);
    fs::create_dir_all(&directory)?;
    let profile = directory.join("config.toml");
    let mut config = match fs::read_to_string(&profile) {
        Ok(text) => text.parse::<Table>()?,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let original = std::env::var_os(variable).map(PathBuf::from).or_else(|| {
                std::env::var_os("APPDATA").map(|path| PathBuf::from(path).join(folder))
            });
            match original.map(|path| fs::read_to_string(path.join("config.toml"))) {
                Some(Ok(text)) => text.parse::<Table>()?,
                Some(Err(error)) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => Table::new(),
            }
        }
        Err(error) => return Err(error.into()),
    };
    config.entry("schema_version").or_insert(Value::Integer(1));
    let settings = if word {
        &mut config
    } else {
        config
            .entry("view")
            .or_insert_with(|| Value::Table(Table::new()))
            .as_table_mut()
            .context("La sección view de PdfCraft no es una tabla.")?
    };
    for (key, value) in preferences {
        let (name, setting) = match (*key, value.as_str()) {
            ("ARTCRAFT_USER_NAME", value) => ("author", Value::String(value.to_owned())),
            ("ARTCRAFT_UI_LANGUAGE", value @ ("en" | "es")) if word => {
                ("language", Value::String(value.to_owned()))
            }
            ("ARTCRAFT_UI_THEME", value @ ("light" | "dark" | "system")) if word => {
                ("theme", Value::String(value.to_owned()))
            }
            ("ARTCRAFT_UI_SCALE", value) => {
                let percent = value
                    .parse::<u16>()
                    .context("Escalado inválido.")?
                    .clamp(75, 200);
                if word {
                    ("uiScale", Value::Integer(i64::from(percent)))
                } else {
                    ("ui_scale", Value::Float(f64::from(percent) / 100.0))
                }
            }
            _ => continue,
        };
        settings.insert(name.into(), setting);
    }
    let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
    temporary.write_all(toml::to_string_pretty(&config)?.as_bytes())?;
    temporary.persist(profile)?;
    Ok(directory)
}

#[cfg(test)]
#[test]
fn managed_toml_profiles_keep_unrelated_preferences() -> Result<()> {
    let root = tempfile::tempdir()?;
    let preferences = [
        ("ARTCRAFT_USER_NAME", String::from("Alicia")),
        ("ARTCRAFT_UI_LANGUAGE", String::from("es")),
        ("ARTCRAFT_UI_SCALE", String::from("125")),
        ("ARTCRAFT_UI_THEME", String::from("dark")),
    ];
    for (variable, folder) in [
        ("WORDCRAFT_PROFILE_DIR", "WordCraft"),
        ("PDFCRAFT_CONFIG_DIR", "PdfCraft"),
    ] {
        let directory = root.path().join("application-settings").join(folder);
        fs::create_dir_all(&directory)?;
        fs::write(
            directory.join("config.toml"),
            "schema_version = 1\n[extra]\nkeep = true\n",
        )?;
        let profile = toml_profile(root.path(), variable, folder, &preferences)?;
        let config = fs::read_to_string(profile.join("config.toml"))?.parse::<toml::Table>()?;
        assert_eq!(config["extra"]["keep"].as_bool(), Some(true));
        if folder == "WordCraft" {
            assert_eq!(config["uiScale"].as_integer(), Some(125));
            assert_eq!(config["language"].as_str(), Some("es"));
            assert_eq!(config["theme"].as_str(), Some("dark"));
            assert_eq!(config["author"].as_str(), Some("Alicia"));
        } else {
            assert_eq!(config["view"]["ui_scale"].as_float(), Some(1.25));
            assert_eq!(config["view"]["author"].as_str(), Some("Alicia"));
        }
    }
    Ok(())
}
