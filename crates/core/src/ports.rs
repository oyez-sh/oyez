//! Every task's own ports (decisions.md §5): a block of `BLOCK` ports, `OYEZ_PORT` its first, free
//! on this Mac when given and kept for the task after, so a callback or a bookmark registered on it
//! keeps working. This Mac's (`ports.json` in oyez's folder), never a vault's or a task file's: a
//! port is the Mac's, whatever vault its task is in.

use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::state::StateFileError;
use crate::task::TaskId;

/// The variable a task's panes, hooks and setup commands are given it in.
pub const NAME: &str = "OYEZ_PORT";

/// Where blocks are given from: past what dev tools take by default (3000, 5173, 8080, 5432),
/// and below macOS's own range for outgoing connections (49152 on), so nothing takes one by chance.
pub const FIRST: u16 = 41000;
pub const LAST: u16 = 48999;

/// A task's ports: `OYEZ_PORT` and the nine after it.
pub const BLOCK: u16 = 10;

/// The version this oyez writes, and the newest it reads.
pub const SCHEMA: i64 = 1;

/// A task's block: the vault it is in, the task, and its first port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub vault: PathBuf,
    pub task: String,
    pub port: u16,
}

/// The blocks given on this Mac, in the order they were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ports {
    held: Vec<Held>,
}

impl Ports {
    /// `task`'s block in `vault`, when it has one.
    pub fn of(&self, vault: &Path, task: &TaskId) -> Option<u16> {
        let task = task.to_string();
        self.held.iter().find(|held| held.vault == vault && held.task == task).map(|held| held.port)
    }

    /// `task`'s block: the one it holds, else the first from `FIRST` no other task holds and none of
    /// whose ports is `in_use`. `None` when every block is.
    pub fn give(&mut self, vault: &Path, task: &TaskId, in_use: impl Fn(u16) -> bool) -> Option<u16> {
        if let Some(port) = self.of(vault, task) {
            return Some(port);
        }
        // Blocks overlap when their first ports are nearer than a block: one written by hand
        // anywhere still takes its ten.
        let held = |start: u16| self.held.iter().any(|held| held.port.abs_diff(start) < BLOCK);
        let port = (FIRST..=LAST - (BLOCK - 1))
            .step_by(BLOCK.into())
            .find(|&start| !held(start) && !(start..start + BLOCK).any(&in_use))?;
        self.held.push(Held { vault: vault.to_path_buf(), task: task.to_string(), port });
        Some(port)
    }

    /// Gives back the blocks of `vault`'s tasks that `keep` does not: whether any went.
    pub fn give_back(&mut self, vault: &Path, keep: impl Fn(&str) -> bool) -> bool {
        let before = self.held.len();
        self.held.retain(|held| held.vault != vault || keep(&held.task));
        self.held.len() != before
    }
}

pub fn to_json(ports: &Ports) -> Json {
    let held = ports.held.iter().map(|held| {
        Json::object([
            ("vault", Json::str(held.vault.to_string_lossy())),
            ("task", Json::str(&held.task)),
            ("port", Json::Int(held.port.into())),
        ])
    });
    Json::object([("schema", Json::Int(SCHEMA)), ("tasks", Json::Array(held.collect()))])
}

/// The blocks read back; an entry this version cannot read is left out.
pub fn from_json(json: &Json) -> Result<Ports, StateFileError> {
    let schema = json
        .get("schema")
        .and_then(Json::as_i64)
        .ok_or_else(|| StateFileError::Invalid(say!("not this Mac's ports: no schema version")))?;
    if schema > SCHEMA {
        return Err(StateFileError::Newer(schema));
    }
    let held = |entry: &Json| {
        let port = u16::try_from(entry.get("port")?.as_i64()?).ok()?;
        Some(Held {
            vault: entry.get("vault")?.as_str()?.into(),
            task: entry.get("task")?.as_str()?.to_string(),
            port: Some(port).filter(|port| (FIRST..=LAST).contains(port))?,
        })
    };
    let entries = json.get("tasks").and_then(Json::as_array).unwrap_or_default();
    Ok(Ports { held: entries.iter().filter_map(held).collect() })
}

/// This Mac's blocks, from `file`; none when it has none yet.
pub fn load(file: &Path) -> Result<Ports, StateFileError> {
    match std::fs::read_to_string(file) {
        Ok(text) => from_json(&Json::parse(&text).map_err(StateFileError::Json)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ports::default()),
        Err(e) => Err(StateFileError::Io(e)),
    }
}

