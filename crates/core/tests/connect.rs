//! Connecting agents on real files (docs/plans/connecting-agents.md): every write backed up first,
//! connecting twice the same as once, and disconnecting restores the file byte for byte when
//! nothing else changed it; otherwise only oyez's hooks come out.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::TempDir;
use oyez_core::connect::{self, Harness, Hooked, Profile};
use oyez_core::json::Json;

const OYEZ: &str = "/Applications/oyez.app/Contents/MacOS/oyez";

fn oyez() -> &'static Path {
    Path::new(OYEZ)
}

fn fixture(name: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agents").join(name)).unwrap()
}

/// A Claude Code profile folder in `dir`, its settings `text` if any.
fn claude(dir: &TempDir, text: Option<&str>) -> Profile {
    let folder = dir.0.join(".claude");
    fs::create_dir_all(&folder).unwrap();
    if let Some(text) = text {
        fs::write(folder.join("settings.json"), text).unwrap();
    }
    Profile { harness: Harness::Claude, folder }
}

fn backups(dir: &TempDir) -> PathBuf {
    dir.0.join("support/backups")
}

#[test]
fn an_agent_is_connected_once_any_profile_has_its_hooks() {
    let dir = TempDir::new();
    assert!(!connect::any_connected(&dir.0, oyez()), "no agent at all");
    let profile = claude(&dir, Some("{}"));
    assert!(!connect::any_connected(&dir.0, oyez()), "an agent, not connected");
    profile.connect(oyez(), &backups(&dir)).unwrap();
    assert!(connect::any_connected(&dir.0, oyez()));
}

#[test]
fn connecting_and_disconnecting_gives_back_the_very_bytes() {
    for name in ["claude-like-yours.json", "claude-with-hooks.json", "claude-odd.json"] {
        let dir = TempDir::new();
        let original = fixture(name);
        let profile = claude(&dir, Some(&original));
        assert_eq!(profile.state(oyez()), Ok(Hooked::No), "{name}");
        profile.connect(oyez(), &backups(&dir)).unwrap();
        assert_eq!(profile.state(oyez()), Ok(Hooked::Yes), "{name}");
        let connected = fs::read(profile.file()).unwrap();
        profile.connect(oyez(), &backups(&dir)).unwrap();
        assert_eq!(fs::read(profile.file()).unwrap(), connected, "{name}: twice is once");
        profile.disconnect(&backups(&dir)).unwrap();
        assert_eq!(fs::read_to_string(profile.file()).unwrap(), original, "{name}: byte for byte");
        assert_eq!(profile.state(oyez()), Ok(Hooked::No));
        assert_eq!(fs::read_dir(backups(&dir)).map(|files| files.count()).unwrap_or(0), 0, "{name}: no backup left");
    }
}

#[test]
fn a_config_only_you_can_read_stays_so_and_so_does_its_backup() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let profile = claude(&dir, Some(&fixture("claude-like-yours.json")));
    fs::set_permissions(profile.file(), fs::Permissions::from_mode(0o600)).unwrap();
    profile.connect(oyez(), &backups(&dir)).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&profile.file()), 0o600, "its env may hold secrets");
    let backup = fs::read_dir(backups(&dir)).unwrap().next().unwrap().unwrap().path();
    assert_eq!(mode(&backup), 0o600, "the backup holds the same");
    profile.disconnect(&backups(&dir)).unwrap();
    assert_eq!(mode(&profile.file()), 0o600);
}

#[test]
fn a_file_that_was_not_there_is_not_there_after() {
    let dir = TempDir::new();
    let profile = claude(&dir, None);
    profile.connect(oyez(), &backups(&dir)).unwrap();
    assert!(profile.file().exists());
    profile.disconnect(&backups(&dir)).unwrap();
    assert!(!profile.file().exists());
    let codex = Profile { harness: Harness::Codex, folder: dir.0.join(".codex") };
    fs::create_dir_all(&codex.folder).unwrap();
    codex.connect(oyez(), &backups(&dir)).unwrap();
    assert_eq!(codex.file(), dir.0.join(".codex/hooks.json"));
    assert_eq!(codex.state(oyez()), Ok(Hooked::Yes));
    codex.disconnect(&backups(&dir)).unwrap();
    assert!(!codex.file().exists());
}

