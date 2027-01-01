//! This Mac's settings as an agent reads and changes them (decisions.md §6 Settings, §10): `oyez
//! settings`, MCP `get_settings` and `update_settings`, through the running app, which writes
//! `settings.json` as Settings does. Each setting is listed with its value, its choices and
//! Settings' own words for it. An agent changes how oyez looks and behaves, never what agents are
//! allowed to do: that only you change, in Settings.

use crate::json::Json;
use crate::settings::{Agents, Boards, General};

/// The switches of Settings, as they stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub boards: Boards,
    pub agents: Agents,
    pub general: General,
}

/// A switch of Settings: its key, where it is, what it says, the setting it shows and sets, and
/// why only you set it, if only you do. Settings draws its switches from here, so what an agent
/// reads of one is what the page says.
pub struct Switch {
    /// As the file nests it: `boards.fold_tests`.
    pub key: &'static str,
    /// What the page calls it: `fold-tests`.
    pub id: &'static str,
    pub page: &'static str,
    pub section: &'static str,
    pub title: &'static str,
    /// What it does, said under it, as it is on (`true`) or off.
    pub note: fn(bool) -> Option<&'static str>,
    /// Why only you change it, in Settings; `None`: an agent may.
    pub yours: Option<&'static str>,
    pub on: fn(&Switches) -> bool,
    pub set: fn(&mut Switches, bool),
}

/// Why an agent never changes a setting that limits agents.
const LIMITS: &str = "an agent never lifts its own limits";

/// Every switch of Settings, page by page, section by section.
pub const SWITCHES: [Switch; 9] = [
    Switch {
        key: "general.check_updates",
        id: "check-updates",
        page: "General",
        section: "updates",
        title: "Check for updates automatically",
        note: |on| {
            Some(match on {
                true => {
                    "oyez looks for a new version at launch, then every hour. Once a day it sends the version you \
                     run, and nothing else."
                }
                false => {
                    "oyez does not look for new versions on its own, so you may miss a security fix. Check for \
                     updates, in the oyez menu, still looks."
                }
            })
        },
        yours: Some("off, you may miss a security fix"),
        on: |now| now.general.check_updates,
        set: |now, on| now.general.check_updates = on,
    },
    Switch {
        key: "agents.open_panes",
        id: "agents-open-panes",
        page: "Agents",
        section: "panes",
        title: "Agents open panes",
        note: |_| {
            Some(
                "Agents open a pane beside theirs to run a build, a server or a prompt you type into. Off: they run \
                 commands in their own shell, from their next session.",
            )
        },
        yours: Some(LIMITS),
        on: |now| now.agents.open_panes,
        set: |now, on| now.agents.open_panes = on,
    },
    Switch {
        key: "agents.back_at_launch",
        id: "agents-back-at-launch",
        page: "Agents",
        section: "panes",
        title: "Bring agents back at launch",
        note: |_| {
            Some(
                "Each agent in a pane when oyez quit starts again in it, waiting on you. Off: each comes back when \
                 you open its task.",
            )
        },
        yours: Some("whether agents start on their own is yours to say"),
        on: |now| now.agents.back_at_launch,
        set: |now, on| now.agents.back_at_launch = on,
    },
    Switch {
        key: "boards.show_ids",
        id: "show-ids",
        page: "Boards",
        section: "cards",
        title: "Show task ids on cards",
        note: |_| Some("Under each title, in grey. Off: under the pointer and on the selected card."),
        yours: None,
        on: |now| now.boards.show_ids,
        set: |now, on| now.boards.show_ids = on,
    },
    Switch {
        key: "boards.confirm_hooks",
        id: "confirm-hooks",
        page: "Boards",
        section: "status changes",
        title: "Confirm before hooks run",
        note: |_| {
            Some(
                "Lists the hooks a move will run and asks first. Off: they just run. A failing hook still stops the \
                 move.",
            )
        },
        // Off, every hook runs unasked: as much as trusting each, which is yours (§11).
        yours: Some(LIMITS),
        on: |now| now.boards.confirm_hooks,
        set: |now, on| now.boards.confirm_hooks = on,
    },
    Switch {
        key: "boards.open_layout",
        id: "open-layout",
        page: "Boards",
        section: "status changes",
        title: "Open the column\u{2019}s layout when a task arrives",
        note: |_| {
            Some(
                "Review opens the task file and the diff side by side. Set per column from its \u{b7}\u{b7}\u{b7} menu.",
            )
        },
        yours: None,
        on: |now| now.boards.open_layout,
        set: |now, on| now.boards.open_layout = on,
    },
    Switch {
        key: "boards.since_you_looked",
        id: "since-you-looked",
        page: "Boards",
        section: "diff",
        title: "Open on what changed since you looked",
        note: |_| Some("Off: on the whole branch. The diff\u{2019}s header switches between them either way."),
        yours: None,
        on: |now| now.boards.since_you_looked,
        set: |now, on| now.boards.since_you_looked = on,
    },
    Switch {
        key: "boards.fold_tests",
        id: "fold-tests",
        page: "Boards",
        section: "diff",
        title: "Fold tests",
        note: |_| None,
        yours: None,
        on: |now| now.boards.fold_tests,
        set: |now, on| now.boards.fold_tests = on,
    },
    Switch {
        key: "boards.fold_generated",
        id: "fold-generated",
        page: "Boards",
        section: "diff",
        title: "Fold generated files and lockfiles",
        note: |_| None,
        yours: None,
        on: |now| now.boards.fold_generated,
        set: |now, on| now.boards.fold_generated = on,
    },
];

