//! Execution: the streaming and captured runs, the failure blocks, and the
//! closing summary.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use indicatif::{HumanDuration, ProgressBar, ProgressStyle};

use crate::task::{Aggregate, Context, OutputMode, Task, TaskError};
use crate::{env, ui};

/// Run one task with its output streaming straight to the terminal.
pub(crate) fn run_streaming(task: &Task) -> ExitCode {
    let context = Context::new(env::find_workspace_root(), OutputMode::Stream);

    eprintln!(
        "{}",
        ui::format_headline(&task.emoji, task.name, task.status)
    );
    match (task.run)(&context) {
        Ok(()) => {
            if let Some(report) = task.success_report.and_then(|build| build(&context)) {
                eprintln!("{}{report}", ui::REPORT);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", format_failure_block(task, &error));
            ExitCode::FAILURE
        }
    }
}

/// Run an aggregate's task list with a closing summary.
///
/// With `stream`, each task's output streams straight to the console and
/// no spinner is shown — the mode CI systems run with. Otherwise the run
/// happens behind one spinner with each task's output captured.
pub(crate) fn run_aggregate(tasks: &[Task], aggregate: &Aggregate, stream: bool) -> ExitCode {
    if stream {
        run_aggregate_streamed(tasks, aggregate)
    } else {
        run_aggregate_captured(tasks, aggregate)
    }
}

/// Find a registered task by name.
fn find_task<'a>(tasks: &'a [Task], name: &str) -> &'a Task {
    tasks
        .iter()
        .find(|task| task.name == name)
        .expect("aggregate task names are validated at startup")
}

/// Run an aggregate's task list behind one spinner with a closing summary.
fn run_aggregate_captured(tasks: &[Task], aggregate: &Aggregate) -> ExitCode {
    let context = Context::new(env::find_workspace_root(), OutputMode::Capture);
    let started = Instant::now();
    let total = aggregate.tasks.len();
    let spinner_style = ProgressStyle::with_template("{prefix:.bold.dim} {spinner} {wide_msg}")
        .expect("spinner template must parse")
        .tick_chars("⠁⠂⠄⡀⢀⠠⠐⠈ ");
    let mut failures = Vec::new();

    for (index, name) in aggregate.tasks.iter().enumerate() {
        let task = find_task(tasks, name);
        let prefix = format!("[{}/{total}]", index + 1);

        let spinner = ProgressBar::new_spinner()
            .with_style(spinner_style.clone())
            .with_prefix(prefix.clone())
            .with_message(ui::format_headline(&task.emoji, task.name, task.status));
        spinner.enable_steady_tick(Duration::from_millis(100));
        let result = (task.run)(&context);
        spinner.finish_and_clear();

        match result {
            Ok(()) => {
                eprintln!(
                    "{} {}",
                    console::style(&prefix).bold().green(),
                    ui::format_headline(&task.emoji, task.name, task.status)
                );
                if let Some(report) = task.success_report.and_then(|build| build(&context)) {
                    ui::print_inset_text(prefix.len() + 1, &format!("{}{report}", ui::REPORT));
                }
            }
            Err(error) => {
                eprintln!(
                    "{} {}",
                    console::style(&prefix).bold().red(),
                    ui::format_headline(&task.emoji, task.name, task.status)
                );
                ui::print_inset_text(prefix.len() + 1, &format_failure_block(task, &error));
                eprintln!();
                failures.push(task.name);
            }
        }
    }

    print_summary(total, &failures, started.elapsed())
}

/// Run an aggregate's task list with each task's output streaming straight
/// to the console and no spinner.
fn run_aggregate_streamed(tasks: &[Task], aggregate: &Aggregate) -> ExitCode {
    let context = Context::new(env::find_workspace_root(), OutputMode::Stream);
    let started = Instant::now();
    let total = aggregate.tasks.len();
    let mut failures = Vec::new();

    for (index, name) in aggregate.tasks.iter().enumerate() {
        let task = find_task(tasks, name);
        let prefix = format!("[{}/{total}]", index + 1);

        eprintln!(
            "{} {}",
            console::style(&prefix).bold(),
            ui::format_headline(&task.emoji, task.name, task.status)
        );

        match (task.run)(&context) {
            Ok(()) => {
                if let Some(report) = task.success_report.and_then(|build| build(&context)) {
                    ui::print_inset_text(prefix.len() + 1, &format!("{}{report}", ui::REPORT));
                }
            }
            Err(error) => {
                ui::print_inset_text(prefix.len() + 1, &format_failure_block(task, &error));
                eprintln!();
                failures.push(task.name);
            }
        }
    }

    print_summary(total, &failures, started.elapsed())
}

