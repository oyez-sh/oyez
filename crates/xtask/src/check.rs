//! `cargo xtask check`: before a commit, formatting, clippy over the workspace (so the commit
//! builds) and the tests of what changed; `--all`, in a release's review, every test. Which tests
//! a change asks for is decided here, from the paths alone; how many checks run at once on a Mac
//! (one, `take_turn`) and on how many of its cores (`jobs`), here too.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// A crate of the workspace: its folder under `crates/`, its package, and whether it has a library
/// (its unit tests run with `--lib`) or only binaries (`--bins`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub dir: String,
    pub name: String,
    pub lib: bool,
}

/// One `cargo test` to run: its arguments after `cargo test`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub args: Vec<String>,
}

/// What a crate's changes ask of its tests.
#[derive(Default)]
struct Wants {
    /// Its unit tests, filtered by these module paths (`task::frontmatter::`).
    modules: BTreeSet<String>,
    /// These integration test files (`ops`), or all of them.
    files: BTreeSet<String>,
    all_files: bool,
    /// Every test of the crate: a change any of them may see.
    whole: bool,
}

/// The budget tests, each its label and `cargo test`'s arguments: timed against a budget, ignored
/// in a plain run, measured in optimized code as people run it. CI and a release's review run them
/// (`cargo xtask check --budgets`).
pub const BUDGETS: [(&str, &[&str]); 4] = [
    (
        "terminal budgets",
        &[
            "--release",
            "--locked",
            "-p",
            "oyez-terminal",
            "--test",
            "budget",
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads",
            "1",
        ],
    ),
    // A 1,000-task board, drawn with the real text system: scrolling and an edited file.
    (
        "board budget",
        &["--profile", "budget", "--locked", "-p", "oyez-app", "a_thousand", "--", "--ignored", "--nocapture"],
    ),
    // An 8 MB file opened at its middle, drawn with the real text system.
    (
        "file reader budget",
        &["--profile", "budget", "--locked", "-p", "oyez-app", "a_large_file", "--", "--ignored", "--nocapture"],
    ),
    (
        "vault load budget",
        &["--release", "--locked", "-p", "oyez-core", "--test", "vault_budget", "--", "--ignored", "--nocapture"],
    ),
];

/// How much past its budget a run may take where it runs among other work: CI's shared runners, a
/// release reviewed while agents build.
pub const BUDGET_FACTOR: &str = "2";

/// Each crate's test of what every release wrote, run by any change to its code (`docs/RELEASING.md`,
/// Upgrades): a file's format can change in any of core's modules, and an argument in any of the
/// CLI's that agents' hooks pass.
const FROM_PAST: [(&str, &str); 2] = [("oyez-core", "samples"), ("oyez-cli", "hooks_from_past")];

/// The workspace's own files: a change to one may change any crate's build.
const WORKSPACE: [&str; 3] = ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"];

/// The tests the files `changed` (paths from the workspace's root) ask for: a module's own, a
/// test file itself, a crate's root or manifest the whole crate, the workspace's files every
/// test; docs and mockups none.
pub fn plan(changed: &[&str], packages: &[Package]) -> Vec<Run> {
    let words = |words: &[&str]| Run { args: words.iter().map(|word| word.to_string()).collect() };
    if changed.iter().any(|path| WORKSPACE.contains(path) || path.starts_with(".cargo/")) {
        return vec![words(&["--workspace"])];
    }
    let mut wants: BTreeMap<&str, Wants> = BTreeMap::new();
    for path in changed {
        let Some((dir, inside)) = path.strip_prefix("crates/").and_then(|rest| rest.split_once('/')) else { continue };
        let Some(package) = packages.iter().find(|package| package.dir == dir) else { continue };
        let want = wants.entry(&package.name).or_default();
        let (top, rest) = inside.split_once('/').unwrap_or((inside, ""));
        match (top, rest.strip_suffix(".rs")) {
            ("src", Some("lib" | "main")) => want.whole = true,
            ("src", Some(module)) => {
                let module = module.strip_suffix("/mod").unwrap_or(module);
                want.modules.insert(format!("{}::", module.replace('/', "::")));
                if let Some((_, test)) = FROM_PAST.iter().find(|(crate_name, _)| *crate_name == package.name) {
                    want.files.insert(test.to_string());
                }
            }
            ("tests", Some(file)) if !file.contains('/') => {
                want.files.insert(file.to_string());
            }
            ("tests", _) => want.all_files = true,
            // Its manifest, a build script, what it compiles in (assets, an icon).
            _ => want.whole = true,
        }
    }
    let mut runs = Vec::new();
    // Every feature on, as the app builds them (`watch`): a test file that needs one runs, and a
    // crate is built once as the app has it, not again without.
    let words = |args: &[&str]| {
        let mut run = words(&args[..2]);
        run.args.push("--all-features".to_string());
        run.args.extend(args[2..].iter().map(|arg| arg.to_string()));
        run
    };
    for (name, want) in wants {
        let lib = packages.iter().any(|package| package.name == name && package.lib);
        if want.whole {
            runs.push(words(&["-p", name]));
            continue;
        }
        if !want.modules.is_empty() {
            let mut run = words(&["-p", name, if lib { "--lib" } else { "--bins" }, "--"]);
            run.args.extend(want.modules);
            runs.push(run);
        }
        if want.all_files {
            runs.push(words(&["-p", name, "--tests"]));
        } else if !want.files.is_empty() {
            let mut run = words(&["-p", name]);
            run.args.extend(want.files.into_iter().flat_map(|file| ["--test".to_string(), file]));
            runs.push(run);
        }
    }
    runs
}

