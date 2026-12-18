//! CLI generation from the task and aggregate lists, dispatch, and name
//! validation.

use std::process::ExitCode;

use clap::{Arg, ArgAction, Command as ClapCommand};
use thiserror::Error;

use crate::runner;
use crate::task::{Aggregate, Task};

/// Parse command line arguments and run the specified task.
///
/// Task and aggregate names must be unique and disjoint, and every name in
/// every aggregate's task list must match a registered task; violations are
/// startup errors (exit code 2).
///
/// Aggregate subcommands accept `--stream`, which streams each task's
/// output straight to the console instead of capturing it
///
/// # Panics
///
/// Panics if a parsed subcommand matches no registered task or aggregate —
/// unreachable, since the CLI is built from the same lists.
pub fn run(tasks: &[Task], aggregates: &[Aggregate]) -> ExitCode {
    if let Err(error) = validate_names(tasks, aggregates) {
        eprintln!("xtask: {error}");
        return ExitCode::from(2);
    }

    let matches = build_cli(tasks, aggregates).get_matches();
    match matches.subcommand_name() {
        Some(name) => {
            if let Some(aggregate) = aggregates.iter().find(|a| a.name == name) {
                let stream = matches
                    .subcommand_matches(name)
                    .is_some_and(|m| m.get_flag("stream"));
                return runner::run_aggregate(tasks, aggregate, stream);
            }

            let task = tasks
                .iter()
                .find(|task| task.name == name)
                .expect("subcommands are generated from the registered lists");
            runner::run_streaming(task)
        }
        None => unreachable!("a subcommand is required"),
    }
}

/// Build the clap CLI.
///
/// Tasks and aggregates become subcommands.
fn build_cli(tasks: &[Task], aggregates: &[Aggregate]) -> ClapCommand {
    let mut cli = ClapCommand::new("xtask")
        .bin_name("cargo xtask")
        .subcommand_required(true);
    for task in tasks {
        cli = cli.subcommand(ClapCommand::new(task.name).about(task.about));
    }
    for aggregate in aggregates {
        cli = cli.subcommand(
            ClapCommand::new(aggregate.name).about(aggregate.about).arg(
                Arg::new("stream")
                    .long("stream")
                    .action(ArgAction::SetTrue)
                    .help("Stream task output to the console instead of capturing it"),
            ),
        );
    }
    cli
}

