//! Lifecycle hooks (decisions.md §11, `docs/plans/lifecycle-hooks.md`): the commands a board runs
//! when a task lands in a column, once per repo of the task unless a hook says where (`in:`,
//! `once:`) and for which tasks (`tags:`), hook by hook, stopping at the first failure. Each runs
//! to its end, its first failed line (`shell`) or its timeout; only the tail of its output is kept.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::board::{BoardConfig, Hook};
use crate::machine::Machine;
use crate::task::TaskId;
use crate::task_folder;
use crate::words::Trouble;

/// The longest a hook runs before it is stopped, and fails: a hook is a command that finishes.
pub const TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// What is kept of a hook's output: its last lines, within so many bytes.
pub const TAIL_LINES: usize = 40;
pub const TAIL_BYTES: usize = 16 * 1024;

/// Where a hook runs: a repo's worktree (`REPO` its name), or the task's folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub dir: PathBuf,
    pub repo: Option<String>,
}

/// One hook, in one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub command: String,
    /// What `board.yml` names it (`merge into main`), when it does.
    pub name: Option<String>,
    pub place: Place,
}

/// How a hook went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// Its exit code; `None` when a signal ended it.
    Failed(Option<i32>),
    TimedOut,
    /// It could not start, and why.
    NotStarted(String),
    /// An earlier one failed.
    NotRun,
}

/// A hook run: how it went, how long it took, the tail of its output, and the line of its
/// command a failed command stopped it at (1 its first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub step: Step,
    pub outcome: Outcome,
    pub duration: Duration,
    pub tail: String,
    pub stopped_at: Option<usize>,
}

impl Ran {
    /// A step an earlier failure left: not run.
    fn not_run(step: Step) -> Ran {
        Ran { step, outcome: Outcome::NotRun, duration: Duration::ZERO, tail: String::new(), stopped_at: None }
    }

    /// The line of its command that failed, when it failed (`failed_line`).
    pub fn failed_line(&self) -> Option<FailedLine> {
        match self.outcome {
            Outcome::Failed(_) => failed_line(&self.step.command, self.stopped_at),
            _ => None,
        }
    }

    /// As `failed_line`, beside the hook said as `title`: none when its one line is what names
    /// it (`git push failed`, never `git push failed: git push`).
    pub fn failed_line_beside(&self, title: &str) -> Option<FailedLine> {
        self.failed_line().filter(|line| line.number.is_some() || line.text != title)
    }
}

/// The line of a failed `command` that failed: in a block, the line a failed command stopped it
/// at (`stopped_at`, 1 its first); a command of one line, itself, whatever stopped it.
pub fn failed_line(command: &str, stopped_at: Option<usize>) -> Option<FailedLine> {
    let command = command.trim_end_matches('\n');
    if !command.contains('\n') {
        return Some(FailedLine { number: None, text: command.trim().to_string() });
    }
    let number = stopped_at?;
    let text = command.lines().nth(number.checked_sub(1)?)?.trim().to_string();
    Some(FailedLine { number: Some(number), text })
}

/// A failed hook's line, as written: its number in its block (`None` for a hook of one line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedLine {
    pub number: Option<usize>,
    pub text: String,
}

impl FailedLine {
    /// After `failed`: ` at line 3: cargo test`, `: git push`.
    pub fn after_failed(&self) -> String {
        match self.number {
            Some(number) => format!(" at line {number}: {}", self.text),
            None => format!(": {}", self.text),
        }
    }

