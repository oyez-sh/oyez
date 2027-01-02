//! The hooks runner on real processes, in the shell every hook runs in (`shell::ZSH`), given
//! oyez's own environment where your login shell's would be.

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::TempDir;
use oyez_core::hooks::{Outcome, Place, Runner, Step, Watch, run_all, run_watched, steps};

fn runner(timeout: Duration) -> Runner {
    Runner {
        shell: oyez_core::shell::ZSH.into(),
        login: None,
        env: vec![("TASK_ID".into(), "fix-auth".into())],
        timeout,
    }
}

fn here(dir: &TempDir) -> Vec<Place> {
    vec![Place { dir: dir.0.clone(), repo: None }]
}

fn hooks(commands: &[&str]) -> Vec<oyez_core::board::Hook> {
    commands.iter().map(|c| oyez_core::board::Hook { name: None, cmd: c.to_string(), ..Default::default() }).collect()
}

#[test]
fn hooks_run_in_order_with_the_task_s_environment_and_their_tail_kept() {
    let dir = TempDir::new();
    let mut told = Vec::new();
    let ran = run_all(
        steps(&hooks(&["echo one", "echo \"task $TASK_ID\""]), &here(&dir)),
        &runner(Duration::from_secs(10)),
        |ran| told.push(ran.step.command.clone()),
    );
    assert_eq!(ran.iter().map(|r| r.outcome.clone()).collect::<Vec<_>>(), [Outcome::Ok, Outcome::Ok]);
    assert_eq!((ran[0].tail.as_str(), ran[1].tail.as_str()), ("one", "task fix-auth"));
    assert_eq!(told, ["echo one", "echo \"task $TASK_ID\""], "told as each ends");
}

#[test]
fn a_hook_writes_to_a_terminal_its_output_watched_as_it_comes_its_tail_plain() {
    use std::sync::{Arc, Mutex};
    let dir = TempDir::new();
    let seen = Arc::new(Mutex::new(Vec::<u8>::new()));
    let watch = Watch {
        columns: 123,
        out: Arc::new({
            let seen = seen.clone();
            move |bytes: &[u8]| seen.lock().unwrap().extend_from_slice(bytes)
        }),
    };
    let step = steps(
        &hooks(&["test -t 1 && echo tty; tput cols; printf '\\033[32mok\\033[0m\\n'; printf 'one\\rtwo\\n' >&2"]),
        &here(&dir),
    );
    let ran = run_watched(step[0].clone(), &runner(Duration::from_secs(10)), Some(&watch));
    assert_eq!(ran.outcome, Outcome::Ok);
    let seen = String::from_utf8(seen.lock().unwrap().clone()).unwrap();
    assert_eq!(seen, "tty\r\n123\r\n\x1b[32mok\x1b[0m\r\none\rtwo\r\n", "as a terminal shows it, colours kept");
    assert_eq!(ran.tail, "tty\n123\nok\ntwo", "its tail as text: what results and agents read");
}

#[test]
fn the_first_failure_stops_the_rest() {
    let dir = TempDir::new();
    let ran = run_all(
        steps(&hooks(&["echo a", "echo broke >&2; exit 3", "touch never"]), &here(&dir)),
        &runner(Duration::from_secs(10)),
        |_| {},
    );
    let outcomes: Vec<Outcome> = ran.iter().map(|r| r.outcome.clone()).collect();
    assert_eq!(outcomes, [Outcome::Ok, Outcome::Failed(Some(3)), Outcome::NotRun]);
    assert_eq!(ran[1].tail, "broke", "its error output too");
    assert!(!dir.0.join("never").exists());
}

#[test]
fn a_command_of_several_lines_runs_as_one_script() {
    let dir = TempDir::new();
    let board = "hooks:\n  on_status:\n    done:\n      - |\n        n=0\n        for i in 1 2 3; do\n          n=$((n + i))\n        done\n        echo \"$n\"\n        exit 4\n      - touch never\n";
    let config = oyez_core::board::BoardConfig::from_raw(board).unwrap();
    let done = oyez_core::hooks::hooks_for(&config, None, "done");
    let ran = run_all(steps(&done, &here(&dir)), &runner(Duration::from_secs(10)), |_| {});
    assert_eq!((ran[0].outcome.clone(), ran[0].tail.as_str()), (Outcome::Failed(Some(4)), "6"), "its variables shared");
    assert_eq!(ran[1].outcome, Outcome::NotRun);
}

