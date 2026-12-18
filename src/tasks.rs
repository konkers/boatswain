//! The standard tasks nearly every Rust repo runs, as factories taking
//! [`CargoOptions`]. There is no bundled default set: consumers compose the
//! tasks they want.

use std::path::Path;
use std::{env, process};

use console::{self, Emoji};

use crate::env as cargo_env;
use crate::task::{CargoOptions, Context, CoverageOptions, Task, TaskError};

/// Check formatting.
#[must_use]
pub fn fmt(options: CargoOptions) -> Task {
    Task {
        name: "fmt",
        about: "Check formatting",
        status: "Checking formatting",
        emoji: Emoji("🌸 ", ""),
        install_hint: None,
        success_report: None,
        run: Box::new(move |ctx| fmt_run(ctx, options)),
    }
}

/// The work behind the `fmt` task. Keeping it in a named function makes
/// the closure above a thin forwarder and the logic directly testable.
fn fmt_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options)
        .args(["fmt", "--all", "--", "--check"])
        .run()
}

/// Check for unused dependencies.
#[must_use]
pub fn machete(options: CargoOptions) -> Task {
    Task {
        name: "machete",
        about: "Check for unused dependencies",
        status: "Checking for unused dependencies",
        emoji: Emoji("🔪 ", ""),
        install_hint: Some("cargo install cargo-machete --locked"),
        success_report: None,
        run: Box::new(move |ctx| machete_run(ctx, options)),
    }
}

/// The work behind the `machete` task.
fn machete_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options).args(["machete"]).run()
}

/// Check dependency licenses and security advisories.
#[must_use]
pub fn deny(options: CargoOptions) -> Task {
    Task {
        name: "deny",
        about: "Check dependency licenses and security advisories",
        status: "Checking dependency licenses and security advisories",
        emoji: Emoji("📜 ", ""),
        install_hint: Some("cargo install cargo-deny --locked"),
        success_report: None,
        run: Box::new(move |ctx| deny_run(ctx, options)),
    }
}

/// The work behind the `deny` task.
fn deny_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options).args(["deny", "--locked", "check"]).run()
}

/// Run lints, denying warnings.
#[must_use]
pub fn clippy(options: CargoOptions) -> Task {
    Task {
        name: "clippy",
        about: "Run lints, denying warnings",
        status: "Running lints",
        emoji: Emoji("📎 ", ""),
        install_hint: None,
        success_report: None,
        run: Box::new(move |ctx| clippy_run(ctx, options)),
    }
}

/// The work behind the `clippy` task.
fn clippy_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options)
        .args([
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ])
        .run()
}

/// Build documentation, denying warnings.
#[must_use]
pub fn doc(options: CargoOptions) -> Task {
    Task {
        name: "doc",
        about: "Build documentation, denying warnings",
        status: "Building documentation",
        emoji: Emoji("📚 ", ""),
        install_hint: None,
        success_report: None,
        run: Box::new(move |ctx| doc_run(ctx, options)),
    }
}

/// The work behind the `doc` task.
fn doc_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options)
        .env("RUSTDOCFLAGS", "-D warnings")
        .args(["doc", "--no-deps", "--workspace", "--locked"])
        .run()
}

/// Type-check all targets.
#[must_use]
pub fn check(options: CargoOptions) -> Task {
    Task {
        name: "check",
        about: "Type-check all targets",
        status: "Type-checking all targets",
        emoji: Emoji("🔍 ", ""),
        install_hint: None,
        success_report: None,
        run: Box::new(move |ctx| check_run(ctx, options)),
    }
}

/// The work behind the `check` task.
fn check_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options)
        .args(["check", "--workspace", "--all-targets", "--locked"])
        .run()
}

/// Run the test suite.
#[must_use]
pub fn test(options: CargoOptions) -> Task {
    Task {
        name: "test",
        about: "Run the test suite",
        status: "Running the test suite",
        emoji: Emoji("🧪 ", ""),
        install_hint: None,
        success_report: None,
        run: Box::new(move |ctx| test_run(ctx, options)),
    }
}

