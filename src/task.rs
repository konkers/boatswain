//! Task types: the run context, the work itself, errors, and the options
//! cargo-based tasks carry.

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, ExitStatus};

use console::Emoji;
use thiserror::Error;

use crate::{env, ui};

/// The rustup toolchain a cargo-based task runs under.
#[derive(Clone, Copy, Default)]
pub enum Toolchain {
    /// No override: the toolchain `rust-toolchain.toml` pins — or the
    /// installed default — applies. The default.
    #[default]
    Stable,
    Beta,
    Nightly,
}

impl Toolchain {
    /// The rustup toolchain word to prepend to the cargo invocation;
    /// `Stable` prepends nothing.
    fn word(self) -> Option<&'static str> {
        match self {
            Self::Stable => None,
            Self::Beta => Some("+beta"),
            Self::Nightly => Some("+nightly"),
        }
    }
}

/// Options for tasks that invoke cargo. `toolchain` is the only member
/// today; future cargo-wide options join the struct without changing
/// factory signatures.
#[derive(Clone, Copy, Default)]
pub struct CargoOptions {
    /// The toolchain to run under.
    pub toolchain: Toolchain,
}

impl CargoOptions {
    /// Options for `toolchain` — shorthand for the struct literal.
    #[must_use]
    pub const fn new(toolchain: Toolchain) -> Self {
        Self { toolchain }
    }
}

/// Options for the coverage task: the packages to leave out of the report.
/// The library cannot know a consumer's package names, so the exclusions
/// are supplied here — the `llvm-cov` invocation itself stays in the
/// library, and a consumer never hand-writes it.
#[derive(Clone, Default)]
pub struct CoverageOptions {
    /// Packages to exclude, each passed to `llvm-cov` as `--exclude`.
    pub exclude: Vec<String>,
}

/// Why a task failed. Carries what the runner needs for failure formatting:
/// the rendered command (re-run hint), the exit status, and captured output
/// (aggregate mode).
#[derive(Debug, Error)]
pub enum TaskError {
    /// The task's command exited non-zero.
    #[error("`{command}` {status}")]
    Failed {
        command: String,
        status: ExitStatus,
        stdout: String,
        stderr: String,
    },

    /// The command could not be launched at all.
    #[error("could not launch `{command}`: {source}")]
    Launch { command: String, source: io::Error },

    /// Anything else the task's code produced.
    #[error("{0}")]
    Other(Box<dyn Error>),
}

/// How a task's commands execute: streamed to the terminal for a single
/// task, captured for an aggregate.
#[derive(Clone, Copy)]
pub(crate) enum OutputMode {
    Stream,
    Capture,
}

/// Everything a task needs to know about where it runs, plus how its
/// commands should execute.
pub struct Context {
    /// The workspace root directory.
    pub root: PathBuf,

    output: OutputMode,
}

impl Context {
    pub(crate) fn new(root: PathBuf, output: OutputMode) -> Self {
        Self { root, output }
    }

    /// A command rooted at the workspace with cargo-injected env removed.
    #[must_use]
    pub fn command(&self, program: &str) -> Command {
        Command::new(program, &self.root, self.output)
    }

    /// A `cargo` command with `options` applied — the toolchain word
    /// today, future cargo-wide options as they join the struct.
    #[must_use]
    pub fn cargo(&self, options: CargoOptions) -> Command {
        let mut command = self.command("cargo");
        if let Some(word) = options.toolchain.word() {
            command = command.arg(word);
        }
        command
    }
}

/// A child command under construction: the program, arguments, and
/// environment for one spawned process, rooted at the workspace with
/// cargo-injected env removed. The builder tracks the invocation so
/// failures can carry a copy-pasteable re-run hint.
pub struct Command {
    program: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    inner: process::Command,
    output: OutputMode,
}

impl Command {
    pub(crate) fn new(program: &str, root: &Path, output: OutputMode) -> Self {
        let mut inner = process::Command::new(program);
        inner.current_dir(root);
        env::clean_cargo_env(&mut inner);
        Self {
            program: program.to_owned(),
            args: Vec::new(),
            envs: Vec::new(),
            inner,
            output,
        }
    }

    /// Append an argument.
    #[must_use]
    pub fn arg(self, arg: &str) -> Self {
        let mut command = self;
        command.args.push(arg.to_owned());
        command.inner.arg(arg);
        command
    }