#[test]
fn a_change_made_since_is_kept_and_only_ours_come_out() {
    let dir = TempDir::new();
    let profile = claude(&dir, Some(&fixture("claude-like-yours.json")));
    profile.connect(oyez(), &backups(&dir)).unwrap();
    // Claude Code changes a setting meanwhile (a `/model` switch).
    let changed = fs::read_to_string(profile.file()).unwrap().replace("\"model\": \"opus\"", "\"model\": \"sonnet\"");
    fs::write(profile.file(), changed).unwrap();
    profile.disconnect(&backups(&dir)).unwrap();
    let after = Json::parse(&fs::read_to_string(profile.file()).unwrap()).unwrap();
    let mut expected = Json::parse(&fixture("claude-like-yours.json")).unwrap();
    if let Json::Object(fields) = &mut expected {
        fields.iter_mut().find(|(key, _)| key == "model").unwrap().1 = Json::str("sonnet");
    }
    assert_eq!(after, expected, "their change kept, ours gone, nothing else touched");
}

#[test]
fn a_config_that_cannot_be_read_is_left_alone() {
    let dir = TempDir::new();
    let original = fixture("invalid.json");
    let profile = claude(&dir, Some(&original));
    let why = profile.connect(oyez(), &backups(&dir)).unwrap_err();
    assert!(why.contains(": it is not JSON (") && why.ends_with("Fix that, then connect again."), "{why}");
    assert_eq!(fs::read_to_string(profile.file()).unwrap(), original, "untouched");
    assert!(!backups(&dir).exists() || fs::read_dir(backups(&dir)).unwrap().count() == 0, "nothing kept");
}

#[test]
fn a_backup_garbled_is_none_and_disconnecting_takes_only_ours_out() {
    let dir = TempDir::new();
    let original = fixture("claude-like-yours.json");
    let profile = claude(&dir, Some(&original));
    profile.connect(oyez(), &backups(&dir)).unwrap();
    let backup = fs::read_dir(backups(&dir)).unwrap().next().unwrap().unwrap().path();
    fs::write(&backup, "{ garbled").unwrap();
    profile.disconnect(&backups(&dir)).expect("ours taken out all the same");
    let after = Json::parse(&fs::read_to_string(profile.file()).unwrap()).unwrap();
    assert_eq!(after, Json::parse(&original).unwrap(), "yours, as it was");
}

#[test]
fn a_connect_cut_off_before_its_backup_was_written_does_not_block_the_next() {
    let dir = TempDir::new();
    let original = fixture("claude-like-yours.json");
    let profile = claude(&dir, Some(&original));
    // The private file made, then oyez gone before a byte of it: the config was never touched.
    let record = record_of(&profile, &dir);
    fs::create_dir_all(backups(&dir)).unwrap();
    fs::write(&record, "").unwrap();
    profile.connect(oyez(), &backups(&dir)).unwrap();
    profile.disconnect(&backups(&dir)).unwrap();
    assert_eq!(fs::read_to_string(profile.file()).unwrap(), original, "back byte for byte");
}

/// Where a connect keeps `profile`'s backup, found by connecting elsewhere and looking.
fn record_of(profile: &Profile, dir: &TempDir) -> PathBuf {
    let scratch = dir.0.join("scratch-backups");
    profile.connect(oyez(), &scratch).unwrap();
    let name = fs::read_dir(&scratch).unwrap().next().unwrap().unwrap().file_name();
    profile.disconnect(&scratch).unwrap();
    backups(dir).join(name)
}

#[test]
fn a_config_kept_elsewhere_by_a_link_stays_a_link() {
    // Dotfiles: `~/.claude/settings.json` a link to a file in a repo.
    let dir = TempDir::new();
    let original = fixture("claude-like-yours.json");
    let kept = dir.0.join("dotfiles/claude-settings.json");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, &original).unwrap();
    let profile = claude(&dir, None);
    std::os::unix::fs::symlink(&kept, profile.file()).unwrap();
    profile.connect(oyez(), &backups(&dir)).unwrap();
    assert!(fs::symlink_metadata(profile.file()).unwrap().file_type().is_symlink(), "still a link");
    assert_eq!(profile.state(oyez()), Ok(Hooked::Yes), "the file it points to has the hooks");
    profile.disconnect(&backups(&dir)).unwrap();
    assert!(fs::symlink_metadata(profile.file()).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&kept).unwrap(), original);
}