/// Reads the blocks in `file`, changes them and writes them back when they changed, holding a lock
/// beside it (`.ports.json.lock`) all the while: the app and `oyez setup` giving blocks at once
/// never give one twice. A file garbled starts fresh; a newer oyez's is left alone.
fn change<T>(file: &Path, change: impl FnOnce(&mut Ports) -> T) -> Result<T, StateFileError> {
    let _held = crate::fs::lock_beside(file).map_err(StateFileError::Io)?;
    let mut ports = crate::state::fresh_if_garbled(load(file))?;
    let before = ports.clone();
    let changed = change(&mut ports);
    if ports != before {
        crate::fs::write_atomic(file, format!("{}\n", to_json(&ports)).as_bytes()).map_err(StateFileError::Io)?;
    }
    Ok(changed)
}

/// `task`'s block in `vault`, given now when it has none (`in_use` probing each port), or why it
/// has none, to say. The disk and a few sockets: off the UI thread.
pub fn of_task(file: &Path, vault: &Path, task: &TaskId) -> Result<u16, String> {
    match change(file, |ports| ports.give(vault, task, in_use)) {
        Ok(Some(port)) => Ok(port),
        Ok(None) => {
            Err(say!("This task has no ports of its own: all from {FIRST} to {LAST} are other tasks' or in use."))
        }
        Err(e) => Err(say!("This task has no ports of its own, as oyez's ports.json could not be read: {e}.")),
    }
}

/// Gives back the blocks of `vault`'s tasks that `keep` does not. Off the UI thread.
pub fn give_back(file: &Path, vault: &Path, keep: impl Fn(&str) -> bool) -> Result<(), StateFileError> {
    if !file.exists() {
        return Ok(());
    }
    change(file, |ports| ports.give_back(vault, keep)).map(|_| ())
}

/// Whether something on this Mac listens on `port`: a socket bound to it on either loopback or
/// every address, IPv4 or IPv6, is in the way of binding the same. Binding, not connecting, so a
/// server there never sees a stray connection, and one closed a moment ago (its port lingering)
/// counts as free.
pub fn in_use(port: u16) -> bool {
    use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
    let addresses = [
        Ipv4Addr::LOCALHOST.into(),
        Ipv4Addr::UNSPECIFIED.into(),
        Ipv6Addr::LOCALHOST.into(),
        Ipv6Addr::UNSPECIFIED.into(),
    ];
    addresses.into_iter().any(|address: std::net::IpAddr| {
        // A Mac with no IPv6 says so otherwise: only a port taken counts.
        matches!(TcpListener::bind((address, port)), Err(e) if e.kind() == std::io::ErrorKind::AddrInUse)
    })
}

/// A program listening on one of a task's ports, as `lsof` tells it: its process, its name, the
/// port, and the folder it runs in when `lsof` could say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    pub command: String,
    pub port: u16,
    pub cwd: Option<PathBuf>,
}

/// The programs `lsof -nP -iTCP:<first>-<last> -sTCP:LISTEN -Fpcn` says listen there: a process
/// (`p`) and its name (`c`), then each socket of it (`n*:41230`, `n[::1]:41230`).
pub fn listening(said: &str) -> Vec<Holder> {
    let mut holders: Vec<Holder> = Vec::new();
    let (mut pid, mut command) = (None, String::new());
    for line in said.lines() {
        match line.split_at_checked(1) {
            Some(("p", number)) => (pid, command) = (number.parse().ok(), String::new()),
            Some(("c", name)) => command = name.to_string(),
            Some(("n", socket)) => {
                let port = socket.rsplit_once(':').and_then(|(_, port)| port.parse().ok());
                if let (Some(pid), Some(port)) = (pid, port)
                    && !holders.iter().any(|held| held.pid == pid && held.port == port)
                {
                    holders.push(Holder { pid, command: command.clone(), port, cwd: None });
                }
            }
            _ => {}
        }
    }
    holders
}

/// Each process's folder, as `lsof -a -p <pids> -d cwd -Fpn` says it.
pub fn folders(said: &str) -> Vec<(u32, PathBuf)> {
    let mut folders = Vec::new();
    let mut pid = None;
    for line in said.lines() {
        match line.split_at_checked(1) {
            Some(("p", number)) => pid = number.parse().ok(),
            Some(("n", folder)) => folders.extend(pid.take().map(|pid| (pid, PathBuf::from(folder)))),
            _ => {}
        }
    }
    folders
}

