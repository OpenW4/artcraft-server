#![cfg_attr(windows, windows_subsystem = "windows")]

use anyhow::{Context, Result};
use artcraft_server::ipc::{self, Action};
use clap::{Parser, ValueEnum};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

#[derive(Clone, ValueEnum)]
enum Mode {
    Start,
    Stop,
    Update,
}

#[derive(Parser)]
struct Options {
    mode: Mode,
    #[arg(long)]
    data_dir: Option<PathBuf>,
    #[arg(long)]
    engine: Option<PathBuf>,
    #[cfg(windows)]
    #[arg(long)]
    desktop: Option<PathBuf>,
}

struct Instance {
    data_dir: PathBuf,
    engine: PathBuf,
    #[cfg(windows)]
    desktop: Option<PathBuf>,
}

fn main() {
    let options = Options::parse();
    let instance = (|| -> Result<Instance> {
        Ok(Instance {
            data_dir: options.data_dir.map_or_else(ipc::default_root, Ok)?,
            engine: options.engine.map_or_else(
                || {
                    Ok::<_, std::io::Error>(
                        std::env::current_exe()?.with_file_name("craft-server.exe"),
                    )
                },
                Ok,
            )?,
            #[cfg(windows)]
            desktop: options.desktop,
        })
    })();
    let Ok(instance) = instance else {
        std::process::exit(1)
    };
    let result = match options.mode {
        Mode::Start => start(&instance),
        Mode::Stop => stop(&instance),
        #[cfg(windows)]
        Mode::Update => artcraft_server::server_update::check(&instance.data_dir, &instance.engine),
        #[cfg(not(windows))]
        Mode::Update => Err(anyhow::anyhow!("las actualizaciones requieren Windows")),
    };
    if let Err(error) = result {
        if let Ok(mut log) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(instance.data_dir.join("msi-maintenance.log"))
        {
            let _ = writeln!(log, "{error:#}");
        }
        std::process::exit(1);
    }
}

fn bounded(root: &Path, action: Action) -> Result<serde_json::Value> {
    let root = root.to_owned();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = send.send(ipc::request(&root, action));
    });
    receive
        .recv_timeout(Duration::from_secs(8))
        .context("el motor no respondió al instalador")?
}

fn start(options: &Instance) -> Result<()> {
    artcraft_server::data_root::prepare_launch_directory(&options.data_dir)?;
    if bounded(&options.data_dir, Action::Status).is_ok() {
        return Ok(());
    }
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(options.data_dir.join("desktop-engine.log"))?;
    let mut command = Command::new(&options.engine);
    command
        .arg("--data-dir")
        .arg(&options.data_dir)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .env_remove("ARTCRAFT_AI_API_KEY");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    command
        .spawn()
        .context("no se pudo iniciar el motor instalado")?;
    Ok(())
}