#[test]
fn a_moved_oyez_is_reconnected_and_the_first_backup_kept() {
    let dir = TempDir::new();
    let original = fixture("claude-with-hooks.json");
    let profile = claude(&dir, Some(&original));
    profile.connect(Path::new("/old/oyez"), &backups(&dir)).unwrap();
    assert_eq!(profile.state(oyez()), Ok(Hooked::Stale));
    profile.connect(oyez(), &backups(&dir)).unwrap();
    assert_eq!(profile.state(oyez()), Ok(Hooked::Yes));
    profile.disconnect(&backups(&dir)).unwrap();
    assert_eq!(fs::read_to_string(profile.file()).unwrap(), original, "back to before the first connect");
}

#[test]
fn a_change_made_between_a_connect_and_a_reconnect_survives_the_disconnect() {
    let dir = TempDir::new();
    let profile = claude(&dir, Some(&fixture("claude-like-yours.json")));
    profile.connect(Path::new("/old/oyez"), &backups(&dir)).unwrap();
    // Claude Code switches its model, then the app moves and connects again.
    let switched = fs::read_to_string(profile.file()).unwrap().replace("\"model\": \"opus\"", "\"model\": \"sonnet\"");
    fs::write(profile.file(), &switched).unwrap();
    profile.connect(oyez(), &backups(&dir)).unwrap();
    profile.disconnect(&backups(&dir)).unwrap();
    let after = fs::read_to_string(profile.file()).unwrap();
    assert!(after.contains("sonnet"), "the switch is kept, never undone with ours: {after}");
    assert_eq!(profile.state(oyez()), Ok(Hooked::No));
}

#[test]
fn pi_gets_a_file_of_ours_and_loses_only_that() {
    let dir = TempDir::new();
    let pi = Profile { harness: Harness::Pi, folder: dir.0.join(".pi/agent") };
    fs::create_dir_all(&pi.folder).unwrap();
    pi.connect(oyez(), &backups(&dir)).unwrap();
    assert_eq!(pi.file(), dir.0.join(".pi/agent/extensions/oyez.ts"));
    assert_eq!(pi.state(oyez()), Ok(Hooked::Yes));
    assert_eq!(pi.state(Path::new("/elsewhere/oyez")), Ok(Hooked::Stale));
    pi.disconnect(&backups(&dir)).unwrap();
    assert!(!dir.0.join(".pi/agent/extensions").exists(), "the folder it made, gone with it");

    // A folder of yours keeps what else is in it.
    fs::create_dir_all(dir.0.join(".pi/agent/extensions")).unwrap();
    fs::write(dir.0.join(".pi/agent/extensions/mine.ts"), "export default () => {};\n").unwrap();
    pi.connect(oyez(), &backups(&dir)).unwrap();
    pi.disconnect(&backups(&dir)).unwrap();
    assert!(dir.0.join(".pi/agent/extensions/mine.ts").exists());
    assert!(!pi.file().exists());
}

#[test]
fn every_profile_folder_in_the_home_folder_is_found() {
    let dir = TempDir::new();
    for folder in [".claude", ".claude-personal", ".pi/agent", ".pi/agent-personal", ".codex"] {
        fs::create_dir_all(dir.0.join(folder)).unwrap();
    }
    fs::write(dir.0.join(".claude.json"), "{}").unwrap();
    let found: Vec<(Harness, String)> = connect::profiles(&dir.0)
        .into_iter()
        .map(|profile| (profile.harness, profile.folder.strip_prefix(&dir.0).unwrap().display().to_string()))
        .collect();
    assert_eq!(
        found,
        [
            (Harness::Claude, ".claude".to_string()),
            (Harness::Claude, ".claude-personal".to_string()),
            (Harness::Pi, ".pi/agent".to_string()),
            (Harness::Pi, ".pi/agent-personal".to_string()),
            (Harness::Codex, ".codex".to_string()),
        ],
        "folders only, defaults first"
    );
}