    /// On its own: `line 3: cargo test`, `git push`.
    pub fn said(&self) -> String {
        match self.number {
            Some(number) => format!("line {number}: {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// How hooks run: their shell (`shell::ZSH`), your login shell, whose environment each is given
/// (`None`: oyez's own), the task's environment, and the timeout.
#[derive(Clone, Debug)]
pub struct Runner {
    pub shell: PathBuf,
    pub login: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

/// The hooks a column runs: its board's, when the board says (`[]` is saying none), else the
/// app's defaults'.
pub fn hooks_for(board: &BoardConfig, defaults: Option<&BoardConfig>, status: &str) -> Vec<Hook> {
    let said = |config: &BoardConfig| {
        config.on_status.iter().find(|(column, _)| column == status).map(|(_, hooks)| hooks.clone())
    };
    said(board).or_else(|| defaults.and_then(said)).unwrap_or_default()
}

/// Where a task's hooks run: each repo's worktree, by the task folder's plan; the task's folder
/// when it has none. A repo with no clone on this Mac has no worktree, so no place.
pub fn places(plan: &crate::task_folder::Plan) -> Vec<Place> {
    let places: Vec<Place> = plan.worktrees.iter().map(|worktree| in_worktree(&worktree.path)).collect();
    if places.is_empty() { vec![once(plan)] } else { places }
}

/// A repo's worktree as a place, `REPO` its folder's name.
fn in_worktree(path: &Path) -> Place {
    Place { dir: path.to_path_buf(), repo: path.file_name().map(|name| name.to_string_lossy().into_owned()) }
}

/// The task's folder, with no `REPO`.
fn once(plan: &crate::task_folder::Plan) -> Place {
    Place { dir: plan.dir.clone(), repo: None }
}

/// Why a task in `repos` (as its `repos:` writes them) tagged `tags` skips `hook`, if it does:
/// tagged none of its `tags:` (`not tagged release`), or in none of its `in:` repos. Said in the
/// run's pane and an agent's answer, never a failure.
pub fn skipped_by(hook: &Hook, repos: &[String], tags: &[String]) -> Option<String> {
    let scope = &hook.scope;
    if !scope.tags.is_empty() && !scope.tags.iter().any(|wanted| tags.iter().any(|tag| crate::tags::same(tag, wanted)))
    {
        return Some(say!("not tagged {}", scope.tags.join(" or ")));
    }
    let only_in = scope.only_in.as_ref()?;
    let has = |repo: &String| repos.iter().any(|named| crate::task_folder::normalize(named).as_ref() == Some(repo));
    (!only_in.iter().any(has)).then(|| say!("not in this task's repos"))
}

/// A column's `hooks` for a task in `repos` tagged `tags`: those that run for it, in order, and
/// those it skips (`skipped_by`), each in its place.
pub fn for_task(hooks: Vec<Hook>, repos: &[String], tags: &[String]) -> (Vec<Hook>, Vec<Skipped>) {
    let (mut runs, mut skipped) = (Vec::new(), Vec::new());
    for hook in hooks {
        match skipped_by(&hook, repos, tags) {
            Some(why) => skipped.push(Skipped { hook, why, after: runs.len() }),
            None => runs.push(hook),
        }
    }
    (runs, skipped)
}

/// Where one hook runs for a task: its places, and the repos its `in:` names that the task has
/// and this Mac has no copy of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub found: Vec<Place>,
    pub missing: Vec<String>,
}

/// Where `hook` runs for a task whose folder is `plan`, one it does not skip (`skipped_by`): its
/// `in:` repos' worktrees, the task's folder for `once:`, else every place (`places`). Its `in:`
/// repos with no clone on this Mac are `missing`: the hook cannot run, never passing for a check
/// it did not run, and never in a folder that is not their copy.
pub fn places_of(hook: &Hook, plan: &crate::task_folder::Plan) -> Places {
    if hook.scope.once {
        return Places { found: vec![once(plan)], missing: Vec::new() };
    }
    let Some(only_in) = &hook.scope.only_in else { return Places { found: places(plan), missing: Vec::new() } };
    let made = plan.worktrees.iter().filter(|worktree| only_in.contains(&worktree.repo));
    let found = made.map(|worktree| in_worktree(&worktree.path)).collect();
    let missing = plan.missing.iter().filter(|repo| only_in.contains(repo)).cloned().collect();
    Places { found, missing }
}

/// The steps for `hooks` in `places`: hook by hook, each in every place, so every repo's tests
/// run before any repo's push.
pub fn steps(hooks: &[Hook], places: &[Place]) -> Vec<Step> {
    hooks
        .iter()
        .flat_map(|hook| {
            places.iter().map(|place| Step { command: hook.cmd.clone(), name: hook.name.clone(), place: place.clone() })
        })
        .collect()
}

/// The last `TAIL_LINES` lines of `output`, within `TAIL_BYTES`, as text: as a terminal shows it
/// (`histories::plain`), what results and agents read.
pub fn tail(output: &[u8]) -> String {
    let text = crate::histories::plain(&String::from_utf8_lossy(output));
    let lines: Vec<&str> = text.trim_end_matches('\n').lines().collect();
    let mut kept = lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n");
    if kept.len() > TAIL_BYTES {
        let cut = (kept.len() - TAIL_BYTES..kept.len()).find(|at| kept.is_char_boundary(*at)).unwrap_or(kept.len());
        kept.drain(..cut);
    }
    kept
}

/// Runs `steps` in order, `told` after each, stopping at the first that does not go ok: the rest
/// are said not run.
pub fn run_all(steps: Vec<Step>, runner: &Runner, mut told: impl FnMut(&Ran)) -> Vec<Ran> {
    let mut ran: Vec<Ran> = Vec::with_capacity(steps.len());
    for step in steps {
        if ran.iter().any(|done| done.outcome != Outcome::Ok) {
            ran.push(Ran::not_run(step));
            continue;
        }
        let done = run_one(step, runner);
        told(&done);
        ran.push(done);
    }
    ran
}

/// The most of a hook's output held while it runs, from which its tail is taken.
const HELD: usize = 4 * TAIL_BYTES;

/// How long a hook's output is waited for once it has exited: a job it left holding its output
/// does not hold the hooks up.
const OUTPUT_WAIT: Duration = Duration::from_secs(1);

/// What takes a hook's output as it comes, on its reader's thread.
pub type Out = std::sync::Arc<dyn Fn(&[u8]) + Send + Sync>;

/// Where a hook's output goes as it comes, besides its tail: a pane's terminal, so many columns
/// wide.
#[derive(Clone)]
pub struct Watch {
    pub columns: u16,
    pub out: Out,
}

/// How wide a hook's terminal is when no pane watches it.
const COLUMNS: u16 = 100;

/// Runs one hook to its end, or stops it (its whole process group) at the runner's timeout.
pub fn run_one(step: Step, runner: &Runner) -> Ran {
    run_watched(step, runner, None)
}

/// As `run_one`, its output written to `watch` as it comes. It writes to a terminal of its own, as
/// in a pane (its colours, a progress bar drawn in place), with no input: one that asks has no
/// answer, and no terminal of its own to ask from, so it fails rather than waits.
pub fn run_watched(step: Step, runner: &Runner, watch: Option<&Watch>) -> Ran {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex, mpsc};
    let started = std::time::Instant::now();
    let done = |step, outcome, tail| Ran { step, outcome, duration: started.elapsed(), tail, stopped_at: None };
    let dir = &step.place.dir;
    if !dir.is_dir() {
        let why = say!("the {} folder it runs in is not there", crate::words::named(dir));
        return done(step, Outcome::NotStarted(why), String::new());
    }
    let columns = watch.map_or(COLUMNS, |watch| watch.columns);
    let (reading, writing) = match crate::process::terminal(columns) {
        Ok(terminal) => terminal,
        Err(e) => return done(step, Outcome::NotStarted(format!("cannot make it a terminal: {e}")), String::new()),
    };
    let (out, err) = match (writing.try_clone(), writing.try_clone()) {
        (Ok(out), Ok(err)) => (out, err),
        (Err(e), _) | (_, Err(e)) => {
            return done(step, Outcome::NotStarted(format!("cannot make it a terminal: {e}")), String::new());
        }
    };
    drop(writing);
    let given = |command: &mut std::process::Command| {
        command
            // A pane's identity, inherited by what runs the hook (`oyez task move` from a pane), is
            // never the hook's: it gets the secret its run is handed, or none (decisions.md §10).
            .env_remove(crate::callers::SECRET_ENV)
            .env_remove(crate::socket::PANE_ENV)
            // A terminal that draws colours, and nothing paged: no one is there to page.
            .env("TERM", "xterm-256color")
            .env("PAGER", "cat")
            .env("GIT_PAGER", "cat")
            .envs(runner.env.iter().map(|(name, value)| (name, value)));
        // In no repo's copy (`once:`, a task with none), no `REPO`: never one inherited from
        // what runs oyez (a hook, a pane in a repo's copy).
        match &step.place.repo {
            Some(repo) => command.env("REPO", repo),
            None => command.env_remove("REPO"),
        };
    };
    let told = crate::shell::Told::new();
    let made = crate::shell::command_with(&runner.shell, runner.login.as_deref(), &step.command, &told, given);
    // What your login shell printed as it started shows first, as when the hook ran in it.
    let said = crate::shell::as_a_terminal_shows(&made.said);
    if let Some(watch) = watch.filter(|_| !said.is_empty()) {
        (watch.out)(&said);
    }
    let mut command = match made.command {
        Ok(command) => command,
        Err(why) => return done(step, Outcome::NotStarted(why), tail(&said)),
    };
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        // A group of its own: stopping it stops all it started.
        .process_group(0);
    let spawned = crate::process::spawn(&mut command);
    // The terminal's other end is the hook's alone: once it and all it started are gone, its
    // output ends.
    drop(command);
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            let why = say!("{} would not start: {}", crate::words::named(&runner.shell), crate::words::disk(&e));
            return done(step, Outcome::NotStarted(why), String::new());
        }
    };
    // Its output, as it comes, watched; the last of it held, after what your login shell said.
    let held = Arc::new(Mutex::new(std::collections::VecDeque::<u8>::from(said)));
    let (read_all, reader_done) = mpsc::channel();
    {
        let (held, watch) = (held.clone(), watch.cloned());
        let mut reading = reading;
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            // A terminal whose other end is closed says so as an error: its end.
            while let Ok(read @ 1..) = reading.read(&mut chunk) {
                if let Some(watch) = &watch {
                    (watch.out)(&chunk[..read]);
                }
                let mut held = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                held.extend(&chunk[..read]);
                let over = held.len().saturating_sub(HELD);
                held.drain(..over);
            }
            let _ = read_all.send(());
        });
    }
    let group = child.id();
    let (exited, exit) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = exited.send(child.wait());
    });
    let outcome = match exit.recv_timeout(runner.timeout) {
        Ok(Ok(status)) if status.success() => Outcome::Ok,
        Ok(Ok(status)) => Outcome::Failed(status.code()),
        Ok(Err(_)) => Outcome::Failed(None),
        Err(_) => {
            stop_group(group);
            let _ = exit.recv();
            Outcome::TimedOut
        }
    };
    // What it left running in its group goes with it, so its output ends.
    stop_group(group);
    let _ = reader_done.recv_timeout(OUTPUT_WAIT);
    let output: Vec<u8> = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().copied().collect();
    let stopped_at = match outcome {
        Outcome::Failed(_) => told.line(),
        _ => None,
    };
    Ran { stopped_at, ..done(step, outcome, tail(&output)) }
}