/// The work behind the `test` task.
fn test_run(ctx: &Context, options: CargoOptions) -> Result<(), TaskError> {
    ctx.cargo(options)
        .args(["test", "--workspace", "--locked"])
        .run()
}

/// Report test coverage, excluding the packages in `coverage`.
#[must_use]
pub fn coverage(cargo: CargoOptions, coverage: CoverageOptions) -> Task {
    Task {
        name: "coverage",
        about: "Report test coverage",
        status: "Measuring test coverage",
        emoji: Emoji("📊 ", ""),
        install_hint: Some("cargo install cargo-llvm-cov --locked"),
        success_report: Some(report_coverage),
        run: Box::new(move |ctx| coverage_run(ctx, cargo, &coverage)),
    }
}

/// The work behind the `coverage` task. The library owns the `llvm-cov`
/// invocation; [`CoverageOptions::exclude`] is the one part a consumer
/// supplies, because only the consumer knows which packages are not what
/// the report measures (a repo's own xtask crate, say).
fn coverage_run(
    ctx: &Context,
    cargo: CargoOptions,
    coverage: &CoverageOptions,
) -> Result<(), TaskError> {
    let mut command = ctx
        .cargo(cargo)
        .args(["llvm-cov", "--workspace", "--locked", "--html"]);
    for package in &coverage.exclude {
        command = command.arg("--exclude").arg(package);
    }
    command.run()
}

/// Name the coverage report, once one has been written.
fn report_coverage(ctx: &Context) -> Option<String> {
    let report = ctx.root.join("target/llvm-cov/html/index.html");
    if !report.exists() {
        return None;
    }

    // Shown relative to where the task was invoked, falling back to the
    // absolute path when the report is outside that directory.
    let cwd = env::current_dir().unwrap_or_default();
    let shown = report.strip_prefix(&cwd).unwrap_or(&report);

    let percent = read_line_coverage(&ctx.root).map_or_default(format_coverage_percent);
    let line = format!(
        "{percent} {} {}",
        console::style("report:").cyan(),
        shown.display()
    );

    Some(line)
}

/// Line coverage of the last measured run, as a percentage.
///
/// Re-reads the profiling data llvm-cov already wrote, which is far cheaper
/// than measuring again.
fn read_line_coverage(root: &Path) -> Option<f64> {
    let mut command = process::Command::new("cargo");
    command
        .args(["llvm-cov", "report", "--json", "--summary-only"])
        .current_dir(root);
    cargo_env::clean_cargo_env(&mut command);

    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }

    // The summary nests as `"totals": { … "lines": { … "percent": <n> } }`,
    // read directly rather than pulling in a JSON parser for one number.
    let json = String::from_utf8(output.stdout).ok()?;
    let totals = json.split_once("\"totals\"")?.1;
    let lines = totals.split_once("\"lines\"")?.1;
    let percent = lines.split_once("\"percent\":")?.1;
    let end = percent.find([',', '}'])?;
    percent[..end].trim().parse().ok()
}