/// What `server` holds for `oyez` in a JSON config.
fn server_in(path: &Path) -> Option<Json> {
    Json::parse(&fs::read_to_string(path).ok()?).ok()?.get("mcpServers")?.get("oyez").cloned()
}

#[test]
fn pi_gets_oyez_s_tools_in_its_mcp_json_and_gives_them_back() {
    let dir = TempDir::new();
    let pi = Profile { harness: Harness::Pi, folder: dir.0.join(".pi/agent") };
    fs::create_dir_all(&pi.folder).unwrap();
    let yours = "{\n  \"mcpServers\": {\n    \"radius\": { \"command\": \"radius-mcp\" }\n  }\n}\n";
    fs::write(pi.folder.join("mcp.json"), yours).unwrap();
    pi.connect(oyez(), &backups(&dir)).unwrap();
    let entry = server_in(&pi.folder.join("mcp.json")).unwrap();
    assert_eq!(entry.get("command").and_then(Json::as_str), Some(OYEZ));
    // Declared to its model like a built-in tool, not only reachable from codemode scripts.
    assert_eq!(entry.get("exposure").and_then(Json::as_str), Some("direct"));
    assert_eq!(pi.state(oyez()), Ok(Hooked::Yes));
    assert!(pi.files().contains(&pi.folder.join("mcp.json")));
    pi.disconnect(&backups(&dir)).unwrap();
    assert_eq!(fs::read_to_string(pi.folder.join("mcp.json")).unwrap(), yours, "byte for byte");
    assert!(!pi.file().exists());
    // None of yours: made, and gone again.
    fs::remove_file(pi.folder.join("mcp.json")).unwrap();
    pi.connect(oyez(), &backups(&dir)).unwrap();
    pi.disconnect(&backups(&dir)).unwrap();
    assert!(!pi.folder.join("mcp.json").exists());
    assert_eq!(fs::read_dir(backups(&dir)).map(|files| files.count()).unwrap_or(0), 0, "no backup left");
}

#[test]
fn codex_gets_oyez_s_tools_in_its_config_toml_and_gives_them_back() {
    let dir = TempDir::new();
    let codex = Profile { harness: Harness::Codex, folder: dir.0.join(".codex") };
    fs::create_dir_all(&codex.folder).unwrap();
    let yours = "model = \"gpt-5.5\"\n# mine\n";
    fs::write(codex.folder.join("config.toml"), yours).unwrap();
    assert_eq!(codex.state(oyez()), Ok(Hooked::No));
    codex.connect(oyez(), &backups(&dir)).unwrap();
    assert_eq!(codex.state(oyez()), Ok(Hooked::Yes));
    let toml = fs::read_to_string(codex.folder.join("config.toml")).unwrap();
    assert!(toml.starts_with(yours) && toml.contains("[mcp_servers.oyez]"), "{toml}");
    codex.disconnect(&backups(&dir)).unwrap();
    assert_eq!(fs::read_to_string(codex.folder.join("config.toml")).unwrap(), yours, "byte for byte");
    assert!(!codex.file().exists(), "its hooks.json, which it did not have, gone");
}

#[test]
fn an_oyez_server_not_ours_is_left_alone_and_nothing_is_written() {
    let dir = TempDir::new();
    let codex = Profile { harness: Harness::Codex, folder: dir.0.join(".codex") };
    fs::create_dir_all(&codex.folder).unwrap();
    let theirs = "[mcp_servers.oyez]\ncommand = \"npx\"\n";
    fs::write(codex.folder.join("config.toml"), theirs).unwrap();
    let why = codex.connect(oyez(), &backups(&dir)).unwrap_err();
    assert!(why.contains("config.toml") && why.contains("another server named `oyez`"), "{why}");
    assert!(!codex.file().exists(), "not even the hooks");
    assert_eq!(fs::read_to_string(codex.folder.join("config.toml")).unwrap(), theirs);
}