/// Stops a process group at once; one already gone is nothing to stop.
fn stop_group(group: u32) {
    const SIGKILL: i32 = 9;
    unsafe extern "C" {
        fn killpg(group: i32, signal: i32) -> i32;
    }
    if let Ok(group) = i32::try_from(group) {
        // SAFETY: a signal to the process group this runner made for the hook.
        unsafe { killpg(group, SIGKILL) };
    }
}

/// The app's default hooks (`hooks.yml` in oyez's folder, the same `hooks:` block as a
/// board's): none when there is no such file.
pub fn load_defaults(path: &std::path::Path) -> Result<Option<BoardConfig>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(say!("{} cannot be read: {}", crate::words::named(path), crate::words::disk(&e))),
    };
    BoardConfig::from_raw(&text).map(Some).map_err(|e| say!("{} {e}", crate::words::named(path)))
}

/// The hooks `status` runs on this Mac (`hooks_for`), the app's defaults read from `defaults`;
/// and, when they cannot be read, why, the board's own hooks still said. Disk: off the UI thread.
pub fn column_hooks(defaults: &Path, board: &BoardConfig, status: &str) -> (Vec<Hook>, Option<Trouble>) {
    let defaults = load_defaults(defaults);
    let trouble = defaults.as_ref().err().map(|why| {
        let said = say!(
            "Your default hooks did not run: oyez's hooks.yml cannot be read. Fix it, and they run on the next move."
        );
        Trouble::new(said).printed(why.clone())
    });
    (hooks_for(board, defaults.ok().flatten().as_ref(), status), trouble)
}