/// The switch of `key`.
pub fn switch(key: &str) -> Option<&'static Switch> {
    SWITCHES.iter().find(|switch| switch.key == key)
}

/// A setting as an agent reads it: its key, its value (and the value as oyez shows it, `⌘K`, when
/// that differs), what it takes, Settings' words for it, and why only you change it, if so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    pub shown: Option<String>,
    pub choices: String,
    pub page: String,
    pub name: String,
    pub note: Option<String>,
    pub yours: Option<String>,
}

/// What a switch takes.
pub const ON_OFF: &str = "on or off";

/// A switch's value as written: `on` or `off`.
pub fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// A switch's value as given: on or off, and the words a person would use for them.
pub fn flag(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "on" | "true" | "yes" => Some(true),
        "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Why only you change `title`, and where: `<title> is yours to change, in Settings › <page>: <why>`.
pub fn only_you(title: &str, page: &str, why: &str) -> String {
    say!("{title} is yours to change, in Settings \u{203a} {page}: {why}")
}

/// Every switch, as it stands.
pub fn switches(now: &Switches) -> Vec<Entry> {
    SWITCHES
        .iter()
        .map(|switch| {
            let on = (switch.on)(now);
            Entry {
                key: switch.key.into(),
                value: on_off(on).into(),
                shown: None,
                choices: ON_OFF.into(),
                page: switch.page.into(),
                name: switch.title.into(),
                note: (switch.note)(on).map(String::from),
                yours: switch.yours.map(|why| only_you(switch.title, switch.page, why)),
            }
        })
        .collect()
}

/// A change to make, and what it is, as the status bar and the agent hear it (`turned off Fold
/// tests`); with the value it had, to undo it. `None` for a setting already so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed<T> {
    pub to: T,
    pub said: String,
    pub was: String,
}

/// A setting set among those of a kind (the switches, the shortcuts): `None` when the key is
/// none of theirs; refused, saying why; `Ok(None)` when it is so already.
pub type Set<T> = Option<Result<Option<Changed<T>>, String>>;

/// `key` set to `value` among the switches: refused when only you set it or `value` is not on or
/// off.
pub fn set_switch(now: &Switches, key: &str, value: &str) -> Set<Switches> {
    let switch = switch(key)?;
    if let Some(why) = switch.yours {
        return Some(Err(only_you(switch.title, switch.page, why)));
    }
    let Some(on) = flag(value) else {
        return Some(Err(say!("`{value}` is not something {key} takes: {ON_OFF}")));
    };
    let was = (switch.on)(now);
    if was == on {
        return Some(Ok(None));
    }
    let mut to = *now;
    (switch.set)(&mut to, on);
    let said = say!("turned {} {}", on_off(on), switch.title);
    Some(Ok(Some(Changed { to, said, was: on_off(was).into() })))
}