/// A stand-in for `claude`: says how it was called in `log`, and keeps a profile's MCP servers in
/// its `.claude.json` as `claude mcp` does. Without `CLAUDE_CONFIG_DIR` it writes nothing, so a
/// test never touches your own `~/.claude.json`.
fn fake_claude(dir: &TempDir) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let log = dir.0.join("claude.log");
    let program = dir.0.join("bin/claude");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    let script = format!(
        r#"#!/bin/sh
echo "${{CLAUDE_CONFIG_DIR:-default}} $*" >> '{log}'
[ -n "$CLAUDE_CONFIG_DIR" ] || exit 0
case "$2" in
  add-json) printf '{{"mcpServers": {{"oyez": %s}}}}' "$6" > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  remove) printf '{{"mcpServers": {{}}}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
esac
"#,
        log = log.display()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    (program, log)
}

#[test]
fn claude_gets_oyez_s_tools_through_its_own_command_in_its_own_profile() {
    let dir = TempDir::new();
    let (program, log) = fake_claude(&dir);
    let personal = Profile { harness: Harness::Claude, folder: dir.0.join(".claude-personal") };
    fs::create_dir_all(&personal.folder).unwrap();
    fs::write(personal.folder.join(".claude.json"), "{\"numStartups\": 4}").unwrap();
    assert_eq!(personal.linked(oyez()), Ok(Hooked::No));
    personal.link(oyez(), &backups(&dir), Some(&program)).unwrap();
    assert_eq!(personal.linked(oyez()), Ok(Hooked::Yes), "hooks, trust and tools");
    let said = fs::read_to_string(&log).unwrap();
    let folder = personal.folder.display();
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        [format!("{folder} mcp add-json --scope user oyez {}", connect::server::entry(oyez()))]
    );
    personal.link(oyez(), &backups(&dir), Some(&program)).unwrap();
    assert_eq!(fs::read_to_string(&log).unwrap(), said, "twice is once: not asked again");
    personal.unlink(&backups(&dir), Some(&program)).unwrap();
    assert_eq!(
        fs::read_to_string(&log).unwrap().lines().last(),
        Some(&*format!("{folder} mcp remove --scope user oyez"))
    );
    assert_eq!(personal.linked(oyez()), Ok(Hooked::No));
    assert!(!personal.file().exists(), "its settings.json, which it did not have, gone");
    // The default profile: Claude's own `~/.claude.json`, so no CLAUDE_CONFIG_DIR at all.
    let default = Profile { harness: Harness::Claude, folder: dir.0.join(".claude") };
    fs::create_dir_all(&default.folder).unwrap();
    default.link(oyez(), &backups(&dir), Some(&program)).unwrap();
    assert!(fs::read_to_string(&log).unwrap().lines().last().unwrap().starts_with("default mcp add-json"));
}