#[test]
fn a_hook_that_hangs_is_stopped_with_all_it_started() {
    let dir = TempDir::new();
    let pid = dir.0.join("pid");
    let hang = format!("sleep 30 & echo $! > '{}'; wait", pid.display());
    let started = Instant::now();
    let ran = run_all(steps(&hooks(&[&hang, "touch after"]), &here(&dir)), &runner(Duration::from_millis(500)), |_| {});
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert_eq!((ran[0].outcome.clone(), ran[1].outcome.clone()), (Outcome::TimedOut, Outcome::NotRun));
    let sleeper: i32 = fs::read_to_string(&pid).unwrap().trim().parse().unwrap();
    // SAFETY: a signal 0 only asks whether the process is there.
    let alive = (0..50).all(|_| {
        std::thread::sleep(Duration::from_millis(20));
        unsafe { libc_kill(sleeper, 0) == 0 }
    });
    assert!(!alive, "the job it started went with it");
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, signal: i32) -> i32;
}

#[test]
fn several_repos_each_run_every_hook_in_their_own_worktree() {
    let dir = TempDir::new();
    let (api, web) = (dir.0.join("api"), dir.0.join("web"));
    fs::create_dir_all(&api).unwrap();
    fs::create_dir_all(&web).unwrap();
    let places = vec![
        Place { dir: api.clone(), repo: Some("api".into()) },
        Place { dir: web.clone(), repo: Some("web".into()) },
    ];
    let ran = run_all(steps(&hooks(&["pwd", "echo $REPO"]), &places), &runner(Duration::from_secs(10)), |_| {});
    let tails: Vec<String> = ran.iter().map(|r| r.tail.clone()).collect();
    let real = |path: &PathBuf| path.canonicalize().unwrap().display().to_string();
    assert_eq!(tails, [real(&api), real(&web), "api".into(), "web".into()]);
}

#[test]
fn a_hook_whose_place_is_gone_says_it_could_not_start() {
    let missing = vec![Place { dir: "/nowhere/at/all".into(), repo: Some("api".into()) }];
    let ran = run_all(steps(&hooks(&["true", "true"]), &missing), &runner(Duration::from_secs(10)), |_| {});
    assert!(
        matches!(&ran[0].outcome, Outcome::NotStarted(why) if why == "the all folder it runs in is not there"),
        "{:?}",
        ran[0].outcome
    );
    assert_eq!(ran[1].outcome, Outcome::NotRun);
    let _ = Step { command: String::new(), name: None, place: missing[0].clone() };
}

/// This Mac, all of it in `dir`: its task folders, its clones (none), oyez's own environment for
/// hooks, and its default hooks.
fn machine(dir: &TempDir) -> oyez_core::machine::Machine {
    oyez_core::machine::Machine {
        work: dir.0.join("work"),
        clones: dir.0.join("repos.json"),
        login_shell: None,
        hook_defaults: dir.0.join("hooks.yml"),
        ports: dir.0.join("ports.json"),
        found_in: None,
    }
}

fn run(column: &str, config: &str) -> oyez_core::hooks::Run {
    oyez_core::hooks::Run {
        board: "b".into(),
        task: oyez_core::task::TaskId::parse("fix-auth").unwrap(),
        status: column.into(),
        config: oyez_core::board::BoardConfig::from_raw(config).unwrap(),
        repos: Vec::new(),
        tags: Vec::new(),
    }
}

