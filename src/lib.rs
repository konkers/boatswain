//! A reusable library for building `cargo xtask` runners.
//!
//! `boatswain` provides a structure and pre-baked common tasks for a
//! project's xtask automation crate.
//!
//! Features include:
//!
//! * CLI and argument parsing
//! * Multi-step aggregate tasks with nice UI and input capture.
//! * Bundled set of common [`tasks`]
//! * Extensible with repo specific tasks and flows
//!
//! An example can be found in this crate's own `xtask/` implementation.
//!
//! # Bundled tasks
//!
//! The [`tasks`] module contains a set of commonly used tasks.
//!
//! * [`fmt`][tasks::fmt] — Check formatting
//! * [`machete`][tasks::machete] — Check for unused dependencies
//! * [`deny`][tasks::deny] — Check dependency licenses and security advisories
//! * [`clippy`][tasks::clippy] — Run lints, denying warnings
//! * [`doc`][tasks::doc] — Build documentation, denying warnings
//! * [`check`][tasks::check] — Type-check all targets
//! * [`test`][tasks::test] — Run the test suite
//! * [`coverage`][tasks::coverage] — Report test coverage
//!
//! # Setup
//!
//! Adding a `boatswain` based xtask to your repo is quick and simple.
//!
//! ## Add a local `xtask` crate
//!
//! `xtask/Cargo.toml` with a dependency on boatswain:
//!
//! ```toml
//! [package]
//! name = "xtask"
//! version = "0.1.0"
//! edition = "2024"
//! publish = false
//!
//! [dependencies]
//! # TODO: replace with crates.io dep when available
//! boatswain = { path = ".." }
//! ```
//!
//! `src/main.rs`:
//!
//! ```no_run
//! use std::process::ExitCode;
//!
//! use boatswain::{Aggregate, CargoOptions, Emoji, Task, tasks};
//!
//! fn main() -> ExitCode {
//!     let tasks = [
//!         tasks::fmt(CargoOptions::default()),
//!         tasks::clippy(CargoOptions::default()),
//!         tasks::doc(CargoOptions::default()),
//!         tasks::test(CargoOptions::default()),
//!         greet(),
//!     ];
//!
//!     let aggregates = [Aggregate {
//!         name: "ci",
//!         about: "Run every check, cheapest first",
//!         tasks: ["fmt", "clippy", "doc", "test"].map(String::from).to_vec(),
//!     }];
//!
//!     boatswain::run(&tasks, &aggregates)
//! }
//!
//! // An example repository specific task.
//! fn greet() -> Task {
//!     Task {
//!         name: "greet",
//!         about: "Say hello",
//!         status: "Saying hello",
//!         emoji: Emoji("👋 ", ""),
//!         install_hint: None,
//!         success_report: None,
//!         run: Box::new(|ctx| {
//!             println!("hello from {}", ctx.root.display());
//!             Ok(())
//!         }),
//!     }
//! }
//! ```
//!
//! ## Create the xtask alias
//!
//! In order for the `cargo xtask` subcommand to work, an alias needs be
//! added redirecting to the local `xtask` crate.
//!
//! Add the following to `.cargo/config.toml`:
//!
//! ```toml
//! [alias]
//! xtask = "run -p xtask"
//! ```
//!
//! ## Add the xtask crate as a workspace member
//!
//! Add the `xtask` crate to the root `Cargo.toml`:
//!
//! ```toml
//! [workspace]
//! members = ["xtask"]
//! ```
//!
//! # AI Disclosure
//! This crate was created with the assistance of Pi (Qwen4-35B-A3B via Strata).
//! Its development has been led and reviewed by humans.
//!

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