/// Said of a key no setting has.
pub fn unknown(key: &str) -> String {
    say!(
        "oyez has no setting `{key}`: its settings are general.*, agents.*, boards.* and keys.* (a shortcut, by its \
         command), each listed with what it takes"
    )
}

/// The entries `key` asks for: all of them, one by its key, or a page's by what starts theirs
/// (`boards`, `keys`). One that names none is refused.
pub fn pick(entries: Vec<Entry>, key: Option<&str>) -> Result<Vec<Entry>, String> {
    let Some(key) = key.map(str::trim).filter(|key| !key.is_empty()) else { return Ok(entries) };
    let prefix = format!("{}.", key.trim_end_matches('.'));
    let picked: Vec<Entry> =
        entries.into_iter().filter(|entry| entry.key == key || entry.key.starts_with(&prefix)).collect();
    if picked.is_empty() { Err(unknown(key)) } else { Ok(picked) }
}

impl Entry {
    pub fn to_json(&self) -> Json {
        let mut fields = vec![("key", Json::str(&self.key)), ("value", Json::str(&self.value))];
        fields.extend(self.shown.as_ref().map(|shown| ("shown", Json::str(shown))));
        fields.extend([
            ("choices", Json::str(&self.choices)),
            ("page", Json::str(&self.page)),
            ("name", Json::str(&self.name)),
        ]);
        fields.extend(self.note.as_ref().map(|note| ("note", Json::str(note))));
        fields.extend(self.yours.as_ref().map(|yours| ("only_you", Json::str(yours))));
        Json::object(fields)
    }

    /// An entry as `to_json` wrote it; one without its key or value is none.
    pub fn from_json(json: &Json) -> Option<Entry> {
        let text = |key: &str| json.get(key).and_then(Json::as_str).map(String::from);
        Some(Entry {
            key: text("key")?,
            value: text("value")?,
            shown: text("shown"),
            choices: text("choices").unwrap_or_default(),
            page: text("page").unwrap_or_default(),
            name: text("name").unwrap_or_default(),
            note: text("note"),
            yours: text("only_you"),
        })
    }
}

/// The entries, as the app sends them and `--json` prints them.
pub fn to_json(entries: &[Entry]) -> Json {
    Json::Array(entries.iter().map(Entry::to_json).collect())
}

/// The entries the app sent.
pub fn from_json(text: &str) -> Result<Vec<Entry>, String> {
    let json = Json::parse(text).map_err(|e| say!("oyez answered what this oyez cannot read ({e}): update oyez"))?;
    Ok(json.as_array().unwrap_or_default().iter().filter_map(Entry::from_json).collect())
}

