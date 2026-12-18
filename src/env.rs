//! Environment scrubbing and workspace-root discovery.

use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::{env, fs};

/// Environment variables injected by `cargo run`/rustup that must not leak
/// into spawned tools.
///
/// Tools runnable as cargo subcommands sniff the environment to decide how
/// to parse their arguments. For example, cargo-machete treats "`CARGO` set
/// but `CARGO_PKG_NAME` unset" as "invoked as `cargo machete`" and otherwise
/// parses the literal `machete` argv word as a directory to scan. Removing
/// `RUSTUP_TOOLCHAIN` additionally lets rust-toolchain.toml select the
/// toolchain for every child. User-level settings such as `CARGO_HOME` and
/// `CARGO_TARGET_DIR` are deliberately preserved.
const INJECTED_CARGO_ENV: &[&str] = &[
    "CARGO",
    "CARGO_MANIFEST_DIR",
    "CARGO_MANIFEST_PATH",
    "CARGO_PRIMARY_PACKAGE",
    "RUST_RECURSION_COUNT",
    "RUSTUP_TOOLCHAIN",
    "RUSTUP_TOOLCHAIN_SOURCE",
];

/// Remove cargo-injected variables from a child command's environment.
pub(crate) fn clean_cargo_env(command: &mut Command) {
    for key in INJECTED_CARGO_ENV {
        command.env_remove(key);
    }
    for (key, _) in env::vars_os() {
        if key.to_str().is_some_and(|k| k.starts_with("CARGO_PKG_")) {
            command.env_remove(key);
        }
    }
}

/// Discover the workspace root directory from `CARGO_MANIFEST_DIR`.
///
/// Exits with code 2 when the environment does not carry the variable — the
/// binary was run directly instead of via `cargo xtask`.
pub(crate) fn find_workspace_root() -> PathBuf {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| {
        eprintln!("xtask must be launched via cargo (`cargo xtask <task>`)");
        process::exit(2);
    });
    workspace_root(Path::new(&manifest_dir))
}

/// Discover the workspace root directory from the specified `manifest_dir`.
///
/// Searches for an ancestor directory that contains a `[workspace]`
/// definition (the common xtask case).  Otherwise defaults to the parent
/// directory (the standalone xtask crate case).
fn workspace_root(manifest_dir: &Path) -> PathBuf {
    for dir in manifest_dir.ancestors() {
        if is_workspace_manifest(&dir.join("Cargo.toml")) {
            return dir.to_path_buf();
        }
    }

    manifest_dir.parent().unwrap_or(manifest_dir).to_path_buf()
}

/// Whether a manifest declares a `[workspace]`.
///
/// A plain line scan keeps discovery cheap and dependency-free.
/// `[workspace.package]` or `[workspace.dependencies]` count too.
fn is_workspace_manifest(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    text.lines().any(|line| {
        let line = line.trim();
        line == "[workspace]" || line.starts_with("[workspace.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory under the system temp dir for one test's fixtures.
    fn temp_fixture(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp fixture dir created");
        dir
    }

    const CHILD_MARKER: &str = "BOATSWAIN_ENV_TEST_CHILD";

    #[test]
    fn clean_cargo_env_scrubs_the_child_environment() {
        let exe = env::current_exe().expect("test executable path");
        let mut command = Command::new(exe);
        command.arg("clean_cargo_env_child");
        command.env(CHILD_MARKER, "1");
        clean_cargo_env(&mut command);
        let status = command.status().expect("child test launched");
        assert!(status.success(), "child environment assertions failed");
    }

    #[test]
    fn clean_cargo_env_child() {
        if env::var(CHILD_MARKER).is_err() {
            return; // Parent run of the pair; only the spawned run asserts.
        }

        let keys = [
            "CARGO",
            "CARGO_MANIFEST_DIR",
            "RUSTUP_TOOLCHAIN",
            "CARGO_PKG_NAME",
        ];
        for key in keys {
            assert!(env::var(key).is_err(), "{key} leaked into the child");
        }

        assert!(env::var("PATH").is_ok(), "unrelated variables are kept");
    }

    #[test]
    fn workspace_root_finds_the_workspace_above() {
        let root = temp_fixture("boatswain-env-root-above");
        fs::create_dir_all(root.join("xtask")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"root\"\n\n[workspace]\nmembers = [\"xtask\"]\n",
        )
        .unwrap();
        fs::write(
            root.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\n",
        )
        .unwrap();

        assert_eq!(workspace_root(&root.join("xtask")), root);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn workspace_root_accepts_workspace_subtables() {
        let root = temp_fixture("boatswain-env-workspace-subtables");
        fs::create_dir_all(root.join("xtask")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"root\"\n\n[workspace.dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        fs::write(
            root.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\n",
        )
        .unwrap();

        assert_eq!(workspace_root(&root.join("xtask")), root);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn workspace_root_falls_back_to_the_parent() {
        let root = temp_fixture("boatswain-env-no-workspace");
        fs::create_dir_all(root.join("xtask")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"plain\"\n").unwrap();
        fs::write(
            root.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\n",
        )
        .unwrap();

        assert_eq!(workspace_root(&root.join("xtask")), root);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn workspace_root_is_the_manifest_dir_itself_when_pinned() {
        let root = temp_fixture("boatswain-env-self-workspace");
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"root\"\n\n[workspace]\n",
        )
        .unwrap();

        assert_eq!(workspace_root(&root), root);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn workspace_root_ignores_commented_workspace_tables() {
        let root = temp_fixture("boatswain-env-commented-workspace");
        fs::create_dir_all(root.join("xtask")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"plain\"\n# [workspace]\nmembers = []\n",
        )
        .unwrap();
        fs::write(
            root.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\n",
        )
        .unwrap();

        // No live `[workspace]` anywhere: the one-level-up fallback applies.
        assert_eq!(workspace_root(&root.join("xtask")), root);

        fs::remove_dir_all(&root).unwrap();
    }
}
