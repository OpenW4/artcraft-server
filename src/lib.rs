pub mod engine;
pub mod ipc;

mod catalog;
mod discovery;
mod packages;
mod store;

mod headless;
mod job_store;
pub mod jobs;
mod process_group;
mod queue;
mod snapshot;

mod automation;
pub mod mcp;

mod msi;
#[cfg(windows)]
pub mod server_update;
