//! Workspace automation tasks. Run via the `cargo xtask` alias.

use std::process::ExitCode;

use boatswain::{Aggregate, CargoOptions, Context, CoverageOptions, Emoji, Task, Toolchain, tasks};

fn main() -> ExitCode {
    let stable = CargoOptions::default();

    // rustfmt.toml sets nightly-only options (imports_granularity,
    // group_imports); stable rustfmt warns and ignores them, so fmt runs
    // under nightly to check against the options actually in force.
    let nightly = CargoOptions::new(Toolchain::Nightly);

    // The xtask crate is the runner, not what coverage measures.
    let coverage = CoverageOptions {
        exclude: ["xtask"].map(String::from).to_vec(),
    };

    let tasks = [
        tasks::fmt(nightly),
        tasks::machete(stable),
        tasks::deny(stable),
        tasks::check(stable),
        tasks::clippy(stable),
        tasks::doc(stable),
        tasks::test(stable),
        tasks::coverage(stable, coverage),
        example(),
    ];

    // Aggregates this repo defines: `ci` mirrors the common
    // implementation's check set; `lint` is this repo's own.
    let aggregates = [
        Aggregate {
            name: "ci",
            about: "Run every check, cheapest first",
            tasks: [
                "fmt", "machete", "deny", "check", "clippy", "doc", "test", "coverage",
            ]
            .map(String::from)
            .to_vec(),
        },
        Aggregate {
            name: "lint",
            about: "Run just the linters",
            tasks: ["fmt", "machete", "deny", "clippy"]
                .map(String::from)
                .to_vec(),
        },
    ];

    boatswain::run(&tasks, &aggregates)
}

/// An example of a repo-specific command.
fn example() -> Task {
    Task {
        name: "example",
        about: "An example repo-specific command",
        status: "Running the example command",
        emoji: Emoji("📦 ", ""),
        install_hint: None,
        success_report: Some(example_report),
        run: Box::new(|_| Ok(())),
    }
}

/// Report the workspace root, read off the context — the same
/// context-as-input approach the coverage report takes.
#[allow(
    clippy::unnecessary_wraps,
    reason = "signature required by SuccessReportFn"
)]
fn example_report(ctx: &Context) -> Option<String> {
    Some(format!("workspace root: {}", ctx.root.display()))
}
