# boatswain

A reusable library for building `cargo xtask` runners.

`boatswain` provides a structure and pre-baked common tasks for a project's
xtask automation crate. Features include:

* CLI and argument parsing
* Multi-step aggregate tasks with nice UI and input capture
* Bundled set of common tasks
* Extensible with repo specific tasks and flows

An example can be found in this crate's own [`xtask/`](xtask/) implementation.
Setup is covered by the crate-level docs in [`src/lib.rs`](src/lib.rs).

![boatswain CI demo](docs/ci.png)

## Bundled tasks

The `tasks` module contains a set of commonly used tasks:

* `fmt` — Check formatting
* `machete` — Check for unused dependencies
* `deny` — Check dependency licenses and security advisories
* `clippy` — Run lints, denying warnings
* `doc` — Build documentation, denying warnings
* `check` — Type-check all targets
* `test` — Run the test suite
* `coverage` — Report test coverage

## License

MIT — see [LICENSE](LICENSE).

## AI Disclosure

This crate was created with the assistance of Pi (Qwen4-35B-A3B via Strata).
Its development has been led and reviewed by humans.