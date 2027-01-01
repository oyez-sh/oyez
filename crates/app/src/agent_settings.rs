//! This Mac's settings as `oyez settings` and an agent's tools ask for them (decisions.md §6
//! Settings, §10; `oyez_core::settable`): Settings' switches and each shortcut a click changes,
//! read from where Settings draws them and set as a click there sets them, at once. A change is
//! said in the status bar, with undo; what limits agents is refused, saying where you change it.

use gpui::{App, Entity};
use oyez_core::settable::{self, Changed, Entry, Set};

use crate::keymap::{self, Command, DEFAULTS, Key, ROWS};
use crate::workspace::Workspace;

/// What a shortcut takes, its default said.
fn takes(default: &str) -> String {
    oyez_core::say!("keys holding cmd, ctrl or alt, as cmd-shift-k; or default ({})", keymap::shown_keys(default))
}

/// A command's default keys, its first where it has several.
fn default_of(command: Command) -> &'static str {
    DEFAULTS.iter().find(|binding| binding.command == command).map_or("", |binding| binding.keys)
}

/// Its keys in `table`, the first where it has several.
fn keys_of(table: &[Key], command: Command) -> String {
    table.iter().find(|key| key.command == command).map_or_else(String::new, |key| key.keys.clone())
}

/// Each shortcut a click changes in Settings › Shortcuts, as `table` has it: `keys.<command>`, as
/// the file names it.
pub fn shortcuts(table: &[Key]) -> Vec<Entry> {
    ROWS.iter()
        .filter_map(|row| {
            let command = row.command()?;
            let keys = keys_of(table, command);
            Some(Entry {
                key: format!("keys.{command:?}"),
                shown: Some(keymap::shown_keys(&keys)),
                value: keys,
                choices: takes(default_of(command)),
                page: "Shortcuts".into(),
                name: row.label.into(),
                note: None,
                yours: None,
            })
        })
        .collect()
}

/// `key` set to `value` among the shortcuts, as Settings › Shortcuts takes keys pressed: refused
/// for keys that are not a shortcut or are another's where both work.
pub fn set_shortcut(
    chosen: &[(Command, String)],
    table: &[Key],
    key: &str,
    value: &str,
) -> Set<Vec<(Command, String)>> {
    let name = key.strip_prefix("keys.")?;
    let row = ROWS.iter().find(|row| row.command().is_some_and(|command| format!("{command:?}") == name));
    let Some((row, command)) = row.and_then(|row| Some((row, row.command()?))) else {
        return Some(Err(settable::unknown(key)));
    };
    let value = value.trim();
    let default = default_of(command);
    // Its default too is taken as keys pressed: another may have it since.
    let asked = if value.eq_ignore_ascii_case("default") { default } else { value };
    // GPUI reads `cmd-` as ⌘ and no key: no shortcut.
    let parsed = gpui::Keystroke::parse_with_os(asked, gpui::OperatingSystem::Mac).ok();
    let Some(keystroke) = parsed.filter(|keystroke| !keystroke.key.is_empty()) else {
        return Some(Err(oyez_core::say!("`{value}` is not keys oyez reads: {}", takes(default))));
    };
    let keys = match keymap::take(table, command, &keystroke) {
        Ok(keys) => keys,
        Err(why) => return Some(Err(crate::settings_view::refused_words(why, &keystroke))),
    };
    let was = keys_of(table, command);
    if keymap::same_keys(&was, &keys) {
        return Some(Ok(None));
    }
    let said = oyez_core::say!("set {} to {}", row.label, keymap::shown_keys(&keys));
    Some(Ok(Some(Changed { to: keymap::chose(chosen, command, &keys), said, was })))
}

/// Every setting as it stands: Settings' switches, then each shortcut.
pub fn listed(cx: &App) -> Vec<Entry> {
    let mut entries = settable::switches(&crate::prefs::switches(cx));
    entries.extend(shortcuts(&keymap::table()));
    entries
}

/// Sets `key` to `value` as Settings would, at once, and writes it: what it did and the value it
/// had, `None` for one already so; or why not.
pub fn apply(key: &str, value: &str, cx: &mut App) -> Result<Option<(String, String)>, String> {
    if let Some(set) = settable::set_switch(&crate::prefs::switches(cx), key, value) {
        let changed = set?;
        return Ok(changed.map(|changed| {
            crate::prefs::set_switches(changed.to, cx);
            (changed.said, changed.was)
        }));
    }
    let set = set_shortcut(&keymap::chosen(), &keymap::table(), key, value).ok_or_else(|| settable::unknown(key))?;
    Ok(set?.map(|changed| {
        crate::prefs::set_keys(changed.to, cx);
        (changed.said, changed.was)
    }))
}