#[test]
fn a_column_s_hooks_are_prepared_in_the_task_s_folder_then_run_one_by_one() {
    use oyez_core::hooks::prepare;
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let config = "columns: [todo, doing, done]\nhooks:\n  on_status:\n    doing: [\"pwd > $OYEZ_VAULT/ran-in; echo $TASK_ID $BOARD $OYEZ_PORT >> $OYEZ_VAULT/ran-in\"]\n    done:\n      - name: tests\n        cmd: touch $OYEZ_VAULT/first\n      - touch $OYEZ_VAULT/second\n      - exit 4\n";
    let doing = prepare(&vault, &machine(&dir), &run("doing", config));
    assert_eq!((doing.hooks.len(), &doing.trouble), (1, &None));
    let ran = doing.run_hook(0);
    assert!(ran.iter().all(|ran| ran.outcome == Outcome::Ok), "{ran:?}");
    let written = fs::read_to_string(vault.join("ran-in")).unwrap();
    let folder = dir.0.join("work/b/fix-auth").canonicalize().unwrap();
    let port = oyez_core::ports::load(&machine(&dir).ports).unwrap().of(&vault, &run("doing", config).task);
    let port = port.expect("the task holds its ports once a hook runs");
    assert_eq!(
        written,
        format!("{}\nfix-auth b {port}\n", folder.display()),
        "in its folder, made, with its environment"
    );
    let done = prepare(&vault, &machine(&dir), &run("done", config));
    let titles: Vec<String> = done.hooks.iter().map(|hook| hook.title()).collect();
    assert_eq!(titles, ["tests", "touch $OYEZ_VAULT/second", "exit 4"]);
    assert_eq!(done.run_hook(0).len(), 1);
    assert!(vault.join("first").exists() && !vault.join("second").exists(), "only the hook asked for runs");
    assert_eq!(done.run_hook(2)[0].outcome, Outcome::Failed(Some(4)));
    // This Mac's defaults, for a column the board says nothing of.
    fs::write(dir.0.join("hooks.yml"), "hooks:\n  on_status:\n    todo: [\"touch $OYEZ_VAULT/default-ran\"]\n")
        .unwrap();
    let todo = prepare(&vault, &machine(&dir), &run("todo", config));
    assert!(todo.run_hook(0).iter().all(|ran| ran.outcome == Outcome::Ok));
    assert!(vault.join("default-ran").exists());
    // Unreadable defaults: said, and the board's own still run.
    fs::write(dir.0.join("hooks.yml"), "hooks: [").unwrap();
    let said = prepare(&vault, &machine(&dir), &run("doing", config));
    assert!(said.trouble.is_some_and(|why| why.words.contains("default hooks")) && said.hooks.len() == 1);
}

#[test]
fn a_hook_run_is_handed_what_is_its_own_alone() {
    use oyez_core::hooks::prepare;
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    // What runs hooks may itself be in a pane or a hook (`oyez task move`, `cargo run` in oyez):
    // its pane's secret and number are never a hook's, nor its `REPO` one run in no repo's copy.
    // SAFETY: std's `set_var` and `Command::spawn` take the same lock, and nothing in this test
    // binary reads the environment from C.
    unsafe {
        std::env::set_var("OYEZ_SECRET", "the-pane-s");
        std::env::set_var("OYEZ_PANE", "7");
        std::env::set_var("REPO", "the-caller-s");
    }
    let config = "columns: [todo, done]\nhooks:\n  on_status:\n    done: [\"echo \\\"[$OYEZ_SECRET|$OYEZ_PANE|$REPO]\\\" >> $OYEZ_VAULT/said\"]\n";
    let done = prepare(&vault, &machine(&dir), &run("done", config));
    let handed = [("OYEZ_SECRET".to_string(), "its-own".to_string())];
    assert!(done.run_hook_with(0, &handed, None).iter().all(|ran| ran.outcome == Outcome::Ok));
    assert!(done.run_hook(0).iter().all(|ran| ran.outcome == Outcome::Ok));
    assert_eq!(fs::read_to_string(vault.join("said")).unwrap(), "[its-own||]\n[||]\n", "the next run is not handed it");
}

#[test]
fn a_watched_hook_is_written_as_its_pane_shows_it_headed_and_ended() {
    use oyez_core::histories::plain;
    use oyez_core::hooks::prepare;
    use std::sync::{Arc, Mutex};
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let config = "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n      - name: check\n        cmd: echo checked\n      - name: push\n        cmd: |\n          echo refused >&2\n          false\n          echo pushed\n";
    let done = prepare(&vault, &machine(&dir), &run("done", config));
    let seen = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = {
        let seen = seen.clone();
        Arc::new(move |bytes: &[u8]| seen.lock().unwrap().extend_from_slice(bytes))
    };
    let watch = Watch { columns: 80, out };
    assert!(done.run_hook_with(0, &[], Some(&watch)).iter().all(|ran| ran.outcome == Outcome::Ok));
    assert_eq!(done.run_hook_with(1, &[], Some(&watch))[0].outcome, Outcome::Failed(Some(1)));
    let shown = plain(&String::from_utf8(seen.lock().unwrap().clone()).unwrap());
    // Each end without its time, which varies.
    fn untimed(line: &str) -> &str {
        match line.starts_with("\u{258d} \u{2713}") || line.starts_with("\u{258d} \u{d7}") {
            true => line.rsplit_once(" \u{b7} ").map_or(line, |(said, _)| said),
            false => line,
        }
    }
    let ends: Vec<&str> = shown.lines().map(untimed).collect();
    assert_eq!(
        ends,
        [
            "\u{258d} 1 of 2 \u{b7} check",
            "\u{258d} echo checked",
            "checked",
            "\u{258d} \u{2713} check",
            "",
            "\u{258d} 2 of 2 \u{b7} push",
            "\u{258d} echo refused >&2\u{2026}",
            "refused",
            "\u{258d} \u{d7} push failed at line 2: false \u{b7} exit 1",
        ],
        "{shown}"
    );
}