/// The failure block for a task's failed run.
fn format_failure_block(task: &Task, error: &TaskError) -> String {
    match error {
        TaskError::Failed {
            command,
            status,
            stdout,
            stderr,
        } => {
            let mut block = format!(
                "{}{} ({status})\n",
                ui::FAILED,
                console::style("FAILED").bold().red(),
            );
            for chunk in [stdout, stderr] {
                block.push_str(chunk);
                if !chunk.is_empty() && !chunk.ends_with('\n') {
                    block.push('\n');
                }
            }
            block.push_str(&ui::format_rerun_hint(command));
            block
        }
        TaskError::Launch { command, source } => {
            let hint = task.install_hint.map_or_else(String::new, |hint| {
                format!("if the tool is missing, install it with: {hint}\n")
            });
            format!(
                "could not launch `{command}`: {source}\n{hint}{}",
                ui::format_rerun_hint(command)
            )
        }
        TaskError::Other(error) => format!(
            "{}{}: {error}\n",
            ui::FAILED,
            console::style("FAILED").bold().red(),
        ),
    }
}

/// Print the run's closing summary.
///
/// Returns the exit code for the entire run.  
fn print_summary(total: usize, failures: &[&str], elapsed: Duration) -> ExitCode {
    let checks = if total == 1 { "check" } else { "checks" };
    eprintln!();
    if failures.is_empty() {
        eprintln!(
            "{}all {total} {checks} passed in {}",
            ui::SPARKLE,
            HumanDuration(elapsed)
        );
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "{} {}/{total} {checks} failed: {}",
            console::style("✗").red(),
            failures.len(),
            failures.join(", ")
        );
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    use std::process::ExitStatus;

    use super::*;

    fn sample_task() -> Task {
        Task {
            name: "demo",
            about: "A demo task",
            status: "Running the demo",
            emoji: console::Emoji("🎬 ", ""),
            install_hint: Some("cargo install demo-tool --locked"),
            success_report: None,
            run: Box::new(|_| Ok(())),
        }
    }

    /// An `ExitStatus` for a child that exited with code 1, built without
    /// spawning anything.
    fn failed_status() -> ExitStatus {
        #[cfg(unix)]
        let raw = 1 << 8;
        #[cfg(windows)]
        let raw = 1;
        ExitStatus::from_raw(raw)
    }

    #[test]
    fn streamed_aggregate_runs_its_tasks_and_succeeds() {
        let tasks = [sample_task()];
        let aggregate = Aggregate {
            name: "ci",
            about: "A ci aggregate",
            tasks: vec!["demo".to_owned()],
        };

        let code = run_aggregate(&tasks, &aggregate, true);

        assert_eq!(code, ExitCode::SUCCESS);
    }

    #[test]
    fn streamed_aggregate_fails_when_a_task_fails() {
        let mut task = sample_task();
        task.run = Box::new(|_| Err(TaskError::Other("the manifest is malformed".into())));
        let tasks = [task];
        let aggregate = Aggregate {
            name: "ci",
            about: "A ci aggregate",
            tasks: vec!["demo".to_owned()],
        };

        let code = run_aggregate(&tasks, &aggregate, true);

        assert_eq!(code, ExitCode::FAILURE);
    }

    #[test]
    fn failed_block_carries_status_output_and_rerun_hint() {
        let error = TaskError::Failed {
            command: "cargo fmt --all -- --check".to_owned(),
            status: failed_status(),
            stdout: "checked 3 files".to_owned(),
            stderr: "Diff in src/main.rs".to_owned(),
        };

        let block = format_failure_block(&sample_task(), &error);

        assert!(block.contains("FAILED"), "{}", block);
        #[cfg(unix)]
        assert!(block.contains("exit status: 1"), "{}", block);
        #[cfg(windows)]
        assert!(block.contains("exit code: 1"), "{}", block);
        assert!(block.contains("checked 3 files"), "{}", block);
        assert!(block.contains("Diff in src/main.rs"), "{}", block);
        // The command appears in the block only inside the re-run hint,
        // so this also proves the hint is carried.
        assert!(block.contains("cargo fmt --all -- --check"), "{}", block);
    }

    #[test]
    fn launch_block_carries_the_error_hint_and_rerun_hint() {
        // The sample task's tool is the one that fails to launch, so the
        // block's launch line, hint, and re-run hint all name it.
        let error = TaskError::Launch {
            command: "demo-tool".to_owned(),
            source: io::Error::new(io::ErrorKind::NotFound, "program not found"),
        };

        let block = format_failure_block(&sample_task(), &error);

        assert!(block.contains("demo-tool"), "{}", block);
        assert!(block.contains("program not found"), "{}", block);
        assert!(
            block.contains("cargo install demo-tool --locked"),
            "{}",
            block
        );
        // The re-run hint shares the launch line's command, so the marker
        // is the only handle identifying that the hint is carried.
        assert!(block.contains("to re-run:"), "{}", block);
    }

    #[test]
    fn other_block_carries_the_error_message() {
        let error = TaskError::Other("the manifest is malformed".into());

        let block = format_failure_block(&sample_task(), &error);

        assert!(block.contains("FAILED"), "{}", block);
        assert!(block.contains("the manifest is malformed"), "{}", block);
    }
}
