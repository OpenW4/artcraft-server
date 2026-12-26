use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr, thread,
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, WAIT_OBJECT_0},
    System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
    },
};

fn event_name(pid: u32) -> Vec<u16> {
    format!("Global\\ArtCraftServer.DesktopClose.{pid}")
        .encode_utf16()
        .chain([0])
        .collect()
}

pub fn listen(mut close: impl FnMut() -> bool + Send + 'static) -> io::Result<()> {
    let name = event_name(std::process::id());
    // Windows Installer can run outside the panel's interactive session.
    let handle = unsafe { CreateEventW(ptr::null(), 0, 0, name.as_ptr()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let event = unsafe { OwnedHandle::from_raw_handle(handle) };
    thread::Builder::new()
        .name("desktop-shutdown".into())
        .spawn(move || {
            while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                if !close() {
                    break;
                }
            }
        })?;
    Ok(())
}

pub fn request(pid: u32) -> io::Result<bool> {
    let name = event_name(pid);
    let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if handle.is_null() {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
            Ok(false)
        } else {
            Err(error)
        };
    }
    let event = unsafe { OwnedHandle::from_raw_handle(handle) };
    if unsafe { SetEvent(event.as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(true)
}