#[test]
fn a_hook_whose_shell_is_not_there_never_passes() {
    let dir = TempDir::new();
    let runner = Runner { shell: "/nowhere/zsh".into(), ..runner(Duration::from_secs(10)) };
    let ran = run_all(steps(&hooks(&["true"]), &here(&dir)), &runner, |_| {});
    assert!(
        matches!(&ran[0].outcome, Outcome::NotStarted(why) if why.starts_with("zsh would not start")),
        "it could not start, never ok: {ran:?}"
    );
}

/// How each of `commands` went, run as hooks in `dir`, and the line each stopped at.
fn stops(dir: &TempDir, commands: &[&str]) -> Vec<(Outcome, Option<usize>)> {
    let ran = run_all(steps(&hooks(commands), &here(dir)), &runner(Duration::from_secs(10)), |_| {});
    ran.into_iter().map(|ran| (ran.outcome, ran.stopped_at)).collect()
}

#[test]
fn a_block_stops_at_its_first_failed_line_and_says_which() {
    let dir = TempDir::new();
    assert_eq!(stops(&dir, &["false\ntouch two\ntouch three\n"]), [(Outcome::Failed(Some(1)), Some(1))]);
    assert_eq!(dir.names(), Vec::<String>::new(), "nothing after it ran");
    let missing = stops(&dir, &["touch one\nno-such-program --at-all\ntouch three\n"]);
    assert_eq!(missing, [(Outcome::Failed(Some(127)), Some(2))]);
    assert_eq!(dir.names(), ["one"]);
}

#[test]
fn a_failure_inside_a_loop_is_said_at_its_own_line() {
    let dir = TempDir::new();
    let looped = "echo start\nfor i in 1 2 3; do\n  echo $i\n  test $i -lt 2\ndone\ntouch after\n";
    assert_eq!(stops(&dir, &[looped]), [(Outcome::Failed(Some(1)), Some(4))]);
    assert!(!dir.0.join("after").exists());
}

#[test]
fn a_failure_it_is_told_to_go_on_past_goes_on() {
    let dir = TempDir::new();
    let on = "false || true\nif false; then exit 9; fi\ngit -C /nowhere status 2>/dev/null && exit 9\ntouch went-on\n";
    assert_eq!(stops(&dir, &[on]), [(Outcome::Ok, None)]);
    assert!(dir.0.join("went-on").exists());
    // A script that ends itself says why in its own words: no line stopped it.
    assert_eq!(stops(&dir, &["echo no >&2\nexit 3\n"]), [(Outcome::Failed(Some(3)), None)]);
}

#[test]
fn a_failure_in_a_function_or_a_subshell_is_said_where_the_block_called_or_opened_it() {
    let dir = TempDir::new();
    let function = "check() {\n  echo checking\n  false\n}\necho start\ncheck\ntouch never\n";
    assert_eq!(stops(&dir, &[function]), [(Outcome::Failed(Some(1)), Some(6))]);
    let subshell = "echo start\n(\n  cd /\n  false\n)\ntouch never\n";
    assert_eq!(stops(&dir, &[subshell]), [(Outcome::Failed(Some(1)), Some(2))]);
    // Told to go on (`set +e`), its failures stop nothing, so they are not where it stopped.
    assert_eq!(stops(&dir, &["set +e\nfalse\nexit 2\n"]), [(Outcome::Failed(Some(2)), None)]);
    assert!(!dir.0.join("never").exists());
}