/// The paths `git status --porcelain -z --untracked-files=all` says changed: staged, not, or new;
/// a renamed file by its new path.
pub fn changed(status: &str) -> Vec<String> {
    let mut entries = status.split('\0').filter(|entry| entry.len() > 3);
    let mut paths = Vec::new();
    while let Some(entry) = entries.next() {
        let (state, path) = entry.split_at(3);
        paths.push(path.to_string());
        // A rename or a copy: the path it came from follows, its own entry.
        if state.starts_with(['R', 'C']) {
            entries.next();
        }
    }
    paths
}

/// The cores a check leaves the rest of the Mac: the agents, the app and you. Measured on an M1
/// Max (`lighter-checks`, 30 December 2026): a cold check at 6 jobs of 10 is 17% slower, and work
/// beside it runs as fast as on an idle Mac, not twice as slow.
const LEFT_FREE: usize = 4;

/// How many jobs a check's cargo runs on a Mac of `cores`: `LEFT_FREE` fewer, never under half.
pub fn jobs(cores: usize) -> usize {
    cores.saturating_sub(LEFT_FREE).max(cores.div_ceil(2))
}

/// Whose check holds the turn, as one waiting says it: its task's (`TASK_ID`, set in a task's
/// panes and hooks), else its folder's.
pub fn holder(task: Option<&str>, root: &Path) -> String {
    match task.filter(|task| !task.is_empty()) {
        Some(task) => format!("{task}'s check"),
        None => format!("the check in {}", root.display()),
    }
}

/// What a check says while another's runs (`holder`'s words, empty when read before it wrote
/// them).
pub fn waiting(holder: &str) -> String {
    let holder = if holder.is_empty() { "another check" } else { holder };
    format!("check: waiting for {holder}, one check at a time on this Mac")
}

/// A check's turn on this Mac, held until it is dropped. Three cold checks at once took each
/// twice as long as one alone and made everything else on the Mac 5 to 9 times slower; one at a
/// time, each ends sooner but the last, and nothing else slows. The system lets it go when its
/// process ends, however it ends: never a turn left held.
pub struct Turn {
    _held: File,
}

/// Takes the turn `lock` (a file, made with its folder) stands for, written `holder`'s; when
/// another check holds it, first `waiting` with whose it is (empty if read before they wrote it),
/// then waits for it to end.
pub fn take_turn(lock: &Path, holder: &str, waiting: impl FnOnce(&str)) -> std::io::Result<Turn> {
    if let Some(folder) = lock.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = File::options().read(true).write(true).create(true).truncate(false).open(lock)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            let mut theirs = String::new();
            file.read_to_string(&mut theirs)?;
            waiting(theirs.trim());
            file.lock()?;
        }
        Err(TryLockError::Error(e)) => return Err(e),
    }
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(holder.as_bytes())?;
    Ok(Turn { _held: file })
}