/// What of a task's block something outside the task holds, as the status bar says it once its
/// space opens: the first of `in_use` (its ports something listens on) held by a program whose
/// folder is not inside `task_folder`, by its name when `holders` tells it. A program of the task
/// (its folder inside the task's, a server left running) is the task's own: nothing to say.
pub fn taken_words(in_use: &[u16], holders: &[Holder], task_folder: &Path) -> Option<String> {
    let own = |holder: &Holder| holder.cwd.as_deref().is_some_and(|cwd| cwd.starts_with(task_folder));
    let port = *in_use.iter().find(|&&port| !holders.iter().any(|holder| holder.port == port && own(holder)))?;
    Some(match holders.iter().find(|holder| holder.port == port) {
        Some(holder) => say!("{port} is in use by {}, outside this task", holder.command),
        None => say!("{port} is in use by a program outside this task"),
    })
}

/// The longest `lsof` is given to say who holds a port: it reads every process's files.
const LSOF_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// What `lsof` says, given `args`; nothing when it would not say.
fn lsof(args: &[&str]) -> String {
    let mut command = std::process::Command::new("/usr/sbin/lsof");
    command.args(args);
    match crate::process::output_within(command, LSOF_TIMEOUT) {
        Ok(Some(output)) => String::from_utf8_lossy(&output.stdout).into_owned(),
        _ => String::new(),
    }
}