#[test]
fn a_pipeline_fails_when_its_left_side_does() {
    let dir = TempDir::new();
    assert_eq!(stops(&dir, &["echo a\nfalse | cat\ntouch never\n"]), [(Outcome::Failed(Some(1)), Some(2))]);
    assert!(!dir.0.join("never").exists());
}

#[test]
fn a_hook_of_one_line_stops_at_its_first_failed_command() {
    let dir = TempDir::new();
    assert_eq!(stops(&dir, &["false; touch never"]), [(Outcome::Failed(Some(1)), Some(1))]);
    assert!(!dir.0.join("never").exists());
}

/// A login shell, `fish` in `dir`, that does what yours would (`.zprofile`, fish's config): greets
/// you, puts its own folder first on what PATH it is handed, sets a variable, and runs what it is
/// given.
fn login_shell(dir: &TempDir) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let shell = dir.file(
        "fish",
        "#!/bin/sh\necho 'Welcome to fish'\nexport PATH=\"/login/bin:$PATH\" FROM_LOGIN=yes\nexec /bin/sh -c \"$3\"\n",
    );
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
    shell
}

#[test]
fn what_a_hook_is_handed_goes_through_your_login_shell_as_before() {
    let dir = TempDir::new();
    let runner = Runner {
        login: Some(login_shell(&dir)),
        env: vec![("PATH".into(), "/oyez/bin:/usr/bin:/bin".into()), ("TASK_ID".into(), "fix-auth".into())],
        ..runner(Duration::from_secs(10))
    };
    let ran = run_all(steps(&hooks(&["echo $PATH $TASK_ID $FROM_LOGIN"]), &here(&dir)), &runner, |_| {});
    assert_eq!(
        ran[0].tail, "/login/bin:/oyez/bin:/usr/bin:/bin fix-auth yes",
        "the oyez it is handed kept, after yours"
    );
    let gone = Runner { login: Some(dir.0.join("no-such-shell")), ..runner };
    let ran = run_all(steps(&hooks(&["true"]), &here(&dir)), &gone, |_| {});
    assert!(
        matches!(&ran[0].outcome, Outcome::NotStarted(why) if why.starts_with("no-such-shell would not start")),
        "never run without your environment: {:?}",
        ran[0].outcome
    );
}

#[test]
fn what_your_login_shell_prints_as_it_starts_shows_before_the_hook_s_output() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Arc, Mutex};
    let dir = TempDir::new();
    let complaining =
        dir.file("zsh", "#!/bin/sh\necho '.zprofile:3: command not found: pyenv' >&2\nexec /bin/sh -c \"$3\"\n");
    fs::set_permissions(&complaining, fs::Permissions::from_mode(0o755)).unwrap();
    let runner = Runner { login: Some(complaining), ..runner(Duration::from_secs(10)) };
    let seen = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = {
        let seen = seen.clone();
        Arc::new(move |bytes: &[u8]| seen.lock().unwrap().extend_from_slice(bytes))
    };
    let watch = Watch { columns: 80, out };
    let ran = run_watched(steps(&hooks(&["echo built"]), &here(&dir))[0].clone(), &runner, Some(&watch));
    assert_eq!((&ran.outcome, ran.tail.as_str()), (&Outcome::Ok, ".zprofile:3: command not found: pyenv\nbuilt"));
    let seen = String::from_utf8(seen.lock().unwrap().clone()).unwrap();
    assert_eq!(seen, ".zprofile:3: command not found: pyenv\r\nbuilt\r\n", "as a terminal shows it");
    // One that never says its environment: why it could not start, and what it said.
    let broken = dir.file("bash", "#!/bin/sh\necho 'bash: .bash_profile: syntax error' >&2\nexit 2\n");
    fs::set_permissions(&broken, fs::Permissions::from_mode(0o755)).unwrap();
    let runner = Runner { login: Some(broken), ..runner };
    let ran = run_all(steps(&hooks(&["true"]), &here(&dir)), &runner, |_| {});
    assert_eq!(ran[0].outcome, Outcome::NotStarted("bash did not say its environment".into()));
    assert_eq!(ran[0].tail, "bash: .bash_profile: syntax error");
}