/// A coverage percentage, colored by how healthy it is.
fn format_coverage_percent(percent: f64) -> String {
    let text = console::style(format!("[{percent:.0}%]"));
    let colored = match percent {
        p if p > 95.0 => text.green(),
        p if p > 80.0 => text.yellow(),
        _ => text.red(),
    };
    colored.to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::task::{OutputMode, Toolchain};

    fn context(root: &Path) -> Context {
        // Capture mode keeps the spawned cargo's output out of the test log.
        Context::new(root.to_path_buf(), OutputMode::Capture)
    }

    /// The rendered invocation a task's work produced, read off the failure
    /// it carries when run in a directory cargo cannot work in.
    fn rendered_command(task: &Task, root: &Path) -> String {
        let error = (task.run)(&context(root)).expect_err("cargo fails in an empty dir");
        match error {
            TaskError::Failed { command, .. } => command,
            other => panic!("expected a failed command, got: {other}"),
        }
    }

    fn empty_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn fmt_renders_the_cargo_invocation_for_each_toolchain() {
        let dir = empty_dir("boatswain-tasks-fmt");

        let stable = rendered_command(&fmt(CargoOptions::default()), &dir);
        assert_eq!(stable, "cargo fmt --all -- --check");

        let beta = rendered_command(&fmt(CargoOptions::new(Toolchain::Beta)), &dir);
        assert_eq!(beta, "cargo +beta fmt --all -- --check");

        let nightly = rendered_command(&fmt(CargoOptions::new(Toolchain::Nightly)), &dir);
        assert_eq!(nightly, "cargo +nightly fmt --all -- --check");

        fs::remove_dir_all(&dir).unwrap();
    }

    /// A factory's expected metadata shape: the subcommand name, plus
    /// whether the task carries an install hint and a success report.
    struct Expected {
        name: &'static str,
        has_install_hint: bool,
        has_success_report: bool,
    }

    #[test]
    fn factories_fill_out_the_full_metadata() {
        let options = CargoOptions::default();

        // Names are pinned exactly: aggregates and the CLI key on them.
        // Cargo itself is never missing, so only the external tools carry
        // a launch hint; and coverage is the one task that brings its
        // report along.
        let expected = [
            Expected {
                name: "fmt",
                has_install_hint: false,
                has_success_report: false,
            },
            Expected {
                name: "machete",
                has_install_hint: true,
                has_success_report: false,
            },
            Expected {
                name: "deny",
                has_install_hint: true,
                has_success_report: false,
            },
            Expected {
                name: "clippy",
                has_install_hint: false,
                has_success_report: false,
            },
            Expected {
                name: "doc",
                has_install_hint: false,
                has_success_report: false,
            },
            Expected {
                name: "check",
                has_install_hint: false,
                has_success_report: false,
            },
            Expected {
                name: "test",
                has_install_hint: false,
                has_success_report: false,
            },
            Expected {
                name: "coverage",
                has_install_hint: true,
                has_success_report: true,
            },
        ];

        let tasks = [
            fmt(options),
            machete(options),
            deny(options),
            clippy(options),
            doc(options),
            check(options),
            test(options),
            coverage(options, CoverageOptions::default()),
        ];
        assert_eq!(tasks.len(), expected.len());

        for (
            task,
            Expected {
                name,
                has_install_hint,
                has_success_report,
            },
        ) in tasks.iter().zip(expected)
        {
            assert_eq!(task.name, name);

            // Presentation renders in --help and the headline. The exact
            // copy is deliberately not pinned — wording can improve without
            // a test edit — but every field must be populated.
            assert!(!task.about.is_empty(), "{name}");
            assert!(!task.status.is_empty(), "{name}");
            assert!(!task.emoji.0.is_empty(), "{name}");

            assert_eq!(task.install_hint.is_some(), has_install_hint, "{name}");
            assert_eq!(task.success_report.is_some(), has_success_report, "{name}");
        }
    }

    #[test]
    fn coverage_renders_an_exclude_flag_per_package() {
        let dir = empty_dir("boatswain-tasks-coverage");
        let options = CargoOptions::default();

        let plain = rendered_command(&coverage(options, CoverageOptions::default()), &dir);
        assert_eq!(plain, "cargo llvm-cov --workspace --locked --html");

        let excluded = rendered_command(
            &coverage(
                options,
                CoverageOptions {
                    exclude: vec!["xtask".to_owned(), "tools".to_owned()],
                },
            ),
            &dir,
        );
        assert_eq!(
            excluded,
            "cargo llvm-cov --workspace --locked --html --exclude xtask --exclude tools"
        );

        fs::remove_dir_all(&dir).unwrap();
    }
}
