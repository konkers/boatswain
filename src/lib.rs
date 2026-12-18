//! A reusable library for building `cargo xtask` runners.
//!
//! A consumer defines its tasks in Rust — the standard checks the library
//! ships, plus tasks of its own — and the library supplies everything
//! around them: the CLI, streaming and captured execution, the spinner UI,
//! failure reports, and exit codes. See `docs/DESIGN.md` for the full
//! design.

mod cli;
mod env;
mod runner;
mod task;
pub mod tasks;
mod ui;

pub use console::Emoji;

pub use crate::cli::run;
pub use crate::task::{
    Aggregate, CargoOptions, Command, Context, CoverageOptions, RunFn, SuccessReportFn, Task,
    TaskError, Toolchain,
};