#[test]
fn a_hook_runs_in_zsh_whatever_your_shell_given_its_environment() {
    use oyez_core::hooks::prepare;
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let machine = oyez_core::machine::Machine { login_shell: Some(login_shell(&dir)), ..machine(&dir) };
    let config = "columns: [todo, done]\nhooks:\n  on_status:\n    done: [\"echo $ZSH_NAME $FROM_LOGIN $TASK_ID\"]\n";
    let ran = prepare(&vault, &machine, &run("done", config)).run_hook(0);
    assert_eq!((&ran[0].outcome, ran[0].tail.as_str()), (&Outcome::Ok, "zsh yes fix-auth"));
}

/// A clone of `repo` in `dir`, one commit in it, known to `machine` as `github.com/org/<repo>`.
fn clone(dir: &TempDir, machine: &oyez_core::machine::Machine, repos: &[&str]) {
    let mut clones = oyez_core::task_folder::Clones::new();
    for repo in repos {
        let at = dir.0.join("code").join(repo);
        fs::create_dir_all(&at).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(&at)
                .args(["-c", "user.name=T", "-c", "user.email=t@e", "-c", "init.defaultBranch=main"])
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        fs::write(at.join("README"), "\n").unwrap();
        git(&["add", "README"]);
        git(&["commit", "-q", "-m", "first"]);
        clones.insert(format!("github.com/org/{repo}"), at);
    }
    oyez_core::task_folder::save_clones(&machine.clones, &clones).unwrap();
}

/// A column whose hooks each say where they ran, by `REPO` and folder, in `$OYEZ_VAULT/ran`.
const SCOPED: &str = concat!(
    "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n",
    "      - name: everywhere\n        cmd: echo \"everywhere ${REPO:-none} ${PWD:t}\" >> $OYEZ_VAULT/ran\n",
    "      - name: api's\n        in: github.com/org/api\n        cmd: echo \"api's ${REPO:-none} ${PWD:t}\" >> $OYEZ_VAULT/ran\n",
    "      - name: another's\n        in: [github.com/org/other]\n        cmd: echo another >> $OYEZ_VAULT/ran\n",
    "      - name: release\n        tags: [release]\n        in: github.com/org/api\n        cmd: echo \"release ${REPO:-none}\" >> $OYEZ_VAULT/ran\n",
    "      - name: tell\n        once: true\n        cmd: echo \"tell ${REPO:-none} ${PWD:t}\" >> $OYEZ_VAULT/ran\n",
);

/// What the column `SCOPED` runs for a task in `repos` tagged `tags`: each hook that runs, by its
/// title, those skipped, and each line the hooks wrote, in order.
fn scoped(repos: &[&str], tags: &[&str]) -> (Vec<String>, Vec<(String, String)>, Vec<String>) {
    use oyez_core::hooks::prepare;
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let machine = machine(&dir);
    clone(&dir, &machine, &["api", "web"]);
    let run = oyez_core::hooks::Run {
        repos: repos.iter().map(|repo| format!("github.com/org/{repo}")).collect(),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        ..run("done", SCOPED)
    };
    let done = prepare(&vault, &machine, &run);
    for at in 0..done.hooks.len() {
        assert!(done.run_hook(at).iter().all(|ran| ran.outcome == Outcome::Ok), "hook {at}");
    }
    let titles = done.hooks.iter().map(|hook| hook.title()).collect();
    let skipped = done.skipped.iter().map(|skipped| (skipped.hook.title(), skipped.why.clone())).collect();
    let ran = fs::read_to_string(vault.join("ran")).unwrap_or_default();
    (titles, skipped, ran.lines().map(String::from).collect())
}

#[test]
fn a_hook_runs_where_it_says_on_a_task_in_two_repos() {
    let (titles, skipped, ran) = scoped(&["api", "web"], &[]);
    assert_eq!(titles, ["everywhere", "api's", "tell"]);
    let skip = |title: &str, why: &str| (title.to_string(), why.to_string());
    assert_eq!(
        skipped,
        [skip("another's", "not in this task's repos"), skip("release", "not tagged release")],
        "skipped, not failed"
    );
    assert_eq!(
        ran,
        ["everywhere api api", "everywhere web web", "api's api api", "tell none fix-auth"],
        "none of the keys: every repo, as before; `in:`, its repo only; `once:`, one time in the task's folder"
    );
}