/// A column's hooks to run for a task: what was entered, and what to know off the UI thread.
pub struct Run {
    pub board: String,
    pub task: TaskId,
    pub status: String,
    pub config: BoardConfig,
    pub repos: Vec<String>,
    pub tags: Vec<String>,
}

/// A column's hooks for a task, ready to run one by one: where it works made first, as opening its
/// space makes it (its folder, a worktree per repo this Mac has a clone of).
pub struct Prepared {
    /// Those that run for this task, in order: the ones it skips are not among them.
    pub hooks: Vec<Hook>,
    /// Where each of `hooks` runs.
    pub places: Vec<Places>,
    /// Those it skips, in their place.
    pub skipped: Vec<Skipped>,
    /// How they run.
    pub runner: Runner,
    /// What to say before any runs: unreadable defaults.
    pub trouble: Option<Trouble>,
}

/// A column's hook a task skips (`skipped_by`): the hook, why, and how many of those that run
/// come before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub hook: Hook,
    pub why: String,
    pub after: usize,
}

impl Prepared {
    /// Runs hook `at`, in every place, stopping at the first failure: how each went. Blocks while
    /// it runs (up to `TIMEOUT` a place): on a thread of its own.
    pub fn run_hook(&self, at: usize) -> Vec<Ran> {
        self.run_hook_with(at, &[], None)
    }