/// Sets `key` to `value` for `who` (an agent, by its name; none from a shell), and says so once
/// in `workspace`'s status bar, with undo: what it did, for the agent to hear, or why not.
pub fn set(
    key: &str,
    value: &str,
    who: Option<&str>,
    workspace: Option<&Entity<Workspace>>,
    cx: &mut App,
) -> Result<String, String> {
    let Some((said, was)) = apply(key, value, cx)? else {
        // As it is written, whatever words it was asked in (`true` for on).
        let now = listed(cx)
            .into_iter()
            .find(|entry| entry.key == key)
            .map_or_else(|| value.trim().into(), |entry| entry.value);
        return Ok(oyez_core::say!("{key} is {now} already: nothing changed"));
    };
    if let Some(workspace) = workspace {
        let shown = who.map_or_else(|| said.clone(), |who| format!("{who} {said}"));
        workspace.update(cx, |workspace, cx| workspace.said_set(shown, key.to_string(), was, cx));
    }
    Ok(said)
}

/// Answers `oyez settings` or an agent's tools over the socket: them listed, or one set. Its
/// change is said in the window of the vault it comes from (its pane's, else the one it names,
/// else the one shown), under the name of the agent in its pane, if any.
pub fn answer(asked: crate::socket_server::Asked, named: Option<&std::path::Path>, cx: &mut App) {
    use oyez_core::protocol::{Refusal, Reply, Request};
    let response = match asked.request() {
        Request::Set { key, value } => {
            let (who, workspace) = from(asked.origin(), named, cx);
            set(key, value, who.as_deref(), workspace.as_ref(), cx)
                .map(|text| Reply::Said { text })
                .map_err(Refusal::failed)
        }
        _ => Ok(Reply::Said { text: settable::to_json(&listed(cx)).to_string() }),
    };
    asked.answer(response);
}