/// The entries as `oyez settings` prints them, a line each: the key, the value as oyez shows it,
/// its name; `only you` after one an agent cannot change. In columns.
pub fn text(entries: &[Entry]) -> String {
    let value = |entry: &Entry| entry.shown.clone().unwrap_or_else(|| entry.value.clone());
    let key_width = entries.iter().map(|entry| entry.key.chars().count()).max().unwrap_or(0);
    let value_width = entries.iter().map(|entry| value(entry).chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    for entry in entries {
        let (key, value) = (&entry.key, value(entry));
        let yours = if entry.yours.is_some() { " \u{b7} only you, in Settings" } else { "" };
        out.push_str(&format!("{key:key_width$}  {value:value_width$}  {}{yours}\n", entry.name));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_is_listed_with_its_value_its_choices_and_settings_words() {
        let now = Switches { boards: Boards { fold_tests: false, ..Boards::default() }, ..Switches::default() };
        let entries = switches(&now);
        assert_eq!(entries.len(), SWITCHES.len());
        let fold = entries.iter().find(|entry| entry.key == "boards.fold_tests").unwrap();
        assert_eq!((fold.value.as_str(), fold.choices.as_str(), fold.name.as_str()), ("off", ON_OFF, "Fold tests"));
        assert_eq!(fold.yours, None, "an agent may");
        let ids = entries.iter().find(|entry| entry.key == "boards.show_ids").unwrap();
        assert_eq!(
            ids.note.as_deref(),
            Some("Under each title, in grey. Off: under the pointer and on the selected card.")
        );
        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        let mut unique = keys.clone();
        unique.dedup();
        assert_eq!(keys, unique, "each once");
    }

    #[test]
    fn what_limits_agents_and_the_update_check_are_yours_and_said_so_with_where() {
        let now = Switches::default();
        for key in ["agents.open_panes", "agents.back_at_launch", "boards.confirm_hooks", "general.check_updates"] {
            let refused = set_switch(&now, key, "off").unwrap().unwrap_err();
            let page = switch(key).unwrap().page;
            assert!(refused.contains(&format!("in Settings \u{203a} {page}")), "{key}: {refused}");
            let listed = switches(&now).into_iter().find(|entry| entry.key == key).unwrap();
            assert_eq!(listed.yours.as_deref(), Some(refused.as_str()), "listed as only yours, the same words");
        }
        assert!(set_switch(&now, "agents.open_panes", "on").unwrap().unwrap_err().contains(LIMITS), "either way");
        let updates = set_switch(&now, "general.check_updates", "off").unwrap().unwrap_err();
        assert!(updates.contains("security fix"), "{updates}");
    }

    #[test]
    fn a_switch_set_changes_it_alone_and_says_what_it_did_and_what_it_was() {
        let now = Switches::default();
        let changed = set_switch(&now, "boards.fold_tests", "off").unwrap().unwrap().unwrap();
        assert_eq!(changed.to, Switches { boards: Boards { fold_tests: false, ..Boards::default() }, ..now });
        assert_eq!((changed.said.as_str(), changed.was.as_str()), ("turned off Fold tests", "on"));
        assert_eq!(set_switch(&now, "boards.fold_tests", " On ").unwrap(), Ok(None), "already so: nothing");
        assert!(set_switch(&now, "keys.ClearPane", "cmd-k").is_none(), "not a switch's");
    }

    #[test]
    fn a_value_a_switch_does_not_take_is_refused_naming_what_it_takes() {
        let refused = set_switch(&Switches::default(), "boards.show_ids", "maybe").unwrap().unwrap_err();
        assert!(refused.contains("`maybe`") && refused.contains(ON_OFF), "{refused}");
        for (said, on) in [("on", true), ("OFF", false), ("true", true), ("no", false)] {
            assert_eq!(flag(said), Some(on), "{said}");
        }
    }

    #[test]
    fn one_setting_or_a_page_of_them_is_picked_and_a_key_none_has_names_them_all() {
        let all = switches(&Switches::default());
        assert_eq!(pick(all.clone(), None).unwrap().len(), all.len());
        assert_eq!(pick(all.clone(), Some("boards.fold_tests")).unwrap()[0].key, "boards.fold_tests");
        assert_eq!(pick(all.clone(), Some("agents")).unwrap().len(), 2, "a page's");
        let refused = pick(all, Some("sound")).unwrap_err();
        assert!(refused.contains("`sound`") && refused.contains("keys.*"), "{refused}");
    }

    #[test]
    fn entries_go_over_the_socket_and_back_as_they_were() {
        let mut entries = switches(&Switches::default());
        entries.push(Entry {
            key: "keys.ClearPane".into(),
            value: "cmd-k".into(),
            shown: Some("\u{2318}K".into()),
            choices: "keys".into(),
            page: "Shortcuts".into(),
            name: "Clear the pane".into(),
            note: None,
            yours: None,
        });
        assert_eq!(from_json(&to_json(&entries).to_string()).unwrap(), entries);
        let printed = text(&entries[entries.len() - 2..]);
        assert_eq!(
            printed,
            "boards.fold_generated  on  Fold generated files and lockfiles\nkeys.ClearPane         \u{2318}K  Clear the pane\n"
        );
        assert!(text(&entries[..1]).ends_with("Check for updates automatically \u{b7} only you, in Settings\n"));
    }
}