    /// As `run_hook`, its programs handed `handed` too: what is this run's alone (its secret).
    /// Watched, it is written there as its pane shows it (`hook_run`): its heading, then in each
    /// place its command, its output as it comes and how it ended; a line's gap after it passed.
    pub fn run_hook_with(&self, at: usize, handed: &[(String, String)], watch: Option<&Watch>) -> Vec<Ran> {
        let Some(hook) = self.hooks.get(at) else { return Vec::new() };
        let say = |text: &str| {
            if let Some(watch) = watch {
                (watch.out)(text.as_bytes());
            }
        };
        let title = hook.title();
        // Those skipped before it, in their place; the last's after it, once it passed.
        let skipped = |after: usize| {
            for skipped in self.skipped.iter().filter(|skipped| skipped.after == after) {
                say(&crate::hook_run::skipped(&skipped.hook.title(), &skipped.why));
                say(crate::hook_run::GAP);
            }
        };
        skipped(at);
        say(&crate::hook_run::heading(at + 1, self.hooks.len(), &title));
        let mut runner = self.runner.clone();
        runner.env.extend_from_slice(handed);
        let (places, missing) = match self.places.get(at) {
            Some(places) => (places.found.as_slice(), places.missing.as_slice()),
            None => (&[][..], &[][..]),
        };
        // A repo it is for with no copy here: it cannot run, in any of its places.
        if !missing.is_empty() {
            let ran = not_started(hook, &say!("this Mac has no copy of {}", missing.join(", ")));
            say(&crate::hook_run::ended(&title, &ran));
            return vec![ran];
        }
        let several = places.len() > 1;
        let columns = watch.map_or(COLUMNS, |watch| watch.columns).into();
        let mut ran: Vec<Ran> = Vec::with_capacity(places.len());
        for step in steps(std::slice::from_ref(hook), places) {
            // The first failure stops the rest.
            if ran.iter().any(|done| done.outcome != Outcome::Ok) {
                ran.push(Ran::not_run(step));
                continue;
            }
            let repo = step.place.repo.as_deref().filter(|_| several);
            say(&crate::hook_run::command(&step.command, repo, columns));
            let done = run_watched(step.clone(), &runner, watch);
            say(&crate::hook_run::ended(&title, &done));
            ran.push(done);
        }
        if ran.iter().all(|done| done.outcome == Outcome::Ok) {
            say(crate::hook_run::GAP);
            if at + 1 == self.hooks.len() {
                skipped(self.hooks.len());
            }
        }
        ran
    }
}