#[cfg(windows)]
fn stop(options: &Instance) -> Result<()> {
    if let Some(desktop) = &options.desktop {
        windows::close_desktop(desktop)?;
    }
    // Check installed image paths even if IPC is temporarily unavailable.
    for process in windows::installed_processes(&options.engine, true)? {
        let status = bounded(&options.data_dir, Action::Status).ok();
        if status.and_then(|value| value["pid"].as_u64()) == Some(u64::from(process.pid))
            && bounded(&options.data_dir, Action::Shutdown).is_ok()
            && process.wait(8000)?
        {
            continue;
        }
        // A previous portable release installed by the baseline does not understand Shutdown.
        // This handle was opened for the exact installed image and cannot follow a reused PID.
        process.terminate()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn stop(_: &Instance) -> Result<()> {
    anyhow::bail!("el instalador requiere Windows")
}

#[cfg(windows)]
mod windows {
    use anyhow::{Result, ensure};
    use std::{
        ffi::OsString,
        fs, io,
        os::windows::{
            ffi::OsStringExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        path::{Path, PathBuf},
    };
    use windows_sys::Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    };

    pub(super) struct InstalledProcess {
        pub pid: u32,
        handle: OwnedHandle,
    }

    impl InstalledProcess {
        pub fn wait(&self, milliseconds: u32) -> Result<bool> {
            match unsafe { WaitForSingleObject(self.handle.as_raw_handle(), milliseconds) } {
                WAIT_OBJECT_0 => Ok(true),
                WAIT_TIMEOUT => Ok(false),
                _ => Err(io::Error::last_os_error().into()),
            }
        }

        pub fn terminate(&self) -> Result<()> {
            if !self.wait(0)? {
                let ok = unsafe { TerminateProcess(self.handle.as_raw_handle(), 0) };
                ensure!(
                    ok != 0 || self.wait(0)?,
                    "no se pudo detener el motor instalado"
                );
            }
            ensure!(self.wait(10000)?, "el motor instalado sigue activo");
            Ok(())
        }
    }

    fn image(handle: HANDLE) -> Option<PathBuf> {
        let mut path = vec![0_u16; 32768];
        let mut size = path.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut size) };
        if ok == 0 {
            return None;
        }
        fs::canonicalize(PathBuf::from(OsString::from_wide(&path[..size as usize]))).ok()
    }

    pub fn installed_processes(path: &Path, terminate: bool) -> Result<Vec<InstalledProcess>> {
        let expected = match fs::canonicalize(path) {
            Ok(path) => path,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let Some(filename) = expected.file_name() else {
            return Ok(Vec::new());
        };
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error().into());
        }
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
        let mut found = Vec::new();
        while next != 0 {
            let length = entry
                .szExeFile
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = OsString::from_wide(&entry.szExeFile[..length]);
            if name.eq_ignore_ascii_case(filename) {
                let pid = entry.th32ProcessID;
                let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
                let handle = unsafe { OpenProcess(rights, 0, pid) };
                if !handle.is_null() {
                    let mut handle = unsafe { OwnedHandle::from_raw_handle(handle) };
                    if image(handle.as_raw_handle()).as_ref() == Some(&expected) {
                        if terminate {
                            let writable =
                                unsafe { OpenProcess(rights | PROCESS_TERMINATE, 0, pid) };
                            if writable.is_null() {
                                return Err(io::Error::last_os_error().into());
                            }
                            let writable = unsafe { OwnedHandle::from_raw_handle(writable) };
                            ensure!(
                                image(writable.as_raw_handle()).as_ref() == Some(&expected),
                                "cambió la identidad del motor durante la actualización"
                            );
                            handle = writable;
                        }
                        found.push(InstalledProcess { pid, handle });
                    }
                }
            }
            next = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
        }
        Ok(found)
    }

    struct CloseRequest {
        pid: u32,
        posted: bool,
    }

    unsafe extern "system" fn close_window(window: HWND, request: LPARAM) -> i32 {
        let request = unsafe { &mut *(request as *mut CloseRequest) };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid == request.pid && PostMessageW(window, WM_CLOSE, 0, 0) != 0 {
                request.posted = true;
            }
        }
        1
    }

    pub fn close_desktop(path: &Path) -> Result<()> {
        for process in installed_processes(path, false)? {
            if !artcraft_server::desktop_shutdown::request(process.pid)? {
                let mut request = CloseRequest {
                    pid: process.pid,
                    posted: false,
                };
                unsafe {
                    EnumWindows(
                        Some(close_window),
                        (&mut request as *mut CloseRequest) as LPARAM,
                    );
                }
                if !request.posted {
                    ensure!(
                        process.wait(0)?,
                        "Windows Installer no pudo solicitar el cierre al panel activo"
                    );
                    continue;
                }
            }
            ensure!(
                process.wait(20000)?,
                "el panel no completó el cierre seguro; se canceló la actualización"
            );
        }
        Ok(())
    }
}
