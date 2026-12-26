#[cfg(windows)]
mod app_preferences;
pub mod backup;
pub mod data_root;
#[cfg(windows)]
pub mod desktop_shutdown;
pub mod diagnostics;
pub mod engine;
mod executable;
pub mod ipc;

mod catalog;
mod discovery;
mod editor_update;
mod packages;
mod store;

mod headless;
mod job_store;
pub mod jobs;
pub mod live_preferences;
mod process_group;
mod queue;
mod snapshot;

mod automation;
pub mod mcp;

mod msi;
#[cfg(windows)]
pub mod server_update;