/// An error when validating task naming rules.
#[derive(Debug, Error)]
enum NameError<'a> {
    /// A task name is registered more than once.
    #[error("duplicate task name: {0}")]
    DuplicateTask(&'a str),

    /// An aggregate name duplicates a task name or another aggregate's.
    #[error("duplicate aggregate name: {0}")]
    DuplicateAggregate(&'a str),

    /// An aggregate lists a task name that is not registered.
    #[error("aggregate '{aggregate}' lists task '{task}', which is not registered")]
    UnregisteredTask { aggregate: &'a str, task: &'a str },
}

/// Validate if task and aggregate names are valid.
///
/// See [`run`] for validation rules.
///
/// Returns the first violation found.
fn validate_names<'a>(tasks: &'a [Task], aggregates: &'a [Aggregate]) -> Result<(), NameError<'a>> {
    let mut seen: Vec<&str> = Vec::new();

    for task in tasks {
        if seen.contains(&task.name) {
            return Err(NameError::DuplicateTask(task.name));
        }
        seen.push(task.name);
    }

    for aggregate in aggregates {
        if seen.contains(&aggregate.name) {
            return Err(NameError::DuplicateAggregate(aggregate.name));
        }
        seen.push(aggregate.name);
    }

    for aggregate in aggregates {
        for name in &aggregate.tasks {
            if !tasks.iter().any(|task| task.name == name) {
                return Err(NameError::UnregisteredTask {
                    aggregate: aggregate.name,
                    task: name,
                });
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &'static str) -> Task {
        Task {
            name,
            about: "A task",
            status: "Running",
            emoji: console::Emoji("🎬 ", ""),
            install_hint: None,
            success_report: None,
            run: Box::new(|_| Ok(())),
        }
    }

    fn aggregate(name: &'static str, tasks: &[&str]) -> Aggregate {
        Aggregate {
            name,
            about: "An aggregate",
            tasks: tasks.iter().map(|t| (*t).to_owned()).collect(),
        }
    }

    #[test]
    fn cli_lists_every_task_and_aggregate() {
        let tasks = [task("fmt"), task("check")];
        let aggregates = [aggregate("ci", &["fmt", "check"])];

        let mut cli = build_cli(&tasks, &aggregates);
        let help = cli.render_help().to_string();

        for name in ["fmt", "check", "ci"] {
            assert!(help.contains(name), "missing subcommand: {name}");
        }
    }

    #[test]
    fn help_renders_the_about_strings() {
        let mut fmt = task("fmt");
        fmt.about = "Check formatting";
        let tasks = [fmt];
        let aggregates = [aggregate("ci", &["fmt"])];

        let mut cli = build_cli(&tasks, &aggregates);

        let task_help = cli
            .find_subcommand_mut("fmt")
            .expect("fmt subcommand")
            .render_help()
            .to_string();
        assert!(task_help.contains("Check formatting"), "{}", task_help);

        let aggregate_help = cli
            .find_subcommand_mut("ci")
            .expect("ci subcommand")
            .render_help()
            .to_string();
        assert!(
            aggregate_help.contains("An aggregate"),
            "{}",
            aggregate_help
        );
    }

    #[test]
    fn aggregate_subcommands_accept_the_stream_flag() {
        let tasks = [task("fmt")];
        let aggregates = [aggregate("ci", &["fmt"])];

        let mut cli = build_cli(&tasks, &aggregates);
        let aggregate_help = cli
            .find_subcommand_mut("ci")
            .expect("ci subcommand")
            .render_help()
            .to_string();

        assert!(aggregate_help.contains("--stream"), "{}", aggregate_help);
    }

    #[test]
    fn validation_rejects_duplicate_task_names() {
        let tasks = [task("fmt"), task("fmt")];

        let error = validate_names(&tasks, &[]).expect_err("duplicates must be rejected");

        assert!(matches!(error, NameError::DuplicateTask("fmt")));
    }

    #[test]
    fn validation_rejects_duplicate_aggregate_names() {
        let aggregates = [aggregate("ci", &[]), aggregate("ci", &[])];

        let error = validate_names(&[], &aggregates).expect_err("duplicates must be rejected");

        assert!(matches!(error, NameError::DuplicateAggregate("ci")));
    }

    #[test]
    fn validation_rejects_a_task_name_clashing_with_an_aggregate() {
        let tasks = [task("ci")];
        let aggregates = [aggregate("ci", &[])];

        let error = validate_names(&tasks, &aggregates).expect_err("clashes must be rejected");

        assert!(matches!(error, NameError::DuplicateAggregate("ci")));
    }

    #[test]
    fn validation_rejects_unknown_aggregate_task_names() {
        let tasks = [task("fmt")];
        let aggregates = [aggregate("ci", &["fmt", "machete"])];

        // The rejection carries the semantic values: the unregistered task
        // and, usefully, the aggregate that lists it.
        let error =
            validate_names(&tasks, &aggregates).expect_err("unregistered tasks must be rejected");

        assert!(matches!(
            error,
            NameError::UnregisteredTask {
                aggregate: "ci",
                task: "machete",
            }
        ));
    }

    #[test]
    fn validation_accepts_a_well_formed_set() {
        let tasks = [task("fmt"), task("check")];
        let aggregates = [aggregate("ci", &["fmt", "check"])];

        assert!(validate_names(&tasks, &aggregates).is_ok());
    }
}