/// A hook that could not run at all, and why: what a move it would stop says.
pub fn not_started(hook: &Hook, why: &str) -> Ran {
    let place = Place { dir: PathBuf::new(), repo: None };
    let step = Step { command: hook.cmd.clone(), name: hook.name.clone(), place };
    Ran {
        step,
        outcome: Outcome::NotStarted(why.to_string()),
        duration: Duration::ZERO,
        tail: String::new(),
        stopped_at: None,
    }
}

/// `run`'s hooks, prepared where the task works, with its environment, to run with your login
/// shell's (decisions.md §11): disk and git, off the UI thread.
pub fn prepare(root: &Path, machine: &Machine, run: &Run) -> Prepared {
    let (column, trouble) = column_hooks(&machine.hook_defaults, &run.config, &run.status);
    let login = machine.login_shell.clone();
    let runner = |env| Runner { shell: crate::shell::ZSH.into(), login, env, timeout: TIMEOUT };
    let (hooks, skipped) = for_task(column, &run.repos, &run.tags);
    if hooks.is_empty() {
        return Prepared { hooks, places: Vec::new(), skipped, runner: runner(Vec::new()), trouble };
    }
    let (plan, _, _) = task_folder::make(root, machine, &run.board, &run.task, &run.repos);
    // Its ports, given now if it never opened; none to give is its space's to say.
    let port = crate::ports::of_task(&machine.ports, root, &run.task).ok();
    let env = task_folder::env(root, &run.board, &run.task, &plan, port).into_iter().collect();
    let places = hooks.iter().map(|hook| places_of(hook, &plan)).collect();
    Prepared { hooks, places, skipped, runner: runner(env), trouble }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The commands of `hooks`, in order.
    fn cmds(hooks: Vec<Hook>) -> Vec<String> {
        hooks.into_iter().map(|hook| hook.cmd).collect()
    }

    fn board(yaml: &str) -> BoardConfig {
        BoardConfig::from_raw(yaml).unwrap()
    }

    #[test]
    fn a_column_runs_its_board_s_hooks_else_the_app_s() {
        let defaults = board("hooks:\n  on_status:\n    in-progress: [\"git fetch\"]\n    review: [\"cargo test\"]\n");
        let own = board(
            "columns: [todo, in-progress, review, done]\nhooks:\n  on_status:\n    in-progress: [\"make\", \"make check\"]\n    review: []\n",
        );
        assert_eq!(cmds(hooks_for(&own, Some(&defaults), "in-progress")), ["make", "make check"]);
        assert!(hooks_for(&own, Some(&defaults), "review").is_empty(), "[] says none");
        assert!(hooks_for(&own, Some(&defaults), "todo").is_empty());
        let silent = board("columns: [todo, in-progress, review, done]\n");
        assert_eq!(cmds(hooks_for(&silent, Some(&defaults), "in-progress")), ["git fetch"], "the app's default");
        assert!(hooks_for(&silent, None, "in-progress").is_empty());
    }

    #[test]
    fn the_app_s_defaults_are_read_from_their_own_file() {
        let dir = std::env::temp_dir().join(format!("oyez-hooks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load_defaults(&dir.join("none.yml")), Ok(None));
        std::fs::write(dir.join("hooks.yml"), "hooks:\n  on_status:\n    review: [\"cargo test\"]\n").unwrap();
        let defaults = load_defaults(&dir.join("hooks.yml")).unwrap().expect("read");
        assert_eq!(cmds(hooks_for(&defaults, None, "review")), ["cargo test"]);
        std::fs::write(dir.join("bad.yml"), "hooks: [nope\n").unwrap();
        assert!(load_defaults(&dir.join("bad.yml")).is_err_and(|why| why.contains("bad.yml")));
        // A column's hooks on this Mac: the defaults where the board says none, and what could
        // not be read said, the board's own still run.
        let own = board("hooks:\n  on_status:\n    done: [\"git push\"]\n");
        assert_eq!(column_hooks(&dir.join("hooks.yml"), &own, "review"), (vec![hook("cargo test")], None));
        let (hooks, trouble) = column_hooks(&dir.join("bad.yml"), &own, "done");
        assert_eq!(hooks, [hook("git push")]);
        let trouble = trouble.expect("said");
        assert_eq!(
            trouble.words,
            "Your default hooks did not run: oyez's hooks.yml cannot be read. Fix it, and they run on the next move."
        );
        assert!(
            trouble.output.is_some_and(|printed| printed.starts_with("bad.yml line 1: ")),
            "where, behind copy output"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn hook(cmd: &str) -> Hook {
        Hook { name: None, cmd: cmd.into(), ..Hook::default() }
    }

    #[test]
    fn hooks_run_in_each_repo_s_worktree_else_in_the_task_s_folder() {
        use crate::task::TaskId;
        use crate::task_folder::{Clones, plan};
        let task = TaskId::parse("fix-auth").unwrap();
        let mut clones = Clones::new();
        clones.insert("github.com/org/api".into(), "/src/api".into());
        let two = plan(Path::new("/w"), "b", &task, &["github.com/org/api", "github.com/org/web"], &clones);
        let where_: Vec<(PathBuf, Option<String>)> = places(&two).into_iter().map(|p| (p.dir, p.repo)).collect();
        assert_eq!(where_, [(PathBuf::from("/w/b/fix-auth/api"), Some("api".to_string()))], "web has no clone here");
        let none = plan(Path::new("/w"), "b", &task, &[], &clones);
        assert_eq!(places(&none), [Place { dir: "/w/b/fix-auth".into(), repo: None }]);
    }

    #[test]
    fn hooks_run_hook_by_hook_in_every_place() {
        let places = [
            Place { dir: "/w/api".into(), repo: Some("api".into()) },
            Place { dir: "/w/web".into(), repo: Some("web".into()) },
        ];
        let plain = |cmd: &str| Hook { name: None, cmd: cmd.into(), ..Hook::default() };
        let steps = steps(&[plain("cargo test"), plain("gh pr create")], &places);
        let said: Vec<(&str, &str)> =
            steps.iter().map(|s| (s.command.as_str(), s.place.repo.as_deref().unwrap())).collect();
        assert_eq!(
            said,
            [("cargo test", "api"), ("cargo test", "web"), ("gh pr create", "api"), ("gh pr create", "web")]
        );
    }

    #[test]
    fn only_the_tail_of_a_hook_s_output_is_kept() {
        let output: String = (1..=100).map(|n| format!("line {n}\n")).collect();
        let kept = tail(output.as_bytes());
        assert_eq!(kept.lines().count(), TAIL_LINES);
        assert!(kept.starts_with("line 61\n") && kept.ends_with("line 100"), "{kept}");
        let long = format!("{}\nlast", "x".repeat(100_000));
        let kept = tail(long.as_bytes());
        assert!(kept.len() <= TAIL_BYTES && kept.ends_with("last"));
        assert_eq!(tail(b"caf\xc3"), "caf\u{fffd}", "bytes that are not text are said so");
        assert_eq!(tail(b""), "");
    }
}