    /// Append several arguments.
    #[must_use]
    pub fn args<I, S>(self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut command = self;
        for arg in args {
            let arg = arg.as_ref();
            command.args.push(arg.to_owned());
            command.inner.arg(arg);
        }
        command
    }

    /// Set an environment variable for the command.
    #[must_use]
    pub fn env(self, key: &str, value: &str) -> Self {
        let mut command = self;
        command.envs.push((key.to_owned(), value.to_owned()));
        command.inner.env(key, value);
        command
    }

    /// Execute per the context's output mode: stream to the terminal for
    /// a single task, capture for an aggregate. Errors carry the rendered
    /// command.
    ///
    /// # Errors
    ///
    /// Returns [`TaskError::Launch`] when the program could not be spawned
    /// at all, and [`TaskError::Failed`] when it ran and exited non-zero.
    pub fn run(mut self) -> Result<(), TaskError> {
        let command = self.render();
        match self.output {
            OutputMode::Stream => {
                eprintln!("{}", ui::format_running_line(&command));
                let status = self.inner.status().map_err(|source| TaskError::Launch {
                    command: command.clone(),
                    source,
                })?;
                if status.success() {
                    return Ok(());
                }
                Err(TaskError::Failed {
                    command,
                    status,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            }
            OutputMode::Capture => {
                let output = self.inner.output().map_err(|source| TaskError::Launch {
                    command: command.clone(),
                    source,
                })?;
                if output.status.success() {
                    return Ok(());
                }
                Err(TaskError::Failed {
                    command,
                    status: output.status,
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                })
            }
        }
    }

    /// The rendered invocation: environment prefixes, then program, then
    /// arguments — the shape the re-run hints show.
    pub(crate) fn render(&self) -> String {
        ui::format_shell_command(&self.program, &self.args, &self.envs)
    }
}

/// Builds a task's success report, given the run context.
pub type SuccessReportFn = fn(&Context) -> Option<String>;

/// The work itself, given the run context.
pub type RunFn = Box<dyn Fn(&Context) -> Result<(), TaskError>>;

/// A task: presentation metadata plus the work itself. Every field is
/// public and the task is filled out inline — there is no builder.
pub struct Task {
    /// The subcommand name.
    pub name: &'static str,

    /// The one-line description shown by `--help`.
    pub about: &'static str,

    /// The headline shown while the task runs.
    pub status: &'static str,

    /// The task's emoji.
    pub emoji: Emoji<'static, 'static>,

    /// Shown when the task's program could not be launched at all.
    pub install_hint: Option<&'static str>,

    /// Builds the report printed under the task line after a success.
    pub success_report: Option<SuccessReportFn>,

    /// The task's work.
    pub run: RunFn,
}

/// A named aggregate command: runs its task list behind one spinner with a
/// closing summary.
pub struct Aggregate {
    /// The subcommand name.
    pub name: &'static str,

    /// The one-line description shown by `--help`.
    pub about: &'static str,

    /// The tasks to run, in order (cheapest-first), by name. Every name
    /// must match a registered task; a mismatch is a startup error
    /// (exit code 2).
    pub tasks: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        Context::new(PathBuf::from("."), OutputMode::Stream)
    }

    #[test]
    fn command_renders_env_prefixes_then_program_then_args() {
        let command = context()
            .command("cargo")
            .env("RUSTDOCFLAGS", "-D warnings")
            .args(["doc", "--no-deps", "--locked"]);

        assert_eq!(
            command.render(),
            "RUSTDOCFLAGS=\"-D warnings\" cargo doc --no-deps --locked"
        );
    }

    #[test]
    fn cargo_command_carries_the_toolchain_word() {
        let context = context();

        let stable = context
            .cargo(CargoOptions::default())
            .args(["fmt", "--all"]);
        assert_eq!(stable.render(), "cargo fmt --all");

        let beta = context
            .cargo(CargoOptions::new(Toolchain::Beta))
            .args(["fmt"]);
        assert_eq!(beta.render(), "cargo +beta fmt");

        let nightly = context
            .cargo(CargoOptions::new(Toolchain::Nightly))
            .args(["fmt"]);
        assert_eq!(nightly.render(), "cargo +nightly fmt");
    }
}