/// What the status bar says as a task's space opens when something outside the task listens on
/// its block from `port` (`taken_words`), `task_folder` its folder. Nearly always nothing, said
/// by binding alone; `lsof` runs only when a port is in use. Sockets and processes: off the UI
/// thread.
pub fn taken(port: u16, task_folder: &Path) -> Option<String> {
    let in_use: Vec<u16> = (port..port.saturating_add(BLOCK)).filter(|&port| in_use(port)).collect();
    if in_use.is_empty() {
        return None;
    }
    let block = format!("-iTCP:{port}-{}", port.saturating_add(BLOCK - 1));
    let mut holders = listening(&lsof(&["-nP", &block, "-sTCP:LISTEN", "-Fpcn"]));
    let pids: Vec<String> = holders.iter().map(|holder| holder.pid.to_string()).collect();
    if !pids.is_empty() {
        let cwds = folders(&lsof(&["-a", "-nP", "-p", &pids.join(","), "-d", "cwd", "-Fpn"]));
        for holder in &mut holders {
            holder.cwd = cwds.iter().find(|(pid, _)| *pid == holder.pid).map(|(_, cwd)| cwd.clone());
        }
    }
    // The folder as lsof says folders: its links followed (`~/oyez` may be one).
    let folder = task_folder.canonicalize().unwrap_or_else(|_| task_folder.to_path_buf());
    taken_words(&in_use, &holders, &folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str) -> TaskId {
        TaskId::parse(id).unwrap()
    }

    const VAULT: &str = "/v";

    fn vault() -> &'static Path {
        Path::new(VAULT)
    }

    #[test]
    fn a_task_s_block_is_free_of_other_tasks_blocks_and_of_ports_in_use() {
        let mut ports = Ports::default();
        assert_eq!(ports.give(vault(), &task("a"), |_| false), Some(FIRST));
        assert_eq!(ports.give(Path::new("/other"), &task("a"), |_| false), Some(FIRST + BLOCK), "another vault's");
        // Something listens on 41023: the block holding it is skipped.
        assert_eq!(ports.give(vault(), &task("b"), |port| port == FIRST + 2 * BLOCK + 3), Some(FIRST + 3 * BLOCK));
        assert_eq!(ports.of(vault(), &task("b")), Some(FIRST + 3 * BLOCK));
        assert_eq!(ports.of(vault(), &task("c")), None);
    }

    #[test]
    fn a_task_keeps_its_block_even_once_something_listens_on_it() {
        let mut ports = Ports::default();
        let given = ports.give(vault(), &task("a"), |_| false);
        assert_eq!(ports.give(vault(), &task("a"), |_| true), given, "kept, never moved");
    }

    #[test]
    fn a_block_written_by_hand_off_the_grid_is_still_no_other_task_s() {
        let mut ports = Ports { held: vec![Held { vault: vault().into(), task: "a".into(), port: FIRST + 5 }] };
        assert_eq!(ports.give(vault(), &task("b"), |_| false), Some(FIRST + 2 * BLOCK), "41005 to 41014 are a's");
    }

    #[test]
    fn with_every_block_held_a_task_gets_none() {
        let mut ports = Ports::default();
        assert_eq!(ports.give(vault(), &task("a"), |_| true), None);
        assert_eq!(ports.of(vault(), &task("a")), None, "nothing held");
    }

    #[test]
    fn a_block_given_back_is_another_task_s_to_take() {
        let mut ports = Ports::default();
        ports.give(vault(), &task("a"), |_| false);
        ports.give(vault(), &task("b"), |_| false);
        ports.give(Path::new("/other"), &task("a"), |_| false);
        assert!(ports.give_back(vault(), |task| task == "b"));
        assert_eq!(ports.of(vault(), &task("a")), None);
        assert_eq!(ports.of(Path::new("/other"), &task("a")), Some(FIRST + 2 * BLOCK), "another vault's stays");
        assert_eq!(ports.give(vault(), &task("c"), |_| false), Some(FIRST));
        assert!(!ports.give_back(vault(), |_| true), "none went");
    }

    #[test]
    fn blocks_round_trip_and_a_newer_oyez_s_are_left_alone() {
        let mut ports = Ports::default();
        ports.give(vault(), &task("fix-auth"), |_| false);
        ports.give(vault(), &task("core/README"), |_| false);
        let text = to_json(&ports).to_string();
        assert_eq!(
            text,
            r#"{"schema":1,"tasks":[{"vault":"/v","task":"fix-auth","port":41000},{"vault":"/v","task":"core/README","port":41010}]}"#
        );
        assert_eq!(from_json(&Json::parse(&text).unwrap()).unwrap(), ports);
        let odd = r#"{"schema":1,"tasks":[{"vault":"/v","task":"a","port":70000},{"task":"b","port":41000},{"vault":"/v","task":"c","port":41020}]}"#;
        let read = from_json(&Json::parse(odd).unwrap()).unwrap();
        assert_eq!(read.held, [Held { vault: vault().into(), task: "c".into(), port: 41020 }], "what reads, read");
        let newer = Json::parse(r#"{"schema":2,"tasks":[]}"#).unwrap();
        assert!(matches!(from_json(&newer), Err(StateFileError::Newer(2))));
        let foreign = Json::parse(r#"{"tasks":[]}"#).unwrap();
        assert!(matches!(from_json(&foreign), Err(StateFileError::Invalid(_))), "not oyez's");
    }

    #[test]
    fn lsof_says_what_listens_and_where_it_runs() {
        let said = "p1128\ncnode\nf21\nn[::1]:41231\nf22\nn127.0.0.1:41231\np77843\ncpostgres\nf33\nn*:41232\n";
        let holder = |pid, command: &str, port| Holder { pid, command: command.into(), port, cwd: None };
        assert_eq!(
            listening(said),
            [holder(1128, "node", 41231), holder(77843, "postgres", 41232)],
            "a port once each"
        );
        let cwds = "p1128\nfcwd\nn/Users/me/oyez/work/web/fix-auth/api\np77843\nfcwd\nn/\n";
        assert_eq!(
            folders(cwds),
            [(1128, PathBuf::from("/Users/me/oyez/work/web/fix-auth/api")), (77843, PathBuf::from("/"))]
        );
        assert!(listening("").is_empty() && folders("garbage\n").is_empty());
    }

    #[test]
    fn only_a_program_outside_the_task_is_said_to_take_its_port() {
        let folder = Path::new("/w/web/fix-auth");
        let holder =
            |port, cwd: Option<&str>| Holder { pid: 7, command: "node".into(), port, cwd: cwd.map(PathBuf::from) };
        let own = holder(41230, Some("/w/web/fix-auth/api"));
        assert_eq!(taken_words(&[41230], std::slice::from_ref(&own), folder), None, "a server the task left running");
        let beside = holder(41231, Some("/w/web/fix-auth-2"));
        assert_eq!(
            taken_words(&[41230, 41231], &[own, beside], folder).as_deref(),
            Some("41231 is in use by node, outside this task")
        );
        assert_eq!(
            taken_words(&[41232], &[], folder).as_deref(),
            Some("41232 is in use by a program outside this task"),
            "what holds it not told"
        );
        assert_eq!(
            taken_words(&[41233], &[holder(41233, None)], folder).as_deref(),
            Some("41233 is in use by node, outside this task"),
            "its folder not told: not the task's"
        );
        assert_eq!(taken_words(&[], &[], folder), None);
    }
}
