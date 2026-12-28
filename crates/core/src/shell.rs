//! The shell hooks and setup commands run in (decisions.md §11 "A command can be several lines"):
//! macOS's own zsh, whatever your login shell is, so a board means the same on every Mac; stopping
//! at its first failed command and saying the line it was; given the environment your login shell
//! sets, so it finds your programs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The shell every hook runs in: on every Mac (macOS's own, its default login shell), with
/// errexit and pipefail, and a trap on a failure whose `LINENO` is the line as written, inside a
/// loop too (macOS's bash, 3.2, says the loop's first line).
pub const ZSH: &str = "/bin/zsh";

/// What it is given before a script: none of your zsh files (your environment is given whole, and
/// your options would change what a board's hook means), a failed command stops it, and a
/// pipeline fails when any of its commands does.
pub const ARGS: [&str; 5] = ["-f", "-e", "-o", "pipefail", "-c"];

/// The environment a hook is given: your login shell's, each variable as it set it.
pub type Env = Vec<(OsString, OsString)>;

/// `cmd` as its shell is given it: first a trap that writes the line a failed command stopped it
/// at to `told`, the line of the script's own top level (a function's call, a subshell's first
/// line), on `cmd`'s first line, so its lines are numbered as written and its shell's own errors
/// (`zsh:2: command not found`) say the same lines. Only errexit's stops: one it was told to go on
/// past (`set +e`) is not where it stopped. A file it cannot name in the trap gets none.
pub fn script(cmd: &str, told: &Path) -> String {
    let path = told.to_string_lossy();
    if path.contains(['"', '$', '`', '\\', '\n', '\'']) {
        return cmd.to_string();
    }
    let line = "${${funcfiletrace[-1]:-:$LINENO}##*:}";
    format!("trap '[[ -o errexit ]] && print -r -- {line} >| \"{path}\"' ZERR; {cmd}")
}

/// `cmd` run by `shell` with `ARGS`, the line it stops at told to `told`: given `login`, your
/// login shell's environment (`login_env`), alone, else oyez's own.
pub fn command(shell: &Path, login: Option<&Env>, cmd: &str, told: &Told) -> Command {
    let mut command = Command::new(shell);
    command.args(ARGS).arg(script(cmd, &told.0));
    if let Some(login) = login {
        command.env_clear().envs(login.iter().map(|(name, value)| (name, value)));
    }
    command
}

/// `cmd` run by `shell` as `command` makes it, given what `given` sets, with your `login` shell's
/// environment: what it is given goes through that shell first, as when commands ran in it
/// (`login_env`), and it never runs without it; why not, when your shell would not say it. With
/// no login shell, oyez's own environment and what `given` sets. And what your shell printed as
/// it started, to show before the command's own output, as when the command ran in it.
pub fn command_with(shell: &Path, login: Option<&Path>, cmd: &str, told: &Told, given: impl Fn(&mut Command)) -> Made {
    let Some(login) = login else {
        let mut made = command(shell, None, cmd, told);
        given(&mut made);
        return Made { command: Ok(made), said: Vec::new() };
    };
    let Asked { env, said } = login_env(login, &given);
    Made { command: env.map(|env| command(shell, Some(&env), cmd, told)), said }
}

/// A command made by `command_with`, or why it could not be; and what your login shell printed.
pub struct Made {
    pub command: Result<Command, String>,
    pub said: Vec<u8>,
}

/// Where a script's trap writes the line it stopped at: a file of its own in the temp folder,
/// taken away once dropped.
pub struct Told(PathBuf);