/// Who a request comes from (its pane's agent, by name) and the workspace that says what it did.
fn from(
    origin: Option<&oyez_core::callers::Origin>,
    named: Option<&std::path::Path>,
    cx: &App,
) -> (Option<String>, Option<Entity<Workspace>>) {
    let Some(vaults) = cx.try_global::<crate::vaults::Vaults>() else { return (None, None) };
    // Both real paths already: the origin's as its pane was handed it, the one named as `serve` read it.
    let at = |path: Option<&std::path::Path>| path.and_then(|path| vaults.find(path)).and_then(|at| vaults.get(at));
    let open = at(origin.and_then(|origin| origin.vault.as_deref())).or_else(|| at(named)).or_else(|| vaults.shown());
    let Some(open) = open else { return (None, None) };
    let agent = origin.and_then(|origin| Some((origin.task.as_ref()?, origin.pane?)));
    let who = agent.and_then(|(task, pane)| open.model.read(cx).agents().read(cx).name_of(task, pane));
    (who, open.workspace.as_ref().map(|(_, workspace)| workspace.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use gpui::TestAppContext;

    fn table() -> Vec<Key> {
        keymap::effective(DEFAULTS, &[])
    }

    #[test]
    fn every_shortcut_a_click_changes_is_listed_with_its_keys_and_its_default() {
        let entries = shortcuts(&table());
        assert_eq!(entries.len(), ROWS.iter().filter(|row| row.command().is_some()).count());
        let clear = entries.iter().find(|entry| entry.key == "keys.ClearPane").unwrap();
        assert_eq!((clear.value.as_str(), clear.shown.as_deref()), ("cmd-k", Some("\u{2318}K")));
        assert_eq!(clear.name, "Clear the pane", "Settings' words");
        assert!(clear.choices.contains("default (\u{2318}K)"), "{}", clear.choices);
        assert!(!entries.iter().any(|entry| entry.key == "keys.Board1"), "a family's keys stay");
    }

    #[test]
    fn a_shortcut_takes_keys_as_settings_does_or_says_why_not() {
        let set = |key: &str, value: &str| set_shortcut(&[], &table(), key, value).unwrap();
        let changed = set("keys.SplitRight", "cmd-shift-s").unwrap().unwrap();
        assert_eq!(changed.to, [(Command::SplitRight, "cmd-shift-s".to_string())]);
        assert_eq!((changed.said.as_str(), changed.was.as_str()), ("set Split right to \u{21E7}\u{2318}S", "cmd-d"));
        let taken = set("keys.SplitRight", "cmd-k").unwrap_err();
        assert!(taken.contains("Clear the pane"), "another's where both work: {taken}");
        assert!(set("keys.SplitRight", "k").unwrap_err().contains("\u{2318}"), "a bare key would be typed");
        let garbled = set("keys.SplitRight", "cmd-").unwrap_err();
        assert!(garbled.contains("`cmd-`") && garbled.contains("cmd-shift-k"), "{garbled}");
        assert_eq!(set("keys.ClearPane", "default"), Ok(None), "its keys already: nothing");
        assert!(set("keys.Board1", "cmd-1").unwrap_err().contains("`keys.Board1`"), "a family's keys stay");
        assert!(set_shortcut(&[], &table(), "boards.fold_tests", "off").is_none(), "not a shortcut's");
    }

    #[test]
    fn a_shortcut_set_back_to_its_default_is_dropped_from_the_keys_you_chose() {
        let chosen = vec![(Command::ClearPane, "cmd-shift-l".to_string())];
        let table = keymap::effective(DEFAULTS, &chosen);
        let changed = set_shortcut(&chosen, &table, "keys.ClearPane", "default").unwrap().unwrap().unwrap();
        assert_eq!((changed.to, changed.was.as_str()), (Vec::new(), "cmd-shift-l"));
        assert_eq!(changed.said, "set Clear the pane to \u{2318}K");
        let taken = vec![(Command::SplitRight, "cmd-shift-s".to_string()), (Command::SplitDown, "cmd-d".to_string())];
        let table = keymap::effective(DEFAULTS, &taken);
        let refused = set_shortcut(&taken, &table, "keys.SplitRight", "default").unwrap().unwrap_err();
        assert!(refused.contains("Split down"), "its default another's since: {refused}");
    }

    #[gpui::test]
    fn a_setting_set_applies_at_once_and_is_written_as_settings_writes_it(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let file = dir.0.join("settings.json");
        cx.update(|cx| {
            crate::prefs::know(oyez_core::settings::Boards::default(), Some(file.clone()), cx);
            keymap::choose(Vec::new());
        });
        let said = cx.update(|cx| set("boards.fold_tests", "off", Some("Claude Code"), None, cx));
        assert_eq!(said.as_deref(), Ok("turned off Fold tests"));
        assert!(!cx.update(|cx| crate::prefs::boards(cx)).fold_tests, "at once");
        let said = cx.update(|cx| set("keys.SplitRight", "cmd-shift-s", None, None, cx));
        assert_eq!(said.as_deref(), Ok("set Split right to \u{21E7}\u{2318}S"));
        assert_eq!(keymap::chosen(), [(Command::SplitRight, "cmd-shift-s".to_string())], "bound at once");
        cx.run_until_parked();
        let kept = oyez_core::settings::load(&file).unwrap();
        assert!(!kept.boards.fold_tests, "written");
        assert_eq!(kept.keys, [("SplitRight".to_string(), "cmd-shift-s".to_string())]);
        let again = cx.update(|cx| set("boards.fold_tests", "no", None, None, cx)).unwrap();
        assert_eq!(again, "boards.fold_tests is off already: nothing changed");
        let refused = cx.update(|cx| set("agents.open_panes", "off", None, None, cx)).unwrap_err();
        assert!(refused.contains("Settings \u{203a} Agents"), "{refused}");
        assert!(cx.update(|cx| crate::prefs::agents(cx)).open_panes, "left as it was");
        let unknown = cx.update(|cx| set("sound", "on", None, None, cx)).unwrap_err();
        assert!(unknown.contains("`sound`"), "{unknown}");
        let listed = cx.update(|cx| listed(cx));
        let fold = listed.iter().find(|entry| entry.key == "boards.fold_tests").unwrap();
        assert_eq!(fold.value, "off", "listed as it stands");
        assert!(listed.iter().any(|entry| entry.key == "keys.SplitRight" && entry.value == "cmd-shift-s"));
        keymap::choose(Vec::new());
    }
}
