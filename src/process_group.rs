#[cfg(windows)]
mod windows {
    use anyhow::{Context, Result};
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::Child,
        ptr::null,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    pub(crate) struct ProcessGroup(OwnedHandle);

    impl ProcessGroup {
        pub(crate) fn new() -> Result<Self> {
            // The job handle stays private and closes when its owner exits.
            let handle = unsafe { CreateJobObjectW(null(), null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error()).context("no se pudo crear el Job Object");
            }
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = unsafe {
                SetInformationJobObject(
                    handle.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error())
                    .context("no se pudo configurar el Job Object");
            }
            Ok(Self(handle))
        }

        pub(crate) fn attach(&self, child: &Child) -> Result<()> {
            let ok =
                unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) };
            if ok == 0 {
                return Err(io::Error::last_os_error())
                    .context("no se pudo aislar el proceso de la CLI");
            }
            Ok(())
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::ProcessGroup;

#[cfg(not(windows))]
pub(crate) struct ProcessGroup;

#[cfg(not(windows))]
impl ProcessGroup {
    pub(crate) fn new() -> anyhow::Result<Self> {
        anyhow::bail!("la ejecución headless requiere Windows")
    }

    pub(crate) fn attach(&self, _: &std::process::Child) -> anyhow::Result<()> {
        anyhow::bail!("la ejecución headless requiere Windows")
    }
}