impl Told {
    pub fn new() -> Told {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("oyez-stopped-at-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let told = Told(std::env::temp_dir().join(name));
        // One a run before this one's process left there says nothing of this run.
        let _ = std::fs::remove_file(&told.0);
        told
    }

    /// The line the script stopped at, once it ended: `None` when no failed command stopped it
    /// (it passed, or ended itself: `exit 1`).
    pub fn line(&self) -> Option<usize> {
        std::fs::read_to_string(&self.0).ok()?.trim().parse().ok().filter(|line| *line > 0)
    }
}

impl Default for Told {
    fn default() -> Told {
        Told::new()
    }
}

impl Drop for Told {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `said` as a terminal is written to: each line ended `\r\n`, as a hook's own output reaches
/// its pane (its terminal adds the `\r`; a pipe does not).
pub fn as_a_terminal_shows(said: &[u8]) -> Vec<u8> {
    let mut shown = Vec::with_capacity(said.len() + said.len() / 16);
    for (at, byte) in said.iter().enumerate() {
        if *byte == b'\n' && (at == 0 || said[at - 1] != b'\r') {
            shown.push(b'\r');
        }
        shown.push(*byte);
    }
    shown
}

/// What a login shell is asked, and what starts its answer: anything it prints first (a
/// greeting in `.zprofile`) is before the mark. Programs by their path and nothing quoted, so any
/// shell reads it (zsh, bash, fish).
const ENV_MARK: &str = "__OYEZ_ENV__";

/// The longest a login shell may take to say its environment.
pub const LOGIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The most kept of what a login shell prints as it starts: its last bytes.
const SAID_BYTES: usize = 16 * 1024;

/// A login shell asked its environment: it, or why not; and what it printed on its errors as it
/// started (a line of `.zprofile` that failed), its last `SAID_BYTES`.
pub struct Asked {
    pub env: Result<Env, String>,
    pub said: Vec<u8>,
}

/// Your login shell's environment (`shell -l`, your login files read, as a command once ran in
/// it), started with what `given` sets: what a hook is handed goes through it as it did when the
/// hook ran in it (its `PATH` kept, your folders put before it). Why not, when it would not say.
/// Runs your shell, with no terminal: off the UI thread.
pub fn login_env(shell: &Path, given: impl FnOnce(&mut Command)) -> Asked {
    let named = crate::words::named(shell);
    let mut login = Command::new(shell);
    login.args(["-l", "-c", &format!("/usr/bin/printf {ENV_MARK}; /usr/bin/env -0")]);
    given(&mut login);
    crate::process::detach(&mut login);
    let output = match crate::process::output_within(login, LOGIN_TIMEOUT) {
        Ok(Some(output)) => output,
        Ok(None) => {
            let why = say!("{named} did not say its environment within {} seconds", LOGIN_TIMEOUT.as_secs());
            return Asked { env: Err(why), said: Vec::new() };
        }
        Err(e) => {
            let why = say!("{named} would not start: {}", crate::words::disk(&e));
            return Asked { env: Err(why), said: Vec::new() };
        }
    };
    let said = output.stderr[output.stderr.len().saturating_sub(SAID_BYTES)..].to_vec();
    let env = read_env(&output.stdout).ok_or_else(|| say!("{named} did not say its environment"));
    Asked { env, said }
}

/// The environment `env -0` printed after `ENV_MARK`, each variable ended by a NUL: what follows
/// the last (a `.zlogout`'s words) is none. Where the shell was, and how deep, are the hook's
/// shell's own to set.
pub fn read_env(output: &[u8]) -> Option<Env> {
    use std::os::unix::ffi::OsStrExt;
    let mark = ENV_MARK.as_bytes();
    let start = output.windows(mark.len()).rposition(|window| window == mark)? + mark.len();
    let said = &output[start..];
    let ended = said.iter().rposition(|byte| *byte == 0).map_or(&said[..0], |end| &said[..end]);
    let env = ended
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let at = entry.iter().position(|byte| *byte == b'=').filter(|at| *at > 0)?;
            let (name, value) = (&entry[..at], &entry[at + 1..]);
            let shell_s = [&b"PWD"[..], b"OLDPWD", b"SHLVL", b"_"].contains(&name);
            (!shell_s).then(|| (std::ffi::OsStr::from_bytes(name).into(), std::ffi::OsStr::from_bytes(value).into()))
        })
        .collect();
    Some(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trap_is_set_on_the_script_s_first_line() {
        let script = script("false\necho two\n", Path::new("/tmp/t/at"));
        let lines: Vec<&str> = script.lines().collect();
        assert_eq!(lines.len(), 2, "its lines as written: {script}");
        assert!(lines[0].starts_with("trap '") && lines[0].ends_with("' ZERR; false"), "{script}");
        assert!(lines[0].contains(">| \"/tmp/t/at\""), "{script}");
        assert_eq!(lines[1], "echo two");
        let odd = Path::new("/tmp/it's/at");
        assert_eq!(super::script("false", odd), "false", "a file it cannot name: no trap, the script as written");
    }

    #[test]
    fn what_a_login_shell_printed_reads_as_a_terminal_shows_it() {
        assert_eq!(as_a_terminal_shows(b"one\ntwo\r\n\n"), b"one\r\ntwo\r\n\r\n");
        assert_eq!(as_a_terminal_shows(b""), b"");
    }

    #[test]
    fn a_login_shell_s_environment_is_read_after_its_mark() {
        let said = b"Welcome back!\n__OYEZ_ENV__PATH=/opt/homebrew/bin:/usr/bin\0EMPTY=\0PWD=/somewhere\0SHLVL=2\0_=/usr/bin/env\0A=b=c\0bye\n";
        let env = read_env(said).unwrap();
        let env: Vec<(&str, &str)> = env.iter().map(|(n, v)| (n.to_str().unwrap(), v.to_str().unwrap())).collect();
        assert_eq!(env, [("PATH", "/opt/homebrew/bin:/usr/bin"), ("EMPTY", ""), ("A", "b=c")]);
        assert_eq!(read_env(b"no mark"), None);
        assert_eq!(read_env(b"__OYEZ_ENV__"), Some(Vec::new()));
    }
}