/// What a branch changed since it left a ref (`git diff --name-only -z <ref>...HEAD`), then what
/// is not committed (`changed`), each path once: a branch signed off is all committed, so its
/// status alone says nothing changed.
pub fn changed_since(diff: &str, status: &str) -> Vec<String> {
    let mut paths: Vec<String> = diff.split('\0').filter(|path| !path.is_empty()).map(String::from).collect();
    for path in changed(status) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packages() -> Vec<Package> {
        let package = |dir: &str, name: &str, lib: bool| Package { dir: dir.into(), name: name.into(), lib };
        vec![package("app", "oyez-app", false), package("cli", "oyez-cli", false), package("core", "oyez-core", true)]
    }

    fn runs(changed: &[&str]) -> Vec<String> {
        plan(changed, &packages()).into_iter().map(|run| run.args.join(" ")).collect()
    }

    #[test]
    fn since_a_branch_left_main_what_it_changed_and_what_is_not_committed_each_once() {
        // `git diff --name-only -z main...HEAD`, then `git status --porcelain -z`.
        let diff = "crates/core/src/ops.rs\0decisions.md\0crates/app/src/window.rs\0";
        let status = " M crates/core/src/ops.rs\0?? crates/core/tests/new.rs\0";
        assert_eq!(
            changed_since(diff, status),
            ["crates/core/src/ops.rs", "decisions.md", "crates/app/src/window.rs", "crates/core/tests/new.rs"]
        );
        assert_eq!(changed_since("", ""), Vec::<String>::new(), "nothing since: nothing to test");
    }

    #[test]
    fn git_s_status_says_what_changed_a_rename_by_its_new_name() {
        let status = " M crates/app/src/board.rs\0M  decisions.md\0R  crates/app/src/installed.rs\0crates/app/src/tab_menu.rs\0?? docs/My notes.md\0 D crates/core/src/gone.rs\0";
        assert_eq!(
            changed(status),
            [
                "crates/app/src/board.rs",
                "decisions.md",
                "crates/app/src/installed.rs",
                "docs/My notes.md",
                "crates/core/src/gone.rs"
            ]
        );
        assert!(changed("").is_empty());
    }

    #[test]
    fn any_change_to_core_s_code_reads_again_what_each_release_wrote() {
        assert_eq!(
            runs(&["crates/core/src/settings.rs"]),
            ["-p oyez-core --all-features --lib -- settings::", "-p oyez-core --all-features --test samples"]
        );
        assert_eq!(
            runs(&["crates/core/src/space_file.rs", "crates/core/tests/ops.rs"]),
            [
                "-p oyez-core --all-features --lib -- space_file::",
                "-p oyez-core --all-features --test ops --test samples"
            ]
        );
        assert_eq!(
            runs(&["crates/app/src/board.rs"]),
            ["-p oyez-app --all-features --bins -- board::"],
            "not the app's"
        );
        assert_eq!(
            runs(&["crates/cli/src/main.rs"]),
            ["-p oyez-cli --all-features"],
            "the CLI's root runs it whole, hooks_from_past with it"
        );
        assert_eq!(
            runs(&["crates/cli/src/args.rs"]),
            ["-p oyez-cli --all-features --bins -- args::", "-p oyez-cli --all-features --test hooks_from_past"],
            "the hooks each release wrote, run by today's oyez"
        );
    }

    #[test]
    fn a_module_changed_runs_its_tests_and_a_crate_s_modules_run_together() {
        assert_eq!(runs(&["crates/app/src/space_view.rs"]), ["-p oyez-app --all-features --bins -- space_view::"]);
        assert_eq!(
            runs(&["crates/core/src/vault.rs", "crates/core/src/task/frontmatter.rs", "crates/core/src/task/mod.rs"]),
            [
                "-p oyez-core --all-features --lib -- task:: task::frontmatter:: vault::",
                "-p oyez-core --all-features --test samples"
            ],
            "one run a crate, its filters in order, once each"
        );
        assert_eq!(
            runs(&["crates/core/src/goto.rs", "crates/app/src/palette.rs"]),
            [
                "-p oyez-app --all-features --bins -- palette::",
                "-p oyez-core --all-features --lib -- goto::",
                "-p oyez-core --all-features --test samples"
            ]
        );
    }

    #[test]
    fn a_test_file_runs_itself_and_a_crate_s_root_runs_the_crate() {
        assert_eq!(runs(&["crates/core/tests/ops.rs"]), ["-p oyez-core --all-features --test ops"]);
        assert_eq!(
            runs(&["crates/core/tests/common/mod.rs"]),
            ["-p oyez-core --all-features --tests"],
            "shared by every test file"
        );
        assert_eq!(
            runs(&["crates/app/src/main.rs", "crates/app/src/board.rs"]),
            ["-p oyez-app --all-features"],
            "the whole crate"
        );
        assert_eq!(runs(&["crates/app/Cargo.toml"]), ["-p oyez-app --all-features"]);
        assert_eq!(
            runs(&["crates/app/assets/icons/edit.svg"]),
            ["-p oyez-app --all-features"],
            "what the crate compiles in"
        );
    }

    #[test]
    fn a_check_builds_on_four_cores_fewer_than_the_mac_has_never_under_half() {
        assert_eq!(jobs(10), 6, "an M1 Max: the agents, the app and you keep four");
        assert_eq!(jobs(16), 12);
        assert_eq!(jobs(8), 4);
        assert_eq!(jobs(6), 3, "half, not two");
        assert_eq!(jobs(1), 1);
    }

    #[test]
    fn a_check_waiting_says_whose_it_waits_for() {
        assert_eq!(holder(Some("fix-auth"), Path::new("/w/fix-auth/oyez")), "fix-auth's check");
        assert_eq!(holder(Some(""), Path::new("/Users/me/oyez")), "the check in /Users/me/oyez", "no task");
        assert_eq!(holder(None, Path::new("/Users/me/oyez")), "the check in /Users/me/oyez");
        assert_eq!(waiting("fix-auth's check"), "check: waiting for fix-auth's check, one check at a time on this Mac");
        assert_eq!(
            waiting(""),
            "check: waiting for another check, one check at a time on this Mac",
            "read before its holder wrote its name"
        );
    }

    #[test]
    fn the_workspace_s_own_files_run_everything_and_docs_nothing() {
        for root in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml"] {
            assert_eq!(runs(&[root]), ["--workspace"], "{root}");
        }
        assert!(runs(&["decisions.md", "mockups/oyez-board.html", "screenshots/x.png", "docs/plans/a.md"]).is_empty());
        assert!(runs(&["crates/unknown/src/a.rs"]).is_empty(), "no such crate: nothing to test");
    }
}
