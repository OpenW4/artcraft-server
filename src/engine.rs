use crate::{
    catalog::{self, Release, version_key},
    discovery,
    executable::{lock_verified, package_path, pinned_digest},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub use crate::catalog::PackageFormat;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installation {
    pub version: String,
    pub sha256: String,
    pub cli: PathBuf,
    pub gui: PathBuf,
    #[serde(default)]
    pub format: PackageFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gui_sha256: Option<String>,
}

impl Installation {
    fn present(&self) -> bool {
        self.cli.is_file() && self.gui.is_file()
    }
}

#[derive(Debug, Serialize)]
pub struct InventoryEntry {
    pub app: String,
    pub catalog_version: String,
    pub managed: Option<Installation>,
    pub managed_files_present: bool,
    pub detected_paths: Vec<PathBuf>,
    pub update_available: bool,
    pub rollback_available: bool,
}

pub(crate) trait Inventory {
    fn active(&self, app: &str) -> Result<Option<Installation>>;
    fn history(&self, app: &str) -> Result<Vec<Installation>>;
    fn activate(&mut self, app: &str, installation: &Installation) -> Result<()>;
}

pub(crate) trait Packages {
    fn install(
        &self,
        release: &Release,
        format: PackageFormat,
        source: Option<&Path>,
    ) -> Result<Installation>;
    fn verify(&self, installation: &Installation, release: &Release) -> Result<()>;
}

pub(crate) struct Engine<I, P> {
    releases: Vec<Release>,
    inventory: I,
    packages: P,
}

impl<I: Inventory, P: Packages> Engine<I, P> {
    pub(crate) fn app_target(&self, app: &str) -> Result<LaunchTarget> {
        let release = self.release(app, None)?;
        let active = self
            .inventory
            .active(&release.app)?
            .context("la aplicación no está instalada por ArtCraft Server")?;
        let installed = self.release(app, Some(&active.version))?;
        ensure!(
            active.sha256 == installed.digest(active.format),
            "la instalación no coincide con el catálogo"
        );
        Ok(LaunchTarget {
            app: installed.app.clone(),
            version: active.version,
            path: active.gui,
            sha256: pinned_digest(active.gui_sha256.as_deref())?.into(),
        })
    }

    pub(crate) fn new(root: &Path, inventory: I, packages: P) -> Result<Self> {
        ensure!(
            cfg!(any(
                all(windows, target_arch = "x86_64"),
                target_os = "linux",
                target_os = "macos"
            )),
            "el motor requiere Windows x64, Linux o macOS"
        );
        Ok(Self {
            releases: catalog::releases(root)?,
            inventory,
            packages,
        })
    }

    pub(crate) fn reload_catalog(&mut self, root: &Path) -> Result<()> {
        self.releases = catalog::releases(root)?;
        Ok(())
    }

    fn release(&self, app: &str, version: Option<&str>) -> Result<&Release> {
        self.releases
            .iter()
            .find(|release| {
                release.app.eq_ignore_ascii_case(app)
                    && version.is_none_or(|version| release.version == version)
            })
            .with_context(|| {
                format!(
                    "aplicación o versión fuera del catálogo: {app} {}",
                    version.unwrap_or_default()
                )
            })
    }

    pub(crate) fn inventory(&self) -> Result<Vec<InventoryEntry>> {
        let mut inventory = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for release in &self.releases {
            if !seen.insert(&release.app) {
                continue;
            }
            let managed = self.inventory.active(&release.app)?;
            let offer = if managed
                .as_ref()
                .is_some_and(|active| active.version.contains("+local."))
            {
                self.releases
                    .iter()
                    .find(|item| item.app == release.app && item.is_local())
                    .unwrap_or(release)
            } else {
                release
            };
            let mut update_available = false;
            let mut rollback_available = false;
            if let Some(active) = &managed {
                let version = version_key(&active.version)?;
                update_available = version_key(&offer.version)? > version;
                rollback_available =
                    self.inventory
                        .history(&release.app)?
                        .iter()
                        .any(|candidate| {
                            candidate.present()
                                && version_key(&candidate.version).is_ok_and(|key| key < version)
                        });
            }
            inventory.push(InventoryEntry {
                app: release.app.clone(),
                catalog_version: offer.version.clone(),
                managed_files_present: managed.as_ref().is_some_and(Installation::present),
                managed,
                detected_paths: discovery::detect(release),
                update_available,
                rollback_available,
            });
        }
        Ok(inventory)
    }

    pub(crate) fn installation(&self, app: &str) -> Result<Installation> {
        let app = &self.release(app, None)?.app;
        let active = self
            .inventory
            .active(app)?
            .with_context(|| format!("instala {app} con craftctl antes de enviar trabajos"))?;
        ensure!(active.cli.is_file(), "falta la CLI administrada de {app}");
        pinned_digest(active.cli_sha256.as_deref())?;
        Ok(active)
    }

    pub(crate) fn history(&self, app: &str) -> Result<Vec<Installation>> {
        self.inventory.history(&self.release(app, None)?.app)
    }

    pub(crate) fn install(
        &mut self,
        app: &str,
        version: Option<&str>,
        format: Option<PackageFormat>,
        source: Option<&Path>,
        force: bool,
        update: bool,
    ) -> Result<Installation> {
        ensure!(
            cfg!(all(windows, target_arch = "x86_64")),
            "la instalación de aplicaciones requiere Windows x64"
        );
        let release = self.release(app, version)?.clone();
        let active = self.inventory.active(&release.app)?;
        if let Some(active) = &active {
            ensure!(
                version_key(&release.version)? >= version_key(&active.version)?,
                "usa rollback para activar una versión anterior conservada"
            );
            if update
                && active.version == release.version
                && format.is_some_and(|value| value != active.format)
            {
                anyhow::bail!("la versión ya está activa. Usa install para cambiar el formato");
            }
        } else {
            ensure!(!update, "instala la aplicación antes de actualizarla");
        }
        let format = format
            .or_else(|| release.is_local().then_some(PackageFormat::Zip))
            .or_else(|| active.as_ref().map(|item| item.format))
            .unwrap_or_default();
        if let Some(path) = source {
            ensure!(
                path.is_absolute() && path.is_dir(),
                "se requiere un directorio de paquetes absoluto"
            );
        }

        if !force
            && let Some(item) = &active
            && item.version == release.version
            && item.format == format
            && self.packages.verify(item, &release).is_ok()
        {
            return Ok(item.clone());
        }
        if !force && source.is_none() {
            for item in self.inventory.history(&release.app)? {
                if item.version == release.version
                    && item.format == format
                    && self.packages.verify(&item, &release).is_ok()
                {
                    self.inventory.activate(&release.app, &item)?;
                    return Ok(item);
                }
            }
        }

        let item = self
            .packages
            .install(&release, format, source)
            .with_context(|| format!("instalación de {} {}", release.app, release.version))?;
        self.inventory.activate(&release.app, &item)?;
        Ok(item)
    }

    pub(crate) fn rollback(&mut self, app: &str, target: Option<&str>) -> Result<Installation> {
        ensure!(
            cfg!(all(windows, target_arch = "x86_64")),
            "la reversión de aplicaciones requiere Windows x64"
        );
        let app = self.release(app, None)?.app.clone();
        let current = self
            .inventory
            .active(&app)?
            .context("la aplicación no está instalada")?;
        let version = version_key(&current.version)?;
        let history = self.inventory.history(&app)?;
        let candidate = history
            .into_iter()
            .find(|item| {
                version_key(&item.version).is_ok_and(|key| key < version)
                    && target.is_none_or(|target| item.version == target)
            })
            .context("no hay una versión anterior conservada que coincida")?;
        let release = self.release(&app, Some(&candidate.version))?;
        self.packages
            .verify(&candidate, release)
            .context("la versión anterior no pasó la verificación")?;
        self.inventory.activate(&app, &candidate)?;
        Ok(candidate)
    }
}

#[derive(Deserialize, Serialize)]
pub struct LaunchTarget {
    app: String,
    version: String,
    path: PathBuf,
    sha256: String,
}

impl LaunchTarget {
    pub(crate) fn verified(&self, root: &Path) -> Result<(PathBuf, fs::File)> {
        let release = catalog::releases(root)?
            .into_iter()
            .find(|release| release.app == self.app && release.version == self.version)
            .context("aplicación fuera del catálogo")?;
        let path = package_path(&fs::canonicalize(root)?, &release, &self.path, true)?;
        let guard = lock_verified(&path, Some(&self.sha256))?;
        Ok((path, guard))
    }
}

pub fn launch_app(root: &Path, target: &LaunchTarget) -> Result<u32> {
    launch_app_with_preferences(root, target, &[])
}

#[cfg(windows)]
pub fn launch_app_with_preferences(
    root: &Path,
    target: &LaunchTarget,
    preferences: &[(&str, String)],
) -> Result<u32> {
    use std::{
        io,
        os::windows::io::{FromRawHandle, OwnedHandle},
        ptr,
    };
    use widestring::U16CString;
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS,
        PROCESS_INFORMATION, STARTUPINFOW,
    };

    let _activation = crate::data_root::lock_editor(root, &target.app)?;
    let active = crate::store::Store::open(root)?.active(&target.app)?;
    ensure!(
        active.is_some_and(|item| item.version == target.version
            && item.gui == target.path
            && item.gui_sha256.as_deref() == Some(target.sha256.as_str())),
        "la versión activa cambió; vuelve a abrir la aplicación"
    );
    let (executable, _guard) = target.verified(root)?;
    ensure!(
        preferences.iter().all(|(name, value)| matches!(
            *name,
            "ARTCRAFT_USER_NAME"
                | "ARTCRAFT_UI_LANGUAGE"
                | "ARTCRAFT_UI_SCALE"
                | "ARTCRAFT_UI_THEME"
                | "ARTCRAFT_OPEN_MODE"
        ) && !value.contains('\0')),
        "preferencias de arranque inválidas"
    );
    let mut variables = preferences.to_vec();
    let upstream_version = catalog::upstream_version(&target.version);
    if !preferences.is_empty() {
        let path = crate::live_preferences::path(root)?;
        let path = path
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("La ruta de preferencias compartidas no es UTF-8."))?;
        variables.push(("ARTCRAFT_LIVE_PREFERENCES", path));
    }
    if target.app == "notecraft"
        && matches!(upstream_version, "0.0.34" | "0.0.37")
        && !preferences.is_empty()
    {
        let profile = crate::app_preferences::note_profile(root, preferences)?;
        let profile = profile
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("La ruta de ajustes de NoteCraft no es UTF-8."))?;
        variables.push(("NOTECRAFT_SETTINGS", profile));
    }
    if matches!(target.app.as_str(), "gridcraft" | "deckcraft")
        && upstream_version == "0.20.0"
        && !preferences.is_empty()
    {
        let profile = crate::app_preferences::office_profile(root, &target.app, preferences)?;
        let profile = profile
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("La ruta de ajustes de la aplicación no es UTF-8."))?;
        variables.push(("APPDATA", profile));
    }
    let config = match (target.app.as_str(), upstream_version) {
        ("wordcraft", "0.21.0" | "0.22.0") => Some(("WORDCRAFT_PROFILE_DIR", "WordCraft")),
        ("pdfcraft", "0.23.2") => Some(("PDFCRAFT_CONFIG_DIR", "PdfCraft")),
        _ => None,
    };
    if let Some((name, folder)) = config.filter(|_| !preferences.is_empty()) {
        let profile = crate::app_preferences::toml_profile(root, name, folder, preferences)?;
        let profile = profile
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("La ruta de ajustes de la aplicación no es UTF-8."))?;
        variables.push((name, profile));
    }
    let environment = crate::executable::child_environment(&variables);
    let parent = executable.parent().context("ruta de aplicación inválida")?;
    let directory = U16CString::from_os_str(parent)?;
    let application = U16CString::from_os_str(&executable)?;
    let mut command_line = Vec::with_capacity(application.len() + 3);
    command_line.push(u16::from(b'"'));
    command_line.extend_from_slice(application.as_slice());
    command_line.push(u16::from(b'"'));
    // These catalog releases accept UI overrides independently of their saved preferences.
    if target.app == "pdfcraft" && matches!(upstream_version, "0.23.1" | "0.23.2") {
        for (name, value) in preferences {
            let argument = match (*name, value.as_str()) {
                ("ARTCRAFT_UI_LANGUAGE", "en" | "es") => " --language ",
                ("ARTCRAFT_UI_THEME", "system" | "light" | "dark") => " --theme ",
                _ => continue,
            };
            command_line.extend(argument.encode_utf16());
            command_line.extend(value.encode_utf16());
        }
    }
    command_line.push(0);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // Disable handle inheritance so an app cannot keep craftctl's output pipe open.
    let started = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT,
            environment.as_ptr().cast(),
            directory.as_ptr(),
            &startup,
            &mut process,
        )
    };
    if started == 0 {
        return Err(io::Error::last_os_error()).context("no se pudo abrir la aplicación instalada");
    }
    // A successful call returned two owned handles. Closing them leaves the GUI process running.
    let _process = unsafe { OwnedHandle::from_raw_handle(process.hProcess) };
    let _thread = unsafe { OwnedHandle::from_raw_handle(process.hThread) };
    Ok(process.dwProcessId)
}

#[cfg(not(windows))]
pub fn launch_app_with_preferences(
    _: &Path,
    _: &LaunchTarget,
    _: &[(&str, String)],
) -> Result<u32> {
    anyhow::bail!("el lanzador de aplicaciones requiere Windows")
}
