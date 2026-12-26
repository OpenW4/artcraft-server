#[cfg(windows)]
mod windows {
    use std::{
        collections::HashMap,
        io, ptr,
        sync::Mutex,
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{GetLastError, HWND, LPARAM, RECT, SetLastError},
        UI::{
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::*,
        },
    };

    #[derive(Default)]
    pub struct Tabs(Mutex<TabState>);

    #[derive(Default)]
    struct TabState {
        windows: HashMap<String, NativeWindow>,
        closing: bool,
    }

    #[derive(Clone)]
    struct NativeWindow {
        handle: isize,
        pid: u32,
        style: isize,
        original: RECT,
        placement: WINDOWPLACEMENT,
        parent: isize,
        bounds: Option<[i32; 4]>,
        dialog_had_focus: bool,
    }

    impl NativeWindow {
        fn hwnd(&self) -> HWND {
            self.handle as HWND
        }

        fn alive(&self) -> bool {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(self.hwnd(), &mut pid) != 0 && pid == self.pid }
        }

        fn ensure_parent(&self) -> Result<bool, String> {
            unsafe {
                let window = self.hwnd();
                let parent = self.parent as HWND;
                let style = GetWindowLongPtrW(window, GWL_STYLE);
                if GetAncestor(window, GA_PARENT) == parent
                    && style & WS_CHILD as isize != 0
                    && style & WS_POPUP as isize == 0
                {
                    return Ok(false);
                }
                // A native editor can finish initializing its own frame after launch.
                SetLastError(0);
                if SetWindowLongPtrW(
                    window,
                    GWL_STYLE,
                    (style & !(WS_POPUP as isize)) | WS_CHILD as isize,
                ) == 0
                    && GetLastError() != 0
                {
                    return Err(io::Error::last_os_error().to_string());
                }
                SetLastError(0);
                if SetParent(window, parent).is_null() && GetLastError() != 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
                Ok(true)
            }
        }

        fn restore(&self) -> Result<(), String> {
            if !self.alive() {
                return Ok(());
            }
            unsafe {
                let window = self.hwnd();
                SetLastError(0);
                if SetParent(window, ptr::null_mut()).is_null() && GetLastError() != 0 {
                    let error = io::Error::last_os_error();
                    return if self.alive() {
                        Err(error.to_string())
                    } else {
                        Ok(())
                    };
                }
                if !self.alive() {
                    return Ok(());
                }
                if GetAncestor(window, GA_PARENT) == self.parent as HWND {
                    return Err("La ventana sigue vinculada al panel.".into());
                }
                SetLastError(0);
                if SetWindowLongPtrW(window, GWL_STYLE, self.style) == 0 && GetLastError() != 0 {
                    let error = io::Error::last_os_error();
                    return if self.alive() {
                        Err(error.to_string())
                    } else {
                        Ok(())
                    };
                }
                let rect = &self.original;
                SetWindowPos(
                    window,
                    ptr::null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                SetWindowPlacement(window, &self.placement);
            }
            Ok(())
        }
    }

    struct Search {
        pid: u32,
        window: HWND,
        area: i64,
    }

