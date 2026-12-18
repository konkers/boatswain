# boatswain

A reusable library for building `cargo xtask` runners.

`boatswain` gives a project's automation crate the full `cargo xtask`
experience — CLI, streaming and captured execution, spinner UI, failure
reports, exit codes — from a few lines of `main`. The common checks (fmt,
clippy, doc, test, coverage, …) ship as opt-in standard tasks; projects
compose their own task sets and aggregates on top.

## Status

Design approved; the library is implemented (CLI, streaming and captured
execution, spinner UI, failure reports, exit codes, and the standard
tasks). The repo's own xtask crate is next. The full design lives in
[docs/DESIGN.md](docs/DESIGN.md): the public API, execution semantics,
design decisions, and the implementation plan.

## License

MIT — see [LICENSE](LICENSE).