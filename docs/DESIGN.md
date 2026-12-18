# Design: `boatswain`, a reusable library for `cargo xtask` runners

Status: approved

AI Disclosure:  This design was created with the assistance of 
Pi (Qwen4-35B-A3B via Strata).  It has been vetted but no effort has been
made to clean up it's AI slop writing style.  It is kept as an artifact
in the repository primarily so that agents can understand the design.

**Scope.** **`boatswain`** is a library for building `cargo xtask` runners.
A consumer defines its tasks in Rust — the standard checks the library
ships, plus tasks of its own — and the library supplies everything around
them: the CLI, streaming and captured execution, the spinner UI, failure
reports, and exit codes. This repo adopts the library: its root package is
the library itself, and its `xtask/` crate is a consumer that dogfoods the
design and serves as its end-to-end test.

**Background: the xtask pattern.** An *xtask* is a small binary crate that
carries a project's automation: formatting, linting, testing, coverage,
releases — anything that belongs in version control next to the code it
serves. A one-line alias in `.cargo/config.toml` (`xtask = "run -p xtask"`)
exposes the binary as a cargo subcommand, so `cargo xtask <name>` runs its
`<name>` subcommand. The pattern is popular because tasks live in
checked-in, typed, reviewable Rust instead of shell scripts. The catch:
every project that adopts it rewrites the same scaffolding first — CLI
parsing, command execution, spinner and failure output, workspace-root
discovery, environment cleanup — before writing a single task of its own.
This design packages that scaffolding once, into a library.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Motivation: the xtask pattern today](#2-motivation-the-xtask-pattern-today)
3. [Proposed layout](#3-proposed-layout)
4. [Public API](#4-public-api)
5. [Design decisions and alternatives](#5-design-decisions-and-alternatives)
6. [Implementation plan](#6-implementation-plan)
7. [Testing](#7-testing)
8. [Open questions](#8-open-questions)

## 1. Goals and non-goals

### Goals

- **Any project can define its own tasks** — one task type covers external-
  tool checks *and* arbitrary Rust code — and get the full `cargo xtask`
  experience from a few lines of `main`: CLI, streaming and captured
  execution, spinner UI, failure reports, exit codes.
- **The common checks ship with the library** — fmt, clippy, doc, test,
  coverage, and the rest — as opt-in standard tasks. The consumer composes
  the set they want; there is no bundled default.
- **The repo dogfoods the library**: its own xtask crate consumes it,
  proving the API is sufficient and keeping its behavior identical.
- **The generic machinery lives in one place** — environment scrubbing,
  workspace-root discovery, CLI generation, runners, formatting — defined
  once in the library and maintained from there.

### Non-goals (v1)

- Parallel or cached task execution.
- Task configuration files; tasks stay defined in Rust source.
- Passthrough arguments per subcommand (`cargo xtask fmt -- -Zflag`).
- Async tasks.

Each of these is revisited under [Open questions](#8-open-questions) as
possible future work.

## 2. Motivation: the xtask pattern today

The pattern is usually implemented as a single binary file that mixes
three concerns:

| Concern | Typical items |
|---|---|
| **Task definitions** | a const per check (`FMT`, `MACHETE`, `DENY`, `CLIPPY`, `DOC`, `CHECK`, `TEST`, `COVERAGE`), a hardcoded CI step list, coverage-report helpers |
| **Generic execution machinery** | env scrubbing (`clean_cargo_env`), workspace-root discovery (`find_workspace_root`), command building, streaming and captured runners, spinner, closing summary, failure formatting |
| **Generic CLI** | clap CLI construction (`build_cli`), subcommand lookup (`lookup_step`), `main` dispatch |

This document calls that single-binary shape **the common implementation**.
Three concrete problems motivate the library:

1. **Not reusable.** Everything except the task table is hard-wired to the
   one binary; a second project must copy the whole file.
2. **Not extensible.** A "step" can only invoke an external program. There
   is no way to register a task implemented in Rust (code generation,
   release automation, etc.) — which is half of what xtasks are for.
3. **Not shared.** The eight checks listed in the first row are not
   project-specific at all — they are the checks nearly every Rust repo
   runs — yet every project adopting the xtask pattern rewrites them. The
   library ships them as standard tasks (§4).

## 3. Proposed layout

The repo-root package — currently the untouched `cargo new` template —
becomes the **`boatswain`** library crate. The repo gets its own xtask
crate, `xtask/`, as a workspace member: a real CI utility that dogfoods the
library and doubles as the end-to-end test.

```
boatswain/
├── Cargo.toml              # package `boatswain` + [workspace], members = ["xtask"],
│                           # [workspace.lints] (which the xtask crate inherits)
├── src/                    # the library
│   ├── lib.rs              # public API surface + crate docs + "first xtask" example
│   ├── task.rs             # Context, Task, Aggregate, TaskError, Command, CargoOptions
│   ├── tasks.rs            # factories: fmt/clippy/doc/test/…
│   ├── cli.rs              # clap generation, dispatch, name validation
│   ├── runner.rs           # streaming run, captured run, summary, failure blocks
│   ├── env.rs              # clean_cargo_env, injected-env list, root discovery
│   └── ui.rs               # headlines, shell-command rendering, inset text, emojis
├── xtask/                  # the repo's own xtask: CI utility + dogfood + e2e test
│   ├── Cargo.toml          # depends on the library only — no clap/console/indicatif
│   └── src/main.rs         # standard tasks + a custom task + aggregates + run()
├── docs/DESIGN.md
└── STYLE.md                # library code follows it (see §7)
```

Library internals are private; only `lib.rs` re-exports. Dependencies stay
`clap 4`, `console 0.16`, `indicatif 0.18`, and `thiserror 2` — the same
three the machinery already uses, plus thiserror. Startup-validation
failures are a closed set, so they are a typed enum (`NameError`, in
`cli.rs`) with `Display`/`Error` derived via thiserror rather than string
errors: tests match the semantic variant (`DuplicateTask("fmt")`) instead
of message strings, and the copy can improve without a test edit.

### Naming

Chosen: **`boatswain`** — the ship's officer who assigns the crew's tasks
and keeps the vessel running, which is exactly what an xtask library does
for a project. The name is free on crates.io (checked, HTTP 404), while
`xtask` and `xtask-kit` are taken. Package and crate are both `boatswain`,
and consumer code refers to the crate by its real name —
`use boatswain::…`, `boatswain::run(…)` — with no import alias.

The repo's own xtask crate lives in `xtask/` and its package keeps the
conventional name `xtask`, which is what the `cargo xtask` alias points at.
It is written from scratch against the library (phase 3, §6).

## 4. Public API

The API is one type per concept: a **task** is a single unit of work, an
**aggregate** is a named list of tasks, and `run` is the entry point that
turns both into subcommands.

### Task model

One type for every task, standard or custom. Every task carries the full
presentation metadata — the `--help` line, the status headline, the emoji,
the failure hints, the success report — and its work is a closure. There is
no separate "custom task" type: a standard check is just a task whose
closure happens to launch a cargo command, and a consumer's release
automation is just a task whose closure happens to do something else.

```rust
/// Everything a task needs to know about where it runs, plus how its
/// commands should execute.
pub struct Context {
    /// The workspace root directory.
    pub root: PathBuf,
    // private: output mode, the commands this task has run
}

/// Why a task failed. Carries what the runner needs for failure
/// formatting: the rendered command (re-run hint), the exit status, and
/// captured output (aggregate mode).
pub enum TaskError {
    /// The task's command exited non-zero.
    Failed { command: String, status: ExitStatus, stdout: String, stderr: String },
    /// The command could not be launched at all.
    Launch { command: String, source: io::Error },
    /// Anything else the task's code produced.
    Other(Box<dyn Error>),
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
```

Closures run their commands through the context, so they inherit workspace
rooting, env scrubbing, and the output mode without repeating any of it —
and the command builder tracks the invocation for re-run hints:

```rust
impl Context {
    /// A command rooted at the workspace with cargo-injected env removed.
    pub fn command(&self, program: &str) -> Command;

    /// A `cargo` command with `options` applied — the toolchain word
    /// today, future cargo-wide options as they join the struct.
    pub fn cargo(&self, options: CargoOptions) -> Command;
}

impl Command {
    /// Append an argument.
    pub fn arg(self, arg: &str) -> Self;
    /// Append several arguments.
    pub fn args<I, S>(self, args: I) -> Self;
    /// Set an environment variable for the command.
    pub fn env(self, key: &str, value: &str) -> Self;
    /// Execute per the context's output mode: stream to the terminal for
    /// a single task, capture for an aggregate. Errors carry the rendered
    /// command.
    pub fn run(self) -> Result<(), TaskError>;
}
```

Notes on the shape:

- **Closures, not declarative `program`/`args`/`envs`.** What a task does
  is code. The same slot serves standard checks (whose closures build cargo
  commands) and arbitrary custom logic. Closures may capture: that is what
  lets `fmt(options)` bake the toolchain in, and what lets a consumer's
  custom task capture its own configuration.
- **`ctx.cargo` applies `CargoOptions` in one place.** Every cargo-based
  task — standard or custom — builds its command through `ctx.cargo`, so
  toolchain handling (and future cargo-wide options) is applied uniformly
  instead of hand-rolled per task. `ctx.command` remains for arbitrary
  programs.
- **Struct literals, not a builder.** Every field is public, so a task is
  filled out inline with all its metadata visible at once. Each run body
  lives in a named function, which keeps the closure a thin, directly
  testable forwarder.
- **Cost: `Task` is no longer `Copy` or const-constructible.** A boxed
  closure rules both out, so task lists are built at runtime — a handful of
  allocations once per CLI invocation, which is nothing for a program that
  runs from a terminal. The const-factory story that preceded this design
  is superseded (§5.6).
- **Metadata stays `'static`.** `name`/`about`/`status`/`emoji`/
  `install_hint` are still compile-time facts about a repository; only the
  work is runtime (§5.1).
- **`SuccessReportFn` stays a function pointer** — reports receive the
  context and need no captures, so one boxed field is avoided.
- **One error type, `TaskError`.** Closures do the running now, so the
  runner needs structure back: `TaskError` carries the rendered command,
  exit status, and captured output that the FAILED blocks and re-run
  hints are built from. Pure-Rust failures use `TaskError::Other`.
- **`console::Emoji` is re-exported** (`pub use console::Emoji;`) since it
  appears in `Task`. This leaks one `console` type into the public API;
  acceptable for v1, a newtype wrapper is future cleanup.

### Standard tasks

The eight checks the common implementation runs are not project-specific —
they are the checks nearly every Rust repo runs — so the library provides
them as a `tasks` module of factories. Consumers opt in by listing the tasks
they want. Every standard task bottoms out in a `cargo` invocation, so
every factory takes a `CargoOptions` and builds its command through
`ctx.cargo`, which applies the options in one place. Coverage adds a second
options struct — `CoverageOptions` — for the one part of its invocation only
the consumer knows:

```rust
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
    pub const fn new(toolchain: Toolchain) -> Self;
}

/// Options for the coverage task: the packages to leave out of the report.
/// The library cannot know a consumer's package names, so the exclusions
/// ride in on this struct — the `llvm-cov` invocation itself stays in the
/// library, and a consumer never hand-writes it.
#[derive(Clone, Default)]
pub struct CoverageOptions {
    /// Packages to exclude, each passed to `llvm-cov` as `--exclude`.
    pub exclude: Vec<String>,
}
```

```rust
pub mod tasks {
    pub fn fmt(options: CargoOptions) -> Task;
    pub fn machete(options: CargoOptions) -> Task;
    pub fn deny(options: CargoOptions) -> Task;
    pub fn clippy(options: CargoOptions) -> Task;
    pub fn doc(options: CargoOptions) -> Task;
    pub fn check(options: CargoOptions) -> Task;
    pub fn test(options: CargoOptions) -> Task;
    pub fn coverage(cargo: CargoOptions, coverage: CoverageOptions) -> Task;
}
```

There is no bundled default set: the consumer composes the tasks they want
and references them in their aggregates in the order they should run
(cheapest-first).

Cargo's built-in unused-dependency lint overlaps `machete` — §5.8 records
why the factory stays.

A factory looks like:

```rust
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
```

- **A toolchain per cargo task.** `Beta` and `Nightly` prepend a
  `+beta`/`+nightly` word to the cargo invocation; `Stable` prepends
  nothing, so the toolchain `rust-toolchain.toml` pins — or the installed
  default — applies, the right default for repos that pin nightly.
  `ctx.cargo` adds the word through the command builder, so the choice
  stays visible in the re-run hint and immune to the env scrubbing that
  removes `RUSTUP_TOOLCHAIN`. A toolchain that is not
  installed makes cargo exit with its own error, so these steps get no
  `install_hint` (hints fire only when the process fails to launch at all).
- **Why the override exists.** Some `rustfmt.toml` options —
  `imports_granularity` and `group_imports`, both used by this repo's own
  `rustfmt.toml` — are nightly-only, and stable rustfmt warns and ignores
  them. A repo in that situation composes
  `fmt(CargoOptions::new(Toolchain::Nightly))` to run
  `cargo +nightly fmt`. The subcommand name stays `"fmt"` under any
  toolchain, so an aggregate's task list never depends on the choice.
- **`coverage()` brings its report along — and its excludes.** The llvm-cov
  JSON parsing behind the common implementation's `report_coverage` helper
  is tool-standardized, not project-specific, so it lives in the library
  with the task: a private function wired in as the task's `success_report`
  (§5.9), which consumers never name. The `llvm-cov` invocation stays in the
  library too: the common implementation
  hardcodes `--exclude xtask`, but the library cannot know a consumer's
  package names, so the excluded packages ride in on a `CoverageOptions` —
  the one part of the invocation a consumer supplies. The repo's own xtask
  excludes its `xtask` crate that way; no consumer hand-writes the command.
- **Composition is just an array.** The set is a plain array mixing
  standard tasks with the consumer's own, built at runtime (§4 "Entry
  point"). There are no feature flags and no bundled default set: a
  consumer who does not want `machete` simply does not call it.

### Entry point

An **aggregate** is a named command that runs an ordered list of other
tasks — the common implementation's hardcoded `ci`, but defined by the
consumer and not limited to one.
It is a small struct, not a `Task`: a task is a single unit of work run in
streaming mode, while an aggregate composes tasks and runs them in the
capturing, summarizing mode (§4 "Execution semantics").

```rust
/// A named aggregate command: runs its task list behind one spinner with a
/// closing summary.
pub struct Aggregate {
    /// The subcommand name.
    pub name: &'static str,
    /// The one-line description shown by `--help`.
    pub about: &'static str,
    /// The tasks to run, in order (cheapest-first), by name. Every name must
    /// match a registered task; a mismatch is a startup error (exit code 2).
    pub tasks: Vec<String>,
}

/// Build the CLI from `tasks` and `aggregates`, parse argv, and run the
/// selected command. A single task runs in streaming mode; an aggregate runs
/// its task list in capturing mode behind a spinner with a closing summary.
///
/// Task and aggregate names must be unique and disjoint, and every name in
/// every aggregate's task list must match a registered task; violations are
/// startup errors (exit code 2).
pub fn run(tasks: &[Task], aggregates: &[Aggregate]) -> ExitCode;
```

The library ships no opinionated default set — no bundled `ci`, no bundled
tasks — so the consumer composes the tasks they want and defines the
aggregates that run them. The repo's own xtask crate's `main` — eight
standard tasks, one custom task, two aggregates:

```rust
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
```

What disappears from the consumer versus the common implementation:
`build_cli`, `main`
dispatch, `lookup_step`, `find_workspace_root`, `clean_cargo_env`,
`build_command`, both runners, all formatting, the spinner/summary code,
the eight step definitions (`tasks` provides them), the hardcoded
`CI_STEPS` list (replaced by the aggregate mechanism), the coverage-report
helpers (the library owns them with `coverage()`), and the `Step` type —
one `Task` covers everything. What stays project-specific: the composition
choice (which standard tasks, which toolchains, which aggregates), and
tasks only that repo defines — its `example` task and its `lint` aggregate.

Consumers wire up the alias themselves (`[alias] xtask = "run -p xtask"` in
`.cargo/config.toml`); the library only needs `CARGO_MANIFEST_DIR`, which
cargo provides.

### Execution semantics

The runner's behavior is unchanged; what changes is where command
execution lives. The runner prints the headline from the task's metadata,
calls `task.run(&ctx)`, and formats the outcome from the result:

- **Single subcommand** (`cargo xtask clippy`): the context's output mode
  is streaming, so commands run through `ctx.command` print straight to the
  terminal; on success an optional report prints; on failure a
  copy-pasteable re-run hint prints.
- **An aggregate** (`cargo xtask ci`, or any aggregate the consumer
  defines): the spinner wraps the whole run and the output mode is
  capturing, so commands run behind the spinner and their output is held
  for the `[i/n]` result lines; failures print the inset block, and a
  closing summary yields the exit code. This is the behavior the common
  implementation's `ci` provides, now available to every aggregate.
- **Tasks that print directly** (instead of using `ctx.command`) — most
  custom tasks — simply print in either mode; inside an aggregate their
  output appears inline within the loop rather than being captured. Teeing
  arbitrary Rust output is not worth it for v1.
- **Exit codes**: success 0; task failure 1; "not launched via cargo" and
  startup validation failures (a duplicate name, or an aggregate task name
  with no match) 2.

### Environment and root discovery

`env.rs` owns both, following the common implementation's lead with one
generalization:

- **Env scrubbing.** cargo-injected variables — `CARGO`,
  `CARGO_MANIFEST_DIR`, `RUSTUP_TOOLCHAIN`, the `CARGO_PKG_*` family —
  must not leak into spawned tools: tools runnable as cargo subcommands
  sniff the environment to decide how to parse their arguments (the
  cargo-machete case is the canonical example, and its rationale belongs
  documented next to the list). User-level settings such as `CARGO_HOME`
  and `CARGO_TARGET_DIR` are deliberately preserved.
- **Root discovery.** The common implementation's `parent(CARGO_MANIFEST_DIR)`
  is only right when the xtask crate sits one level under the workspace
  root. The library instead walks up from `CARGO_MANIFEST_DIR` to the
  first `Cargo.toml` containing a `[workspace]` table, falling back to the
  parent directory when none is found — the single-crate-repo case, where
  the one-level-up convention holds. No `cargo metadata` invocation — a
  plain manifest scan keeps it cheap and dependency-free.

## 5. Design decisions and alternatives

### 5.1 Static vs. owned task data

Task metadata (`name`/`about`/`status`/`emoji`/`install_hint`) is
**`'static`**: it is a compile-time fact about a repository, and `'static`
keeps construction cheap and the API simple. The work is a closure (§5.6),
so the task as a whole is built at runtime; owned data was never a concern
for the metadata half. The earlier const-table design (const `Step` values
assembled in `main.rs`) is superseded — it could not express custom logic
without a second task type.

### 5.2 One struct, not an enum or a trait

Chosen: **a single `Task` struct** whose work slot is a closure. The
earlier `enum Task { Command, Custom }` split existed because the work was
declarative data for command tasks and a function pointer for custom ones;
with closures doing the work, there is nothing left to distinguish —
presentation, dispatch, and failure handling are uniform. A trait-object
alternative (`&[&dyn Task]`) is likewise moot: the closure slot *is* the
dynamic dispatch, and a struct keeps the metadata fields inspectable
without a trait.

### 5.3 Aggregates as named task lists

Chosen: the consumer defines **aggregates** — an `Aggregate` is a name, an
about, and an ordered list of task names, validated against the registered
tasks at startup — and `run(tasks, aggregates)` exposes each as a
subcommand. This generalizes the common implementation's single hardcoded
`ci`: the library no
longer owns any aggregate, so a consumer can have several (`ci`, `lint`,
`quick`, …) and name them as they like. Alternatives: keep `ci` hardcoded
(rejected — it is just one aggregate among many, and hardcoding it blocks
`lint`/`quick`); model an aggregate as a `Task` (rejected — a task is one
unit of work run in streaming mode, while an aggregate composes tasks and
runs in the capturing, summarizing mode, so the two need different
execution paths); or `ci` implicitly running *all* tasks (wrong as soon as
a consumer registers a non-ci task like `release`). Name references are
checked eagerly, so the only failure mode is a startup error with a clear
message.

### 5.4 Task errors

Chosen: a small library enum, **`TaskError`** (`Failed`/`Launch`/`Other`),
because the runner needs structure back from the closure: rendered command
for the re-run hint, exit status, and captured output for the aggregate
failure block — all of which `Box<dyn Error>` would flatten into a string
and lose. `Other(Box<dyn Error>)` stays type-erased: consumer task code
can fail in ways no closed enum anticipates, so its errors pass through
untouched.

### 5.5 Where the library lives

Chosen: the **existing repo-root package**, renamed to `boatswain` (§3),
replacing its template `src/lib.rs`, with the repo's own xtask crate as a
member. Alternative: a virtual workspace plus a new `xtask-lib/` directory
— rejected as an extra directory for no benefit; the root package already
exists, so only its name changes.

### 5.6 Closures, not function pointers or declarative data

Chosen: the task's work is a **boxed closure**. Alternatives considered:

- **Declarative `program`/`args`/`envs` fields** (the common
  implementation's `Step`): the
  re-run hint and env handling come for free, but a task can only launch
  one program, custom logic needs a second task type, and every new
  "flavor" of a task (toolchain, extra flags) grows the struct or the
  enum.
- **Function pointers**: keep `Task` `Copy` and const-constructible, but
  cannot capture — `fmt(options)` would need one pre-made function per
  toolchain per task, and custom tasks could not capture configuration at
  all.

Closures give one task type for everything, let factories bake their
options in (`move |ctx| …`), and let custom tasks capture freely. The cost
is that `Task` loses `Copy` and const construction: task lists are built at
runtime, once per invocation — a handful of allocations for a program that
runs from a terminal. (The const-factory shape was compiled and verified
before this decision; it is superseded, not lost — the metadata half of
the API is unchanged.)

### 5.7 CargoOptions for every cargo task

Chosen: every standard factory takes a `CargoOptions` struct — today one
member, a `Toolchain` enum (`Stable`/`Beta`/`Nightly`, default `Stable`) —
rather than a per-task boolean (`fmt(nightly: bool)`). All eight tasks
bottom out in `cargo`, so the shape is uniform, and a struct is where
future cargo-wide options land (a `--locked` toggle, extra rustflags)
without changing factory signatures — `Context::cargo` applies whatever
the struct carries, so a new option reaches every cargo-based task at
once. A boolean generalized poorly: the first task that wanted beta would
have needed a new parameter. `Stable`
deliberately means "no override": `rust-toolchain.toml` picks the
toolchain. A bare `bool` was also rejected
as uninformative at the call site (`fmt(true)` — true means what?). Cost:
every call site carries an options argument; `CargoOptions::default()`
(runtime) and `CargoOptions::new` (const) keep it to one short expression.

`CargoOptions` carries cargo-wide options only. A single tool's own knob
lives in that tool's struct: coverage's excluded packages ride in on a
dedicated `CoverageOptions`, which `coverage` takes as a second argument.
That keeps `CargoOptions` genuinely cargo-wide and the tool-specific policy
visible where the task is composed.

### 5.8 Machete, despite the built-in lint

Recent cargo flags unused dependencies itself: the
`cargo::unused_dependencies` lint fires during any build (warn by default)
and can be raised to `deny` through `[lints.cargo]`, gating CI with no
extra tool. For the common case the tools agree — a genuinely unused
dependency is caught by either, and neither falsely flags dev-, build-,
target-, or feature-scoped dependencies.

Chosen: **keep the `machete` standard task** (§4). The built-in lint's
verdict depends on what the current invocation compiled; machete's is a
static scan of the sources, and the difference shows:

- A dependency used only in `#[cfg(test)]` code reads as unused under
  `cargo build` and as used under `cargo test` — the lint's answer changes
  with the command; machete's does not.
- A regular dependency used only under another platform's `cfg` block is
  flagged by the lint on the current platform; machete stays quiet. The
  lint is arguably enforcing better hygiene there — proper
  `[target.'cfg(...)'.dependencies]` scoping — but machete is the smoother
  fit for manifests written before the habit.
- Machete carries a per-dependency escape hatch
  (`[package.metadata.cargo-machete] ignored`); `[lints.cargo]` offers
  package-wide levels only.
- The lint is new: on a toolchain that predates it, machete is the only
  option.

Alternatives: drop the factory and point consumers at
`[lints.cargo] unused_dependencies = "deny"` instead — rejected: the
factory is one opt-in function, and the differences above decide it for
projects with test-only, cross-platform, or pre-lint-toolchain concerns.
Both tools share one blind spot — a dependency used only in doctests is
flagged by either — so it favors neither.

### 5.9 The coverage report stays private

The common implementation exposed `report_coverage` as a named helper the
runner called after the coverage step, and the library's first design
re-exported it (`boatswain::report_coverage`) for consumers composing
coverage themselves. Chosen: **a private function in `tasks.rs`**, wired in
as the `coverage()` task's `success_report` — the task metadata carries the
report, the runner prints it, and consumers never name it. The re-export
lost its last scenario along the way: the run-swap override idiom that
composed coverage in the first design kept the report by keeping the task's
`success_report` field whole — it never named the function — and once
`CoverageOptions` (§4) absorbed the exclusion case, the factory was the
only way in. Alternative: keep the export so a consumer could attach the
standard report to a task of their own — rejected: no consumer scenario
names it today, and a custom task that measures coverage its own way can
supply its own report. The JSON-reading and percent-formatting helpers stay
private beside it.

## 6. Implementation plan

The repo starts from the `cargo new` template: a root package with a
placeholder `src/lib.rs`, no workspace, and no xtask crate. Two files
already sit alongside the template and constrain everything built here:
`STYLE.md`, the code conventions the library code follows (§7), and
`rustfmt.toml`, the formatting configuration `cargo fmt` enforces. The
plan builds the library and the repo's own xtask crate from scratch on top
of it. Each phase ends in a verifiable state.

### Phase 0 — Decisions (this document)

- Review and settle: crate name (§3), error type (§5.4), aggregate shape
  (§5.3), and the `[workspace.lints]` contents — settled: the `clippy::pedantic`
  group at warn, in the root `Cargo.toml`; the xtask crate inherits them
  via `[lints] workspace = true`.
- Add the repo scaffolding: a simple `README.md` (what the crate is, a
  pointer to this document) and the MIT license (`LICENSE`, with
  `license = "MIT"` in the root manifest).
- Exit: DESIGN.md approved; naming chosen; README and LICENSE in place.

### Phase 1 — Workspace skeleton

- Root `Cargo.toml`: the package is `boatswain`; add `[workspace]` with
  `members = ["xtask"]` and the `[workspace.lints]` table; the template
  `src/lib.rs` is replaced by the library's re-export surface in phase 2.
- `xtask/Cargo.toml`: package `xtask` — `[lints] workspace = true`, a
  path dependency on the library, and no other dependencies.
- Placeholder code for both crates: the library's `lib.rs` re-exports
  nothing yet; the xtask's `main.rs` is a stub.
- Exit: `cargo metadata` succeeds for the workspace; both crates build.

### Phase 2 — The library

Build module by module (§3), from the bottom up, with unit tests landing
alongside each module (§7):

- `env.rs` — env scrubbing and root discovery per §4 "Environment and
  root discovery."
- `ui.rs` — headlines, shell-command rendering, inset text, emojis.
- `task.rs` — `Context`, `Task`, `TaskError`, `Command`, `Aggregate`,
  `CargoOptions`, with the `'static` metadata and boxed-closure work per
  §4.
- `runner.rs` — streaming run, captured run, closing summary, and the
  failure blocks, per §4 "Execution semantics."
- `cli.rs` — clap generation from the task and aggregate lists, dispatch,
  and name validation (violations are exit code 2).
- `tasks.rs` — the eight standard factories taking `CargoOptions`, and
  the coverage report: `report_coverage` and the JSON-reading and
  percent-formatting helpers private — the report rides in on the task's
  `success_report` (§5.9).
- `lib.rs` — the public surface: re-exports only (§3).
- Exit: the library compiles with `cargo clippy`/`fmt` clean; unit tests
  pass.

### Phase 3 — The repo's own xtask

- `xtask/src/main.rs` becomes the §4 listing: `tasks::*` factories
  (coverage supplied with its `CoverageOptions`), one custom task, and the
  `ci`/`lint` aggregates; everything else is `run(...)`.
- The xtask depends on the library alone — no `clap`/`console`/`indicatif`
  of its own; its tasks are closures and need none of them directly.
- Wire the alias (`.cargo/config.toml`: `[alias] xtask = "run -p xtask"`)
  and exercise every command end to end: each standard task, the custom
  task, both aggregates, a deliberate launch failure (a step whose tool is
  missing), and the startup validation errors (a duplicate name; an
  aggregate task with no registered match).
- Exit: `cargo xtask ci` passes; every path above behaves per §4.

### Phase 4 — Docs

- The xtask's `example` task (phase 3) exercises the custom path: a task
  built as a struct literal rather than from a factory, and whose output
  rides in on a `success_report` rather than direct printing.
- Crate-level docs in `lib.rs`: what the crate is, the `cargo xtask`
  alias setup, a minimal first-task example, and the execution-semantics
  notes from §4. README pointing at `docs/DESIGN.md`.
- Exit: docs build (`cargo doc`); `cargo xtask ci` still green.

### Phase 5 (optional) — Publish readiness

- Decide `publish = true` vs. staying internal; if publishing: reserve the
  `boatswain` name on crates.io (checked available), write a README with
  the consumer example, add a CI job running the library's checks through
  the xtask.

## 7. Testing

- **Library unit tests** (in-crate, no network):
  - `clean_cargo_env`: injected variables (`CARGO`, `CARGO_MANIFEST_DIR`,
    `RUSTUP_TOOLCHAIN`, `CARGO_PKG_*`) removed; unrelated vars kept.
  - Command builder: the rendered invocation — env prefixes, then
    program, then arguments — matches the shape the re-run hints show.
  - `TaskError` rendering: the FAILED block carries the exit status and
    captured output; the launch message carries the install hint; both
    carry the re-run hint.
  - CLI generation: every task and aggregate name appears as a subcommand;
    `--help` renders `about` strings for both.
  - Name validation: a duplicate task/aggregate name, or an aggregate task
    name with no registered match → exit code 2 with a clear message.
  - Root discovery: temp-dir fixtures for "workspace above", "no workspace
    (fallback to parent)".
  - `Context::cargo`: the rendered invocation carries the `+beta`/
    `+nightly` word — placed before the subcommand arguments — for those
    toolchains, and no toolchain word for `Stable`.
  - Standard tasks: `fmt` renders `cargo fmt …`, `cargo +beta fmt …`, and
    `cargo +nightly fmt …` for the three toolchains; `coverage` renders one
    `--exclude` per package; every factory sets the full metadata.
- **The repo's own xtask as end-to-end test**: the phase-3 walkthrough is
  the acceptance test for the implementation; it covers the standard
  tasks, the custom task, the aggregates, and the failure and validation
  paths.
- Library code follows `STYLE.md` (verb-phrase work functions, `is_`/`has_`
  predicates, instruction-style doc summaries, narrowest visibility).

## 8. Open questions

1. **Custom tasks in an aggregate** — v1 allows them, printing inline
   within the aggregate loop (§4); the alternative is rejecting them at
   registration. Confirm the choice.
2. **Passthrough args** — `cargo xtask <task> -- <args>` for command tasks
   (e.g. appending extra clippy flags). Deliberately out of v1; revisit if
   a consumer needs it.
3. **Parallel aggregates** — running independent steps concurrently. Out
   of v1; the ordered, cheapest-first execution is a feature, so this
   needs care.
4. **Emoji as a plain type** — replacing the re-exported `console::Emoji`
   with a library newtype would free the public API from `console`, at the
   cost of one conversion. Deferred.
5. **Standard set contents** — v1 ships the eight checks the common
   implementation runs, each exposed as a factory taking `CargoOptions`.
   Adding more tasks later (`nextest`, `msrv`, `hack`-style checks) is
   best driven by a consumer that wants them.
6. **Send-ness of closures** — `run` is `Box<dyn Fn>`, not `Send`, for v1;
   parallel aggregates (item 3) would need a `Send` bound — an additive
   change.