    unsafe extern "system" fn find_window(window: HWND, data: LPARAM) -> i32 {
        let search = unsafe { &mut *(data as *mut Search) };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid == search.pid
                && IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_NOACTIVATE as isize == 0
            {
                let mut bounds = RECT::default();
                if GetWindowRect(window, &mut bounds) != 0 {
                    let width = bounds.right - bounds.left;
                    let height = bounds.bottom - bounds.top;
                    // Renderers may create a tiny auxiliary window before showing the editor.
                    if width >= 200 && height >= 120 {
                        let area = i64::from(width) * i64::from(height);
                        if area > search.area {
                            search.area = area;
                            search.window = window;
                        }
                    }
                }
            }
        }
        1
    }

    fn find(pid: u32) -> Result<HWND, String> {
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            let mut search = Search {
                pid,
                window: ptr::null_mut(),
                area: 0,
            };
            unsafe {
                EnumWindows(Some(find_window), (&mut search as *mut Search) as LPARAM);
            }
            if !search.window.is_null() {
                return Ok(search.window);
            }
            if Instant::now() >= deadline {
                return Err(
                    "La aplicación no creó una ventana que se pueda abrir en el panel.".into(),
                );
            }
            thread::sleep(Duration::from_millis(75));
        }
    }

    impl Tabs {
        pub fn attach(&self, app: String, pid: u32, parent: isize) -> Result<(), String> {
            let window = find(pid)?;
            let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
            if tabs.closing {
                return Err("El panel se está cerrando.".into());
            }
            if let Some(previous) = tabs.windows.get(&app) {
                previous.restore()?;
                tabs.windows.remove(&app);
            }
            let mut original = RECT::default();
            unsafe {
                if GetWindowRect(window, &mut original) == 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
                let style = GetWindowLongPtrW(window, GWL_STYLE);
                let mut placement = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                if GetWindowPlacement(window, &mut placement) == 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
                // NoteCraft can restore a maximized window at startup. Convert it to a
                // normal window before changing its parent so the tab can size it.
                if IsZoomed(window) != 0 || IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                }
                let embedded = (GetWindowLongPtrW(window, GWL_STYLE)
                    & !((WS_POPUP
                        | WS_CAPTION
                        | WS_THICKFRAME
                        | WS_VISIBLE
                        | WS_MAXIMIZE
                        | WS_MINIMIZE) as isize))
                    | WS_CHILD as isize;
                let saved = NativeWindow {
                    handle: window as isize,
                    pid,
                    style,
                    original,
                    placement,
                    parent,
                    bounds: None,
                    dialog_had_focus: false,
                };
                ShowWindow(window, SW_HIDE);
                SetLastError(0);
                if SetWindowLongPtrW(window, GWL_STYLE, embedded) == 0 && GetLastError() != 0 {
                    let error = io::Error::last_os_error();
                    let _ = saved.restore();
                    return Err(error.to_string());
                }
                SetLastError(0);
                if SetParent(window, parent as HWND).is_null() && GetLastError() != 0 {
                    let error = io::Error::last_os_error();
                    let _ = saved.restore();
                    return Err(error.to_string());
                }
                tabs.windows.insert(app, saved);
            }
            Ok(())
        }

        pub fn layout(&self, app: Option<&str>, bounds: Option<[i32; 4]>) -> Result<(), String> {
            let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
            if tabs.closing {
                return Ok(());
            }
            tabs.windows.retain(|_, window| window.alive());
            for (key, window) in &mut tabs.windows {
                unsafe {
                    if let Some([x, y, width, height]) =
                        bounds.filter(|_| Some(key.as_str()) == app)
                    {
                        if width <= 0 || height <= 0 {
                            ShowWindow(window.hwnd(), SW_HIDE);
                        } else {
                            let resized = window.bounds != Some([x, y, width, height]);
                            let reattached = window.ensure_parent()?;
                            if !resized && !reattached && IsWindowVisible(window.hwnd()) != 0 {
                                continue;
                            }
                            if SetWindowPos(
                                window.hwnd(),
                                ptr::null_mut(),
                                x.max(0),
                                y.max(0),
                                width,
                                height,
                                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                            ) == 0
                            {
                                return Err(io::Error::last_os_error().to_string());
                            }
                            window.bounds = Some([x, y, width, height]);
                        }
                    } else {
                        ShowWindow(window.hwnd(), SW_HIDE);
                    }
                }
            }
            Ok(())
        }

        pub fn detach(&self, app: &str) -> Result<(), String> {
            let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
            if tabs.closing {
                return Err("El panel se está cerrando.".into());
            }
            if let Some(window) = tabs.windows.get(app) {
                window.restore()?;
                tabs.windows.remove(app);
            }
            Ok(())
        }

        pub fn detach_for_shutdown(&self) -> Result<bool, String> {
            let windows = {
                let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
                if tabs.closing {
                    return Ok(false);
                }
                tabs.closing = true;
                tabs.windows.clone()
            };
            let mut detached = Vec::new();
            let mut failed = None;
            for (app, window) in windows {
                match window.restore() {
                    Ok(()) => detached.push(app),
                    Err(error) => {
                        failed.get_or_insert_with(|| {
                            format!("No se pudo separar {app} del panel: {error}")
                        });
                    }
                }
            }
            let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
            for app in detached {
                tabs.windows.remove(&app);
            }
            if let Some(error) = failed {
                tabs.closing = false;
                return Err(error);
            }
            Ok(true)
        }

        pub fn request_close(&self, app: &str) -> Result<(), String> {
            let tabs = self.0.lock().map_err(|error| error.to_string())?;
            if tabs.closing {
                return Err("El panel se está cerrando.".into());
            }
            if let Some(window) = tabs.windows.get(app).filter(|window| window.alive()) {
                // Let the editor handle unsaved work through its normal close path.
                if unsafe { PostMessageW(window.hwnd(), WM_CLOSE, 0, 0) } == 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
            }
            Ok(())
        }

        pub fn focus(&self, app: &str, requested: bool) -> Result<bool, String> {
            let foreground = unsafe { GetForegroundWindow() };
            // Do not hold the registry lock while Windows notifies the editor about focus.
            let window = {
                let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
                if tabs.closing {
                    return Ok(false);
                }
                let Some(tab) = tabs.windows.get_mut(app).filter(|window| window.alive()) else {
                    return Ok(false);
                };
                let window = tab.hwnd();
                unsafe {
                    if IsWindowVisible(window) == 0 {
                        return Ok(false);
                    }
                    if foreground != tab.parent as HWND {
                        let mut pid = 0;
                        GetWindowThreadProcessId(foreground, &mut pid);
                        // File pickers are top-level windows in the editor process.
                        if pid == tab.pid {
                            tab.dialog_had_focus = true;
                        }
                        return Ok(false);
                    }
                }
                if !requested && !tab.dialog_had_focus {
                    return Ok(true);
                }
                window
            };
            let focused = unsafe {
                let current = GetFocus();
                if current != window && IsChild(window, current) == 0 {
                    SetFocus(window);
                }
                let current = GetFocus();
                current == window || IsChild(window, current) != 0
            };
            if focused {
                let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
                if let Some(tab) = tabs.windows.get_mut(app).filter(|tab| tab.hwnd() == window) {
                    tab.dialog_had_focus = false;
                }
            }
            Ok(focused)
        }

        pub fn open_apps(&self) -> Result<Vec<String>, String> {
            let mut tabs = self.0.lock().map_err(|error| error.to_string())?;
            tabs.windows.retain(|_, window| window.alive());
            Ok(tabs.windows.keys().cloned().collect())
        }
    }

    #[cfg(test)]
    struct Fixture(HWND);

    #[cfg(test)]
    impl Drop for Fixture {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }

    #[cfg(test)]
    fn fixture(visible: bool) -> Fixture {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let style = WS_OVERLAPPEDWINDOW | if visible { WS_VISIBLE } else { 0 };
        let handle = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                style,
                100,
                100,
                480,
                320,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!handle.is_null(), "{}", io::Error::last_os_error());
        Fixture(handle)
    }

    #[cfg(test)]
    #[test]
    fn hosts_and_restores_a_native_window() {
        let host = fixture(false);
        let app = fixture(true);
        let tabs = Tabs::default();
        unsafe {
            assert!(GetParent(app.0).is_null());
            ShowWindow(app.0, SW_MAXIMIZE);
            assert_ne!(IsZoomed(app.0), 0);
        }
        tabs.attach("example".into(), std::process::id(), host.0 as isize)
            .unwrap();
        tabs.layout(Some("example"), Some([15, 20, 410, 270]))
            .unwrap();
        unsafe {
            assert_eq!(GetParent(app.0), host.0);
            assert_ne!(GetWindowLongPtrW(app.0, GWL_STYLE) & WS_CHILD as isize, 0);
            assert_eq!(IsZoomed(app.0), 0);
            SetParent(app.0, ptr::null_mut());
        }
        tabs.layout(Some("example"), Some([15, 20, 410, 270]))
            .unwrap();
        unsafe {
            assert_eq!(GetAncestor(app.0, GA_PARENT), host.0);
        }
        tabs.layout(None, None).unwrap();
        unsafe {
            assert_eq!(GetWindowLongPtrW(app.0, GWL_STYLE) & WS_VISIBLE as isize, 0);
        }
        assert!(tabs.detach_for_shutdown().unwrap());
        drop(host);
        unsafe {
            assert_ne!(IsWindow(app.0), 0);
            assert!(GetParent(app.0).is_null());
            assert_eq!(GetWindowLongPtrW(app.0, GWL_STYLE) & WS_CHILD as isize, 0);
            assert_ne!(IsWindowVisible(app.0), 0);
            assert_ne!(IsZoomed(app.0), 0);
        }
    }

    #[cfg(test)]
    #[test]
    fn closing_a_tab_waits_for_the_editor_to_close() {
        let host = fixture(false);
        let app = fixture(true);
        let tabs = Tabs::default();
        tabs.attach("example".into(), std::process::id(), host.0 as isize)
            .unwrap();

        for cancel in [true, false] {
            tabs.request_close("example").unwrap();
            assert_eq!(tabs.open_apps().unwrap(), ["example"]);
            let mut message = MSG::default();
            unsafe {
                assert_ne!(
                    PeekMessageW(&mut message, app.0, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                    0
                );
                if !cancel {
                    DispatchMessageW(&message);
                }
            }
        }
        assert!(tabs.open_apps().unwrap().is_empty());
    }

    #[cfg(test)]
    #[test]
    #[ignore = "requires a desktop session and five GUI executables in ARTCRAFT_TAB_TEST_PACKAGES"]
    fn hosts_installed_applications() {
        use std::{
            env, fs,
            path::Path,
            process::{Child, Command},
        };
        struct Application(Child);
        impl Drop for Application {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        struct Host {
            hwnd: isize,
            stop: std::sync::mpsc::Sender<()>,
            thread: Option<thread::JoinHandle<()>>,
        }
        impl Drop for Host {
            fn drop(&mut self) {
                let _ = self.stop.send(());
                if let Some(thread) = self.thread.take() {
                    let _ = thread.join();
                }
            }
        }
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let (stop, shutdown) = std::sync::mpsc::channel();
        let thread = thread::spawn(move || {
            let window = fixture(true);
            ready.send(window.0 as isize).unwrap();
            while matches!(
                shutdown.recv_timeout(Duration::from_millis(5)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                unsafe {
                    let mut message = MSG::default();
                    while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        });
        let host = Host {
            hwnd: started.recv().unwrap(),
            stop,
            thread: Some(thread),
        };
        let packages = env::var_os("ARTCRAFT_TAB_TEST_PACKAGES").unwrap();
        let selected = env::var("ARTCRAFT_TAB_TEST_APP").ok();
        let data = std::env::temp_dir().join(format!("artcraft-tabs-{}", std::process::id()));
        let apps = [
            "wordcraft",
            "gridcraft",
            "deckcraft",
            "pdfcraft",
            "notecraft",
        ];
        if let Some(selected) = selected.as_deref() {
            assert!(
                apps.contains(&selected),
                "Aplicación de prueba desconocida: {selected}"
            );
        }
        for name in apps {
            if selected.as_deref().is_some_and(|selected| selected != name) {
                continue;
            }
            let app_dir = data.join(name);
            let notebooks_dir = app_dir.join("notebooks");
            fs::create_dir_all(&notebooks_dir).unwrap();
            let executable = Path::new(&packages).join(name).join(format!("{name}.exe"));
            let Application(child) = &Application(
                Command::new(&executable)
                    .current_dir(executable.parent().unwrap())
                    .env("APPDATA", &app_dir)
                    .env("LOCALAPPDATA", &app_dir)
                    .env("NOTECRAFT_NOTEBOOKS", notebooks_dir)
                    .env("ARTCRAFT_UI_LANGUAGE", "en")
                    .env("ARTCRAFT_UI_THEME", "dark")
                    .spawn()
                    .unwrap_or_else(|error| panic!("{name}: {error}")),
            );
            let pid = child.id();
            let window = find(pid).unwrap_or_else(|error| panic!("{name}: {error}"));
            unsafe {
                assert!(GetParent(window).is_null(), "{name}");
            }
            let tabs = Tabs::default();
            tabs.attach(name.into(), pid, host.hwnd)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            tabs.layout(Some(name), Some([0, 0, 400, 250])).unwrap();
            unsafe {
                assert_eq!(GetParent(window), host.hwnd as HWND, "{name}");
                assert_ne!(IsWindowVisible(window), 0, "{name}");
            }
            tabs.detach(name).unwrap();
            unsafe {
                assert!(GetParent(window).is_null(), "{name}");
            }
            eprintln!("{name}: ventana, pestaña, ventana");
        }
    }
}

#[cfg(windows)]
pub use windows::Tabs;