#[test]
fn claude_not_found_still_gets_its_hooks_and_says_its_tools_are_missing() {
    let dir = TempDir::new();
    let personal = Profile { harness: Harness::Claude, folder: dir.0.join(".claude-personal") };
    fs::create_dir_all(&personal.folder).unwrap();
    let why = personal.link(oyez(), &backups(&dir), None).unwrap_err();
    assert!(why.contains("Claude Code"), "{why}");
    assert_eq!(personal.state(oyez()), Ok(Hooked::Yes), "its hooks are in");
    assert_eq!(personal.linked(oyez()), Ok(Hooked::Stale), "out of date until its tools are");
    // A server named oyez that is not ours: nothing written at all.
    let other = Profile { harness: Harness::Claude, folder: dir.0.join(".claude-work") };
    fs::create_dir_all(&other.folder).unwrap();
    fs::write(other.folder.join(".claude.json"), r#"{"mcpServers": {"oyez": {"command": "npx"}}}"#).unwrap();
    let why = other.link(oyez(), &backups(&dir), None).unwrap_err();
    assert!(why.contains("another server named `oyez`"), "{why}");
    assert!(!other.file().exists());
}

#[test]
fn what_is_out_of_date_is_brought_up_to_date_and_another_oyez_s_left_as_it_is() {
    let dir = TempDir::new();
    let (program, _) = fake_claude(&dir);
    // Connected by an oyez since moved: its hooks run nothing.
    let moved = Profile { harness: Harness::Claude, folder: dir.0.join(".claude-personal") };
    fs::create_dir_all(&moved.folder).unwrap();
    moved.link(&dir.0.join("Downloads/oyez.app/Contents/MacOS/oyez"), &backups(&dir), Some(&program)).unwrap();
    // Connected by another copy of oyez still on this Mac: its own, and working.
    let other = dir.0.join("dev/oyez.app/Contents/MacOS/oyez");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "").unwrap();
    let copy = Profile { harness: Harness::Pi, folder: dir.0.join(".pi/agent") };
    fs::create_dir_all(&copy.folder).unwrap();
    copy.link(&other, &backups(&dir), None).unwrap();
    let copy_s = fs::read_to_string(copy.file()).unwrap();
    // Connected by this oyez when it wrote fewer pieces: its server since gone.
    let partial = Profile { harness: Harness::Codex, folder: dir.0.join(".codex") };
    fs::create_dir_all(&partial.folder).unwrap();
    partial.link(oyez(), &backups(&dir), None).unwrap();
    fs::write(partial.folder.join("config.toml"), "model = \"gpt-5.5\"\n").unwrap();
    for profile in [&moved, &copy, &partial] {
        assert_eq!(profile.linked(oyez()), Ok(Hooked::Stale), "{:?}", profile.harness);
    }

    let outdated = |dir: &TempDir| connect::outdated(&dir.0, oyez());
    assert_eq!(outdated(&dir), [moved.clone(), partial.clone()], "not another oyez's");
    assert_eq!(
        connect::update(&outdated(&dir), oyez(), &backups(&dir), None),
        Ok(1),
        "Claude Code not found: left for now"
    );
    assert_eq!(partial.linked(oyez()), Ok(Hooked::Yes));
    assert_eq!(moved.linked(oyez()), Ok(Hooked::Stale));
    assert_eq!(connect::update(&outdated(&dir), oyez(), &backups(&dir), Some(&program)), Ok(1));
    assert_eq!(moved.linked(oyez()), Ok(Hooked::Yes), "this oyez's now");
    assert_eq!(fs::read_to_string(copy.file()).unwrap(), copy_s, "another oyez's, untouched");
    assert_eq!(outdated(&dir), [], "once is enough");
}

#[test]
fn the_profiles_offered_are_each_folder_and_an_installed_agent_s_default_in_harness_order() {
    let dir = TempDir::new();
    fs::create_dir_all(dir.0.join(".pi/agent")).unwrap();
    fs::create_dir_all(dir.0.join(".claude-personal")).unwrap();
    fs::create_dir_all(dir.0.join(".claude")).unwrap();
    let found = |harness, installed: bool| connect::Found {
        harness,
        program: installed.then(|| PathBuf::from(format!("/bin/{}", harness.name()))),
        version: None,
    };
    // Codex installed with no folder yet: its default, made when it connects.
    let offered = connect::offered(&dir.0, &[found(Harness::Codex, true), found(Harness::Pi, false)]);
    let said: Vec<(Harness, PathBuf)> = offered.into_iter().map(|p| (p.harness, p.folder)).collect();
    assert_eq!(
        said,
        [
            (Harness::Claude, dir.0.join(".claude")),
            (Harness::Claude, dir.0.join(".claude-personal")),
            (Harness::Pi, dir.0.join(".pi/agent")),
            (Harness::Codex, dir.0.join(".codex")),
        ]
    );
}

/// Your login shell, asked for its PATH, never touches the terminal oyez runs in: an interactive
/// zsh takes it over (and your prompt draws on it), stopping `oyez welcome` as it reads keys.
#[test]
fn the_login_shell_asked_for_path_has_no_terminal_of_yours() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let shell = dir.0.join("shell");
    let mark = connect::PATH_MARK;
    fs::write(
        &shell,
        format!(
            "#!/bin/sh\ngroup=$(ps -o pgid= -p $$ | tr -d ' ')\n\
             if (: </dev/tty) 2>/dev/null; then tty=yes; else tty=none; fi\n\
             printf '%s%s %s %s%s' {mark} \"$group\" \"$$\" \"$tty\" {mark}\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
    let said = connect::login_path(&shell);
    let [group, pid, tty] = said.split(' ').collect::<Vec<_>>()[..] else { panic!("the shell said {said:?}") };
    assert_eq!(group, pid, "a session of its own: {said}");
    assert_eq!(tty, "none", "no terminal to take: {said}");
}
