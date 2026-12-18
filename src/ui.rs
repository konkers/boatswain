//! Output formatting: headlines, shell-command rendering, inset text, and
//! the shared emoji.

use console::{self, Emoji};

/// Prefixes the closing line of an all-passing aggregate run.
pub(crate) const SPARKLE: Emoji<'_, '_> = Emoji("✨ ", "");

/// Prefixes the re-run hint printed with a failed task's output.
pub(crate) const RERUN: Emoji<'_, '_> = Emoji("📣 ", "");

/// Prefixes the FAILED block of a failed task's output.
pub(crate) const FAILED: Emoji<'_, '_> = Emoji("❌ ", "");

/// Prefixes a task's success report.
pub(crate) const REPORT: Emoji<'_, '_> = Emoji("📄 ", "");

/// The task's headline: emoji, bold `[name]` label, and description.
pub(crate) fn format_headline(emoji: &Emoji<'_, '_>, name: &str, status: &str) -> String {
    format!(
        "{}{} {}",
        emoji,
        console::style(format!("[{name}]")).bold().magenta(),
        status
    )
}

/// The line printed before a command runs in streaming mode.
pub(crate) fn format_running_line(command: &str) -> String {
    format!("Running `{}`", console::style(command).bold())
}

/// The invocation as a copy-pasteable shell command: environment prefixes,
/// then program, then arguments.
pub(crate) fn format_shell_command(
    program: &str,
    args: &[String],
    envs: &[(String, String)],
) -> String {
    let mut parts: Vec<String> = envs
        .iter()
        .map(|(key, value)| format!("{key}=\"{value}\""))
        .collect();
    parts.push(program.to_owned());
    parts.extend(args.iter().cloned());
    parts.join(" ")
}

/// The re-run hint shown with a failed task's output.
pub(crate) fn format_rerun_hint(command: &str) -> String {
    format!(
        "{RERUN}{} {}",
        console::style("to re-run:").bold().cyan(),
        console::style(command).bold()
    )
}

/// Print text attached to a task line: indented to the task's emoji column
/// behind a bar gutter, closed with an L-shaped corner on the last line.
pub(crate) fn print_inset_text(gutter: usize, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let bar = if index + 1 == lines.len() {
            "╰"
        } else {
            "│"
        };
        eprintln!("{:gutter$}{} {line}", "", console::style(bar).dim());
    }
}