#[test]
fn a_hook_for_some_tasks_runs_for_a_task_with_one_of_its_tags_where_it_says() {
    let (titles, skipped, ran) = scoped(&["api", "web"], &["Release"]);
    assert_eq!(titles, ["everywhere", "api's", "release", "tell"]);
    assert_eq!(skipped.len(), 1);
    assert_eq!(ran[3], "release api", "tagged in any case, and only in its repo");
}

#[test]
fn once_is_one_time_on_a_task_in_one_repo_or_none() {
    let (titles, _, ran) = scoped(&["web"], &[]);
    assert_eq!(titles, ["everywhere", "tell"], "api's skipped: not this task's repo");
    assert_eq!(ran, ["everywhere web web", "tell none fix-auth"]);
    let (titles, skipped, ran) = scoped(&[], &[]);
    assert_eq!(titles, ["everywhere", "tell"]);
    assert_eq!(skipped[0], ("api's".to_string(), "not in this task's repos".to_string()));
    assert_eq!(ran, ["everywhere none fix-auth", "tell none fix-auth"], "no repo: its folder, as before");
}

#[test]
fn a_hook_for_a_repo_this_mac_has_no_copy_of_cannot_start_never_passing() {
    use oyez_core::hooks::prepare;
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let config = "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n      - name: check\n        in: github.com/org/gone\n        cmd: true\n";
    let run = oyez_core::hooks::Run { repos: vec!["github.com/org/gone".into()], ..run("done", config) };
    // A folder of its name where its copy would be, left from before: never taken for its copy.
    fs::create_dir_all(dir.0.join("work/b/fix-auth/gone")).unwrap();
    let ran = prepare(&vault, &machine(&dir), &run).run_hook(0);
    assert!(
        matches!(&ran[0].outcome, Outcome::NotStarted(why) if why == "this Mac has no copy of github.com/org/gone"),
        "{ran:?}"
    );
}

#[test]
fn a_skipped_hook_is_said_in_its_place_in_the_run_s_pane() {
    use oyez_core::histories::plain;
    use oyez_core::hooks::prepare;
    use std::sync::{Arc, Mutex};
    let dir = TempDir::new();
    let vault = dir.0.join("vault");
    fs::create_dir_all(&vault).unwrap();
    let config = "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n      - name: release\n        tags: [release]\n        cmd: exit 9\n      - name: check\n        cmd: echo checked\n      - name: api's\n        in: github.com/org/api\n        cmd: exit 9\n";
    let done = prepare(&vault, &machine(&dir), &run("done", config));
    let seen = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = {
        let seen = seen.clone();
        Arc::new(move |bytes: &[u8]| seen.lock().unwrap().extend_from_slice(bytes))
    };
    let watch = Watch { columns: 80, out };
    assert_eq!(done.hooks.len(), 1);
    assert!(done.run_hook_with(0, &[], Some(&watch)).iter().all(|ran| ran.outcome == Outcome::Ok));
    let shown = plain(&String::from_utf8(seen.lock().unwrap().clone()).unwrap());
    // Its end without its time, which varies.
    fn untimed(line: &str) -> &str {
        match line.starts_with("\u{258d} \u{2713}") {
            true => line.rsplit_once(" \u{b7} ").map_or(line, |(said, _)| said),
            false => line,
        }
    }
    let lines: Vec<&str> = shown.lines().map(untimed).collect();
    assert_eq!(
        lines,
        [
            "\u{258d} release \u{b7} skipped: not tagged release",
            "",
            "\u{258d} 1 of 1 \u{b7} check",
            "\u{258d} echo checked",
            "checked",
            "\u{258d} \u{2713} check",
            "",
            "\u{258d} api's \u{b7} skipped: not in this task's repos",
            "",
        ],
        "{shown}"
    );
}

#[test]
fn hooks_trusted_in_a_file_garbled_are_asked_about_again_and_trusting_starts_it_fresh() {
    let dir = TempDir::new();
    let file = oyez_core::state::prepare(&dir.0, std::path::Path::new("hooks-trusted.json")).unwrap();
    std::fs::write(&file, "{ not json").unwrap();
    let hook = oyez_core::hook_trust::Trusted { board: "b".into(), column: "done".into(), cmd: "cargo test".into() };
    oyez_core::hook_trust::trust(&dir.0, &hook).expect("trusted, the garbled file started fresh");
    assert!(oyez_core::hook_trust::load(&dir.0).unwrap().trusts("b", "done", "cargo test"));
}
