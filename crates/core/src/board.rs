//! A board's `board.yml`: its columns and lifecycle hooks (decisions.md §4, §11).

use std::ops::Range;

use crate::space::Preset;
use crate::task::EditError;
use crate::task::frontmatter::{self, Value};
use crate::text::{line_ending, lines_from, splice};
use crate::yaml::{self, Entry, Item, Node, ParseError, error};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardConfig {
    /// Column names, in order. A task's `status` names one of them.
    pub columns: Vec<String>,
    /// The hooks to run when a task lands in a status, in order (`hooks.on_status`).
    pub on_status: Vec<(String, Vec<Hook>)>,
    /// Keys under `hooks:` oyez does not run (`on_open`), each with its line: said, never
    /// refused, so a board keeps its columns whatever its hooks say.
    pub unknown_hooks: Vec<(String, usize)>,
    /// Hooks that cannot run (a `name` with no `cmd`), each with its line and why: said, the
    /// others kept.
    pub bad_hooks: Vec<(usize, String)>,
    /// Each column's layout as `layouts:` says it (`None`: none); not said at all, the defaults.
    pub layouts: Option<Vec<(String, Option<Preset>)>>,
    /// Layouts named that are none, each with its line and why: said, read as none.
    pub bad_layouts: Vec<(usize, String)>,
    /// Each column's state as `states:` writes it, in its order (`None`: one that is not a
    /// state); a column it does not name has its state from its name and place.
    pub states: Vec<(String, Option<ColumnState>)>,
    /// States written that are none, each with its line and why: said, read as not written.
    pub bad_states: Vec<(usize, String)>,
}

/// Where a column is in the work (decisions.md §4): each column is not started, started, done
/// or canceled; done and canceled are both finished, and only done counts as shipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnState {
    NotStarted,
    Started,
    Done,
    Canceled,
}

impl ColumnState {
    /// Every state, in the order the work goes.
    pub const ALL: [ColumnState; 4] =
        [ColumnState::NotStarted, ColumnState::Started, ColumnState::Done, ColumnState::Canceled];

    /// As `board.yml` writes it: `not-started`.
    pub fn name(self) -> &'static str {
        match self {
            ColumnState::NotStarted => "not-started",
            ColumnState::Started => "started",
            ColumnState::Done => "done",
            ColumnState::Canceled => "canceled",
        }
    }

    /// As a person reads it: `not started`.
    pub fn title(self) -> &'static str {
        match self {
            ColumnState::NotStarted => "not started",
            state => state.name(),
        }
    }

    /// A state as written, read kindly: any case, a space or `_` for the `-`, `cancelled`.
    pub fn parse(written: &str) -> Option<ColumnState> {
        let written = written.trim().to_lowercase().replace([' ', '_'], "-");
        let written = if written == "cancelled" { "canceled" } else { written.as_str() };
        ColumnState::ALL.into_iter().find(|state| state.name() == written)
    }

    /// Done or canceled: the work there is over, its tasks quiet.
    pub fn is_finished(self) -> bool {
        matches!(self, ColumnState::Done | ColumnState::Canceled)
    }
}

/// How a column's state is drawn (`oyez-board`): before its name in its header, and as the dot of
/// a card in it while no agent is live there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pie {
    /// Not started: an empty ring.
    Empty,
    /// Started: a ring filled `filled / of`.
    Share { filled: usize, of: usize },
    /// Done: full.
    Full,
    /// Canceled: a ring struck through.
    Struck,
}

impl Pie {
    /// How much of it is filled, 0 to 1.
    pub fn share(self) -> f32 {
        match self {
            Pie::Empty | Pie::Struck => 0.0,
            Pie::Share { filled, of } => filled as f32 / of.max(1) as f32,
            Pie::Full => 1.0,
        }
    }
}

/// Names that say a column is canceled, wherever it sits.
const CANCELED_NAMES: [&str; 2] = ["canceled", "cancelled"];
/// Names that say a column is started, even first on its board.
const STARTED_NAMES: [&str; 3] = ["ongoing", "in-progress", "doing"];
/// Names that say a column is not started, wherever it sits.
const NOT_STARTED_NAMES: [&str; 3] = ["backlog", "todo", "triage"];

impl Default for BoardConfig {
    /// A board with no `board.yml`, or none that says otherwise.
    fn default() -> BoardConfig {
        BoardConfig {
            // `ongoing`, not `in-progress`: shorter (David, 9 December 2026).
            columns: ["todo", "ongoing", "review", "done"].map(String::from).to_vec(),
            on_status: Vec::new(),
            unknown_hooks: Vec::new(),
            bad_hooks: Vec::new(),
            layouts: None,
            bad_layouts: Vec::new(),
            states: Vec::new(),
            bad_states: Vec::new(),
        }
    }
}

impl BoardConfig {
    /// The layout a task landing in `column` is arranged in, if `layouts:` gives it one: none by
    /// default (David, 6 December 2026).
    pub fn layout_of(&self, column: &str) -> Option<Preset> {
        let layouts = self.layouts.as_deref().unwrap_or_default();
        layouts.iter().find(|(named, _)| named == column).and_then(|(_, layout)| *layout)
    }

    /// Every column's layout as `layouts:` would write it.
    fn layouts_said(&self) -> Vec<(String, Option<Preset>)> {
        self.layouts.clone().unwrap_or_default()
    }

    /// Each column's state, in its order: as `states:` writes it, else from its name and place.
    /// A name says canceled (`canceled`), started (`ongoing`, `in-progress`, `doing`), not started
    /// (`backlog`, `todo`, `triage`) or done (`done`); the last column not canceled is done; the
    /// first is not started; any other is started.
    pub fn states(&self) -> Vec<ColumnState> {
        let written = |column: &str| {
            let said = self.states.iter().find(|(named, _)| named == column);
            said.and_then(|(_, state)| *state)
        };
        let mut states: Vec<Option<ColumnState>> = self
            .columns
            .iter()
            .map(|column| {
                let name = column.trim().to_lowercase();
                written(column).or_else(|| CANCELED_NAMES.contains(&name.as_str()).then_some(ColumnState::Canceled))
            })
            .collect();
        // The last column that is not canceled, unless it says what it is.
        if let Some(last) = states.iter().rposition(|state| *state != Some(ColumnState::Canceled)) {
            states[last] = states[last].or(Some(ColumnState::Done));
        }
        let by_name = |at: usize| {
            let name = self.columns[at].trim().to_lowercase();
            match name.as_str() {
                "done" => ColumnState::Done,
                name if STARTED_NAMES.contains(&name) => ColumnState::Started,
                name if NOT_STARTED_NAMES.contains(&name) || at == 0 => ColumnState::NotStarted,
                _ => ColumnState::Started,
            }
        };
        states.into_iter().enumerate().map(|(at, state)| state.unwrap_or_else(|| by_name(at))).collect()
    }

    /// Each column's pie, in its order.
    /// A started column is filled by its place among the board's started columns only: the kth of
    /// n is `k / (n + 1)`, so each step is the same share and none is full, full being done.
    pub fn pies(&self) -> Vec<Pie> {
        let states = self.states();
        let of = states.iter().filter(|state| **state == ColumnState::Started).count() + 1;
        let mut filled = 0;
        states
            .into_iter()
            .map(|state| match state {
                ColumnState::NotStarted => Pie::Empty,
                ColumnState::Started => {
                    filled += 1;
                    Pie::Share { filled, of }
                }
                ColumnState::Done => Pie::Full,
                ColumnState::Canceled => Pie::Struck,
            })
            .collect()
    }

    /// The state of `column`: not started for one this board does not have.
    pub fn state_of(&self, column: &str) -> ColumnState {
        let at = self.columns.iter().position(|named| named == column);
        at.map_or(ColumnState::NotStarted, |at| self.states()[at])
    }

    /// Whether a task in `column` is finished: done or canceled, its dot quiet (§7).
    pub fn is_finished(&self, column: &str) -> bool {
        self.state_of(column).is_finished()
    }

    /// The columns whose tasks shipped: the done ones, never canceled (a release, the timeline).
    pub fn done_columns(&self) -> Vec<&str> {
        self.columns_where(|state| state == ColumnState::Done)
    }

    /// The finished columns, done or canceled: read once for a walk over a board's tasks.
    pub fn finished_columns(&self) -> Vec<&str> {
        self.columns_where(ColumnState::is_finished)
    }

    fn columns_where(&self, wanted: impl Fn(ColumnState) -> bool) -> Vec<&str> {
        let states = self.states();
        let kept = self.columns.iter().zip(states).filter(|(_, state)| wanted(*state));
        kept.map(|(column, _)| column.as_str()).collect()
    }

    pub fn from_raw(raw: &str) -> Result<BoardConfig, ParseError> {
        let lines: Vec<_> = lines_from(raw, 0).enumerate().map(|(i, line)| (i + 1, line)).collect();
        let mut config = BoardConfig::default();
        for entry in yaml::parse_config(&lines)? {
            match (entry.key.as_str(), entry.value) {
                ("columns", Node::List(columns)) => {
                    if columns.is_empty() {
                        return Err(error(entry.line, &say!("a board needs at least one column")));
                    }
                    for (i, column) in columns.iter().enumerate() {
                        if column.trim().is_empty() || column.contains(['\n', '\r']) {
                            return Err(error(entry.line, &say!("a column name is one non-empty line")));
                        }
                        if columns[..i].contains(column) {
                            return Err(error(entry.line, &say!("column `{column}` appears twice")));
                        }
                    }
                    config.columns = columns;
                }
                ("columns", _) => return Err(error(entry.line, &say!("`columns` is a list, like `[todo, done]`"))),
                ("hooks", Node::Map(hooks)) => {
                    for hook in hooks {
                        match (hook.key.as_str(), hook.value) {
                            ("on_status", Node::Map(statuses)) => {
                                for status in statuses {
                                    let commands = hooks_of(status.value, Keys::Board, &mut config.bad_hooks)
                                        .ok_or_else(|| {
                                            error(status.line, &say!("a status's hooks are a list of commands"))
                                        })?;
                                    config.on_status.push((status.key, commands));
                                }
                            }
                            ("on_status", _) => {
                                return Err(error(hook.line, &say!("`on_status` maps a status to its commands")));
                            }
                            (unknown, _) => config.unknown_hooks.push((unknown.to_string(), hook.line)),
                        }
                    }
                }
                ("hooks", _) => return Err(error(entry.line, &say!("`hooks` holds keys like `on_status`"))),
                ("layouts", Node::Map(columns)) => {
                    let mut layouts = Vec::new();
                    for column in columns {
                        let layout = match column.value {
                            Node::Text(name) if name.is_empty() || name == "none" => None,
                            Node::Text(name) => Preset::parse(&name).or_else(|| {
                                let why = say!("`{name}` is no layout: review, agent-task or none");
                                config.bad_layouts.push((column.line, why));
                                None
                            }),
                            _ => return Err(error(column.line, &say!("a column's layout is one name, like `review`"))),
                        };
                        layouts.push((column.key, layout));
                    }
                    config.layouts = Some(layouts);
                }
                ("layouts", Node::Text(text)) if text.is_empty() => config.layouts = Some(Vec::new()),
                ("layouts", _) => return Err(error(entry.line, &say!("`layouts` maps a column to its layout"))),
                // Read forgivingly: a state written as none can be is said, and read as not written;
                // the board keeps its columns and everything else.
                ("states", Node::Map(columns)) => {
                    for column in columns {
                        let why = match column.value {
                            Node::Text(name) => match ColumnState::parse(&name) {
                                Some(state) => {
                                    config.states.push((column.key, Some(state)));
                                    continue;
                                }
                                None => say!("`{name}` is no state: not-started, started, done or canceled"),
                            },
                            _ => say!("a column's state is one word, like `done`"),
                        };
                        config.bad_states.push((column.line, why));
                        config.states.push((column.key, None));
                    }
                }
                ("states", Node::Text(text)) if text.is_empty() => {}
                ("states", _) => config.bad_states.push((entry.line, say!("`states` maps a column to its state"))),
                _ => {}
            }
        }
        Ok(config)
    }
}

/// A hook: the command it runs, a name to say it by (`merge into main`), when it has one, and
/// where it runs and for which tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hook {
    pub name: Option<String>,
    pub cmd: String,
    pub scope: Scope,
}

/// Where a hook runs and for which tasks (`in:`, `once:`, `tags:`, decisions.md §11): none of
/// them, in every repo of every task, as before they were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// `in:`: only in these repos' copies, by address (`github.com/acme/api`).
    pub only_in: Option<Vec<String>>,
    /// `once: true`: one time, in the task's folder, whatever its repos.
    pub once: bool,
    /// `tags:`: only for tasks with one of them, in any case; none, every task.
    pub tags: Vec<String>,
    /// The line of its `in:`, where `oyez check` says a repo it names is not the vault's.
    pub in_line: usize,
}

impl Scope {
    /// Whether it says none of them: every repo of every task.
    pub fn is_everywhere(&self) -> bool {
        self.only_in.is_none() && !self.once && self.tags.is_empty()
    }

    /// Where and for which tasks, as a confirmation says it after the hook's place, each its
    /// own: `in oyez, oyez-site`, `once`, `tagged release or beta`; none said, nothing.
    pub fn words(&self) -> Vec<String> {
        let name = |repo: &String| repo.rsplit('/').next().unwrap_or(repo).to_string();
        let only_in =
            self.only_in.iter().map(|repos| format!("in {}", repos.iter().map(name).collect::<Vec<_>>().join(", ")));
        let once = self.once.then(|| "once".to_string());
        let tags = (!self.tags.is_empty()).then(|| format!("tagged {}", self.tags.join(" or ")));
        only_in.chain(once).chain(tags).collect()
    }
}

impl Hook {
    /// What trusting it trusts (`hook_trust`): the whole hook as written, where it runs and for
    /// which tasks with its command, so a change to any of them asks again. One that says none of
    /// them is its command alone, trusted as it was before they were.
    pub fn trusted_as(&self) -> String {
        let scope = &self.scope;
        if scope.is_everywhere() {
            return self.cmd.clone();
        }
        // Apart from its command by a character no board.yml writes.
        let mut said = self.cmd.clone();
        if let Some(repos) = &scope.only_in {
            said.push_str(&format!("\u{0}in: {}", repos.join(", ")));
        }
        if scope.once {
            said.push_str("\u{0}once: true");
        }
        if !scope.tags.is_empty() {
            said.push_str(&format!("\u{0}tags: {}", scope.tags.join(", ")));
        }
        said
    }

    /// How it is said, on one line: its name, else its command, its first line and `…` when it
    /// has more.
    pub fn title(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let mut lines = self.cmd.lines().map(str::trim_end).filter(|line| !line.trim().is_empty());
        let first = lines.next().unwrap_or_default();
        if lines.next().is_some() { format!("{first} \u{2026}") } else { first.to_string() }
    }

    /// Its command as written, less its last line breaks (a `|` block ends with one): what is
    /// shown of it, every line.
    pub fn written(&self) -> &str {
        self.cmd.trim_end_matches(['\n', '\r'])
    }
}

/// What a hook written as keys may say besides its `name` and `cmd`: a board's, where it runs and
/// for which tasks; a repo's setup command, nothing (it runs in its repo's copy).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keys {
    Board,
    Setup,
}

/// A list of hooks as written (`[a, b]`, one command, or `- ` items, plain or as keys); the ones
/// that cannot run kept in `bad`. None when it is keys, not a list.
pub(crate) fn hooks_of(value: Node, keys: Keys, bad: &mut Vec<(usize, String)>) -> Option<Vec<Hook>> {
    let plain = |cmd: String| Hook { name: None, cmd, scope: Scope::default() };
    Some(match value {
        Node::List(commands) => commands.into_iter().map(plain).collect(),
        Node::Text(command) if command.is_empty() => Vec::new(),
        Node::Text(command) => vec![plain(command)],
        Node::Items(items) => items
            .into_iter()
            .filter_map(|item| match item {
                Item::Text(cmd) => Some(plain(cmd)),
                Item::Map(fields) => hook_of(&fields, keys, bad),
            })
            .collect(),
        Node::Map(_) => return None,
    })
}

/// A hook written as keys: `cmd`, a `name` to say it by, and on a board where it runs and for
/// which tasks (`scope_of`). One with no `cmd`, a key it does not know, or where or for which
/// tasks said wrongly, is kept in `bad` with its line and why, and left out: run anywhere else, a
/// hook may do what it must not (a push from the wrong repo), and left out it is said.
fn hook_of(fields: &[Entry], keys: Keys, bad: &mut Vec<(usize, String)>) -> Option<Hook> {
    let text = |key: &str| match fields.iter().find(|entry| entry.key == key).map(|entry| &entry.value) {
        Some(Node::Text(text)) if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    };
    let line = fields.first().map_or(0, |entry| entry.line);
    let known = |key: &str| match keys {
        Keys::Board => matches!(key, "name" | "cmd" | "in" | "once" | "tags"),
        Keys::Setup => matches!(key, "name" | "cmd"),
    };
    if let Some(odd) = fields.iter().find(|entry| !known(&entry.key)) {
        let has = match keys {
            Keys::Board => "`name`, `cmd`, `in`, `once` and `tags`",
            Keys::Setup => "`name` and `cmd`",
        };
        bad.push((odd.line, say!("`{}` is not part of a hook (it has {has})", odd.key)));
        return None;
    }
    let name = text("name");
    let Some(cmd) = text("cmd") else {
        let said = name.map_or(say!("a hook"), |name| say!("a hook named `{name}`"));
        bad.push((line, say!("{said} has no `cmd` to run")));
        return None;
    };
    let hook = Hook { name, cmd, scope: Scope::default() };
    match scope_of(fields, &hook.title(), line) {
        Ok(scope) => Some(Hook { scope, ..hook }),
        Err(said) => {
            bad.push(said);
            None
        }
    }
}

/// Where a hook written as `fields` runs and for which tasks, its title `title` and its first
/// line `line`; or what is wrong, with its line.
fn scope_of(fields: &[Entry], title: &str, line: usize) -> Result<Scope, (usize, String)> {
    let field = |key: &str| fields.iter().find(|entry| entry.key == key);
    // A list as written: `[a, b]`, one `- ` item a line, or one word.
    let words = |entry: &Entry| match &entry.value {
        Node::List(items) => Some(items.clone()),
        Node::Text(text) if text.trim().is_empty() => Some(Vec::new()),
        Node::Text(text) => Some(vec![text.clone()]),
        Node::Items(_) | Node::Map(_) => None,
    };
    let mut scope = Scope::default();
    if let Some(entry) = field("in") {
        let named = words(entry).ok_or_else(|| (entry.line, say!("`in` is a repo, or a list of them")))?;
        let mut repos: Vec<String> = Vec::new();
        for repo in named.iter().filter(|repo| !repo.trim().is_empty()) {
            let Some(address) = crate::task_folder::normalize(repo) else {
                let why = say!("`{}` is not a repo's address: write it like github.com/acme/api", repo.trim());
                return Err((entry.line, why));
            };
            if !repos.contains(&address) {
                repos.push(address);
            }
        }
        if repos.is_empty() {
            return Err((entry.line, say!("`in` names no repo: write it like github.com/acme/api")));
        }
        (scope.only_in, scope.in_line) = (Some(repos), entry.line);
    }
    if let Some(entry) = field("once") {
        scope.once = match &entry.value {
            Node::Text(said) if said.trim() == "true" => true,
            Node::Text(said) if said.trim() == "false" => false,
            _ => return Err((entry.line, say!("`once` is true or false"))),
        };
    }
    if scope.once && scope.only_in.is_some() {
        return Err((line, say!("`{title}` says both `in` and `once`: one or the other")));
    }
    if let Some(entry) = field("tags") {
        let written = words(entry).ok_or_else(|| (entry.line, say!("`tags` is a list of words, like `[release]`")))?;
        scope.tags = crate::tags::words(written.iter().map(String::as_str)).into_iter().map(String::from).collect();
        if scope.tags.is_empty() {
            let why =
                say!("`tags` names no tag: write them without `#`, like `tags: [release]` (a `#` starts a comment)");
            return Err((entry.line, why));
        }
    }
    Ok(scope)
}

/// `raw` (a `board.yml`) with column `from` named `to`, where its name is written: its entry in
/// `columns:` and its key under `hooks.on_status`. Nothing else changes; a name another column has,
/// or one that is empty or not one line, is refused.
pub fn rename_column(raw: &str, from: &str, to: &str) -> Result<String, EditError> {
    let config = read(raw)?;
    let to = to.trim();
    known(&config, from)?;
    if to.is_empty() || to.contains(['\n', '\r']) {
        return Err(EditError::Invalid(say!("a column's name is one line, not empty")));
    }
    if config.columns.iter().any(|column| column == to) {
        return Err(EditError::Invalid(say!("this board already has a column `{to}`")));
    }
    let renamed = |name: &String| if name == from { to.to_string() } else { name.clone() };
    let columns: Vec<String> = config.columns.iter().map(renamed).collect();
    let mut text = with_columns(raw, &columns)?;
    if let Some(status) = statuses(&text)?.into_iter().find(|status| status.key == from) {
        text = rename_key(&text, &status, from, to, "hooks")?;
    }
    let top = yaml::parse_config(&numbered(&text)).map_err(|e| invalid(&e))?;
    if let Some(layout) = under(&top, "layouts").into_iter().find(|entry| entry.key == from) {
        text = rename_key(&text, &layout, from, to, "layout")?;
    }
    let top = yaml::parse_config(&numbered(&text)).map_err(|e| invalid(&e))?;
    if let Some(state) = under(&top, "states").into_iter().find(|entry| entry.key == from) {
        text = rename_key(&text, &state, from, to, "state")?;
    }
    let on_status = config.on_status.iter().map(|(status, hooks)| (renamed(status), hooks.clone())).collect();
    let layouts = config
        .layouts
        .as_ref()
        .map(|layouts| layouts.iter().map(|(column, layout)| (renamed(column), *layout)).collect::<Vec<_>>());
    let states = config.states.iter().map(|(column, state)| (renamed(column), *state)).collect();
    let text = verified(text, &BoardConfig { columns, on_status, layouts, states, ..config.clone() })?;
    // A board on the defaults renaming its `review`: its layout said, so it keeps it.
    match (&config.layouts, config.layout_of(from)) {
        (None, Some(layout)) => set_layout(&text, to, Some(layout)),
        _ => Ok(text),
    }
}

/// `text` with the key of `entry` (`from`, plain or in quotes) written `to`; one written any other
/// way is left to a hand in board.yml.
fn rename_key(text: &str, entry: &Entry, from: &str, to: &str, what: &str) -> Result<String, EditError> {
    let line = lines_from(text, entry.span.start).next().expect("an entry has its key line");
    let indent = line.content.len() - line.content.trim_start().len();
    let written = &line.content[indent..];
    let length = [from.to_string(), format!("\"{from}\""), format!("'{from}'")]
        .into_iter()
        .find(|key| written.starts_with(key.as_str()) && written[key.len()..].starts_with(':'))
        .map(|key| key.len())
        .ok_or_else(|| EditError::Invalid(say!("the {what} of `{from}` is written in a way oyez does not edit")))?;
    let key = line.start + indent;
    Ok(splice(text, key..key + length, &frontmatter::scalar_text(to, false)))
}

/// `raw` (a `board.yml`) with `column`'s layout set to `layout` (`None`: none), in its line under
/// `layouts:`, or a line added there; a board that says none gets `layouts:` with the defaults it
/// had, so they stay.
pub fn set_layout(raw: &str, column: &str, layout: Option<Preset>) -> Result<String, EditError> {
    let config = read(raw)?;
    known(&config, column)?;
    let mut layouts = config.layouts_said();
    match layouts.iter_mut().find(|(named, _)| named == column) {
        Some(said) => said.1 = layout,
        None => layouts.push((column.to_string(), layout)),
    }
    let text = with_layouts(raw, &config, &layouts)?;
    verified(text, &BoardConfig { layouts: Some(layouts), ..config.clone() })
}

/// `raw` (a `board.yml`) with `column`'s state `state`, in its line under `states:`, or a line
/// added there. A state its name and place already give it is not written: its line goes, and
/// `states:` with it once it would hold nothing.
pub fn set_state(raw: &str, column: &str, state: ColumnState) -> Result<String, EditError> {
    let config = read(raw)?;
    known(&config, column)?;
    let others: Vec<_> = config.states.iter().filter(|(named, _)| named != column).cloned().collect();
    let unsaid = BoardConfig { states: others.clone(), ..config.clone() };
    let said = (unsaid.state_of(column) != state).then_some(state);
    let mut states = config.states.clone();
    match (states.iter().position(|(named, _)| named == column), said) {
        (Some(at), Some(state)) => states[at].1 = Some(state),
        (Some(at), None) => drop(states.remove(at)),
        (None, Some(state)) => states.push((column.to_string(), Some(state))),
        (None, None) => return Ok(raw.to_string()),
    }
    let text = with_state(raw, column, said)?;
    verified(text, &BoardConfig { states, ..config.clone() })
}

/// `raw` with `column`'s line under `states:` saying `state`, or gone (`None`), and the block with
/// it once it would hold nothing; a board without the block gets it last.
fn with_state(raw: &str, column: &str, state: Option<ColumnState>) -> Result<String, EditError> {
    let eol = line_ending(raw);
    let top = yaml::parse_config(&numbered(raw)).map_err(|e| invalid(&e))?;
    let entries = under(&top, "states");
    let line = |state: ColumnState, indent: &str| {
        format!("{indent}{}: {}{eol}", frontmatter::scalar_text(column, false), state.name())
    };
    let own = entries.iter().find(|entry| entry.key == column);
    let block = top.iter().find(|entry| entry.key == "states");
    Ok(match (state, own, block) {
        (Some(state), Some(entry), _) => {
            let value = Value::Text(state.name().into());
            frontmatter::replace(raw, &entry.key, &entry.span, &entry.layout, &value)
        }
        (Some(state), None, Some(block)) => {
            let end = entries.last().map_or(block.span.end, |entry| entry.span.end);
            splice(raw, end..end, &line(state, &indent_of(raw, &entries)))
        }
        (Some(state), None, None) => {
            let joined = if raw.is_empty() || raw.ends_with('\n') { "" } else { eol };
            format!("{raw}{joined}states:{eol}{}", line(state, "  "))
        }
        (None, Some(_), Some(block)) if entries.len() == 1 => splice(raw, block.span.clone(), ""),
        (None, Some(entry), _) => splice(raw, entry.span.clone(), ""),
        (None, None, _) => raw.to_string(),
    })
}

/// How a block's lines are indented in `raw`, as its first entry is; two spaces for one with none.
fn indent_of(raw: &str, entries: &[Entry]) -> String {
    let first = entries.first().and_then(|entry| lines_from(raw, entry.span.start).next());
    let indent = first.map(|line| &line.content[..line.content.len() - line.content.trim_start().len()]);
    indent.unwrap_or("  ").to_string()
}

/// The name a layout is written by.
fn layout_name(layout: Option<Preset>) -> &'static str {
    layout.map_or("none", Preset::name)
}

/// `raw` with `layouts:` saying `layouts`: each column's line changed only if its value is another,
/// a line added for a column not there yet, the block written last for a board without one.
fn with_layouts(raw: &str, config: &BoardConfig, layouts: &[(String, Option<Preset>)]) -> Result<String, EditError> {
    let eol = line_ending(raw);
    let top = yaml::parse_config(&numbered(raw)).map_err(|e| invalid(&e))?;
    let line = |column: &str, layout: Option<Preset>, indent: &str| {
        format!("{indent}{}: {}{eol}", frontmatter::scalar_text(column, false), layout_name(layout))
    };
    let Some(block) = top.iter().find(|entry| entry.key == "layouts") else {
        let joined = if raw.is_empty() || raw.ends_with('\n') { "" } else { eol };
        let lines: String = layouts.iter().map(|(column, layout)| line(column, *layout, "  ")).collect();
        return Ok(format!("{raw}{joined}layouts:{eol}{lines}"));
    };
    let said = config.layouts.clone().unwrap_or_default();
    let mut added = String::new();
    let entries = under(&top, "layouts");
    let indent = indent_of(raw, &entries);
    for (column, layout) in layouts {
        if !entries.iter().any(|entry| entry.key == *column) {
            added.push_str(&line(column, *layout, &indent));
        }
    }
    // New lines at the block's end first: the lines before it stay where they were read.
    let end = entries.last().map_or(block.span.end, |entry| entry.span.end);
    let mut text = splice(raw, end..end, &added);
    // Then each line whose value changes, from the last, so the spans before it hold.
    for entry in entries.iter().rev() {
        let wanted = layouts.iter().find(|(column, _)| *column == entry.key).map(|(_, layout)| *layout);
        let had = said.iter().find(|(column, _)| *column == entry.key).map(|(_, layout)| *layout);
        if let Some(layout) = wanted.filter(|wanted| Some(*wanted) != had) {
            let value = Value::Text(layout_name(layout).into());
            text = frontmatter::replace(&text, &entry.key, &entry.span, &entry.layout, &value);
        }
    }
    Ok(text)
}

/// `raw` (a `board.yml`) without column `name`: its entry in `columns:`, its hooks, its layout and
/// its state. A board's only done column is where a task is done (§9): it is never deleted, nor a
/// board's only column.
pub fn delete_column(raw: &str, name: &str) -> Result<String, EditError> {
    let config = read(raw)?;
    known(&config, name)?;
    if config.columns.len() == 1 || config.done_columns() == [name] {
        return Err(EditError::Invalid(say!("`{name}` is where a task is done: it stays")));
    }
    let columns: Vec<String> = config.columns.iter().filter(|column| *column != name).cloned().collect();
    let text = with_columns(raw, &columns)?;
    // Its hooks go; so do `on_status` and `hooks` once they would hold nothing, as an empty one
    // does not read as none.
    let top = yaml::parse_config(&numbered(&text)).map_err(|e| invalid(&e))?;
    let hooks = under(&top, "hooks");
    let statuses = under(&hooks, "on_status");
    let gone: Option<Range<usize>> = match statuses.iter().find(|status| status.key == name) {
        None => None,
        Some(status) if statuses.len() > 1 => Some(status.span.clone()),
        Some(_) if hooks.len() > 1 => hooks.iter().find(|entry| entry.key == "on_status").map(|e| e.span.clone()),
        Some(_) => top.iter().find(|entry| entry.key == "hooks").map(|e| e.span.clone()),
    };
    let text = match gone {
        Some(span) => splice(&text, span, ""),
        None => text,
    };
    // Its layout's line goes too (`layouts:` stays, even empty: it still says).
    let top = yaml::parse_config(&numbered(&text)).map_err(|e| invalid(&e))?;
    let text = match under(&top, "layouts").into_iter().find(|entry| entry.key == name) {
        Some(entry) => splice(&text, entry.span, ""),
        None => text,
    };
    // And its state's, `states:` with it once it would hold nothing.
    let text = with_state(&text, name, None)?;
    let on_status = config.on_status.iter().filter(|(status, _)| status != name).cloned().collect();
    let layouts = config
        .layouts
        .as_ref()
        .map(|layouts| layouts.iter().filter(|(column, _)| column != name).cloned().collect::<Vec<_>>());
    let states = config.states.iter().filter(|(column, _)| column != name).cloned().collect();
    verified(text, &BoardConfig { columns, on_status, layouts, states, ..config.clone() })
}

/// `raw` read as a board, or why it cannot be edited.
fn read(raw: &str) -> Result<BoardConfig, EditError> {
    BoardConfig::from_raw(raw).map_err(|e| invalid(&e))
}

fn invalid(e: &ParseError) -> EditError {
    EditError::Invalid(say!("board.yml cannot be read: {e}"))
}

fn known(config: &BoardConfig, column: &str) -> Result<(), EditError> {
    match config.columns.iter().any(|known| known == column) {
        true => Ok(()),
        false => Err(EditError::Invalid(say!("this board has no column `{column}`"))),
    }
}

fn numbered(text: &str) -> Vec<(usize, crate::text::Line<'_>)> {
    lines_from(text, 0).enumerate().map(|(i, line)| (i + 1, line)).collect()
}

/// `raw` with `columns:` saying `columns`, in its own layout; a board on the defaults gets it last.
fn with_columns(raw: &str, columns: &[String]) -> Result<String, EditError> {
    let value = Value::List(columns.to_vec());
    let top = yaml::parse_config(&numbered(raw)).map_err(|e| invalid(&e))?;
    Ok(match top.iter().find(|entry| entry.key == "columns") {
        Some(entry) => frontmatter::replace(raw, "columns", &entry.span, &entry.layout, &value),
        None => {
            let eol = line_ending(raw);
            let joined = if raw.is_empty() || raw.ends_with('\n') { "" } else { eol };
            format!("{raw}{joined}columns: {}{eol}", frontmatter::inline(&value))
        }
    })
}

/// The statuses under `hooks.on_status` in `text`, each with where it is written.
fn statuses(text: &str) -> Result<Vec<Entry>, EditError> {
    let top = yaml::parse_config(&numbered(text)).map_err(|e| invalid(&e))?;
    Ok(under(&under(&top, "hooks"), "on_status"))
}

/// The keys nested under `key` in `entries`; none when it holds no keys.
fn under(entries: &[Entry], key: &str) -> Vec<Entry> {
    match entries.iter().find(|entry| entry.key == key).map(|entry| &entry.value) {
        Some(Node::Map(nested)) => nested.clone(),
        _ => Vec::new(),
    }
}

/// `text`, once it reads back as `expected`: an edit never changes more than it says. The lines
/// of what it says cannot be read may move (a line added above them), never what it says.
fn verified(text: String, expected: &BoardConfig) -> Result<String, EditError> {
    let unlined = |config: &BoardConfig| {
        let without = |said: &[(usize, String)]| said.iter().map(|(_, why)| (0, why.clone())).collect();
        BoardConfig {
            bad_hooks: without(&config.bad_hooks),
            bad_layouts: without(&config.bad_layouts),
            bad_states: without(&config.bad_states),
            unknown_hooks: config.unknown_hooks.iter().map(|(key, _)| (key.clone(), 0)).collect(),
            on_status: config
                .on_status
                .iter()
                .map(|(status, hooks)| {
                    let unlined =
                        |hook: &Hook| Hook { scope: Scope { in_line: 0, ..hook.scope.clone() }, ..hook.clone() };
                    (status.clone(), hooks.iter().map(unlined).collect())
                })
                .collect(),
            ..config.clone()
        }
    };
    match BoardConfig::from_raw(&text) {
        Ok(config) if unlined(&config) == unlined(expected) => Ok(text),
        Ok(_) => Err(EditError::Unverified(say!("board.yml would not read back as the edit says"))),
        Err(e) => Err(EditError::Unverified(say!("board.yml would not read back: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::hooks_for;

    /// The commands of `hooks`, in order.
    fn cmds(hooks: Vec<Hook>) -> Vec<String> {
        hooks.into_iter().map(|hook| hook.cmd).collect()
    }

    #[test]
    fn reads_columns_and_hooks() {
        let raw = "# the board\ncolumns: [backlog, todo, in-progress, review, done]\nhooks:\n  on_status:\n    in-progress: [\"git worktree add ...\", \"npm run dev\"]\n    done:\n      - cargo test\n      - gh pr create --fill\n";
        let config = BoardConfig::from_raw(raw).unwrap();
        assert_eq!(config.columns, ["backlog", "todo", "in-progress", "review", "done"]);
        assert_eq!(cmds(hooks_for(&config, None, "in-progress")), ["git worktree add ...", "npm run dev"]);
        assert_eq!(cmds(hooks_for(&config, None, "done")), ["cargo test", "gh pr create --fill"]);
        assert!(hooks_for(&config, None, "todo").is_empty());
    }

    const BOARD: &str = "# the board\ncolumns: [todo, in-progress, done]   # ours\nhooks:\n  on_status:\n    in-progress: [npm run dev]\n    done:\n      - cargo test\nlater: x\n";

    /// Each column's state, as `raw` gives it.
    fn states_of(raw: &str) -> Vec<ColumnState> {
        BoardConfig::from_raw(raw).unwrap().states()
    }

    #[test]
    fn each_column_s_state_is_read_from_its_name_and_place_when_board_yml_does_not_say() {
        use ColumnState::{Canceled, Done, NotStarted, Started};
        let states = |columns: &str| states_of(&format!("columns: [{columns}]\n"));
        assert_eq!(states("backlog, ongoing, review, done, canceled"), [NotStarted, Started, Started, Done, Canceled]);
        assert_eq!(states("backlog, ongoing, review, canceled, done"), [NotStarted, Started, Started, Canceled, Done]);
        assert_eq!(states("todo, doing, shipped, cancelled"), [NotStarted, Started, Done, Canceled], "either spelling");
        assert_eq!(states("ideas, building, released"), [NotStarted, Started, Done], "the first, whatever its name");
        assert_eq!(
            states("ongoing, review, released"),
            [Started, Started, Done],
            "a name that says started, even first"
        );
        assert_eq!(
            states("inbox, triage, todo, in-progress, done"),
            [NotStarted, NotStarted, NotStarted, Started, Done]
        );
        assert_eq!(
            states("todo, done, archive"),
            [NotStarted, Done, Done],
            "done by its name, and the last by its place"
        );
        assert_eq!(states("todo, ongoing"), [NotStarted, Done], "the last column, whatever its name, as before");
        assert_eq!(states("only"), [Done], "one column: where a task is done");
        assert_eq!(states("canceled"), [Canceled], "nothing that ships, and that is fine");
        assert_eq!(states_of(""), [NotStarted, Started, Started, Done], "a board on the defaults");
    }

    #[test]
    fn a_state_board_yml_says_wins_and_one_it_cannot_read_is_said_and_inferred() {
        use ColumnState::{Canceled, Done, NotStarted, Started};
        let parked = "columns: [inbox, doing, shipped, parked]\nstates:\n  parked: canceled\n";
        assert_eq!(states_of(parked), [NotStarted, Started, Done, Canceled], "the last that is not canceled is done");
        let said = "columns: [todo, qa, done]\nstates:\n  todo: started\n  qa: not-started\n  done: done\n";
        assert_eq!(states_of(said), [Started, NotStarted, Done]);
        let kind = "columns: [todo, qa, done]\nstates:\n  qa: Not Started\n  done: Cancelled\n";
        assert_eq!(states_of(kind), [NotStarted, NotStarted, Canceled], "read kindly");
        let odd = BoardConfig::from_raw("columns: [todo, qa, done]\nstates:\n  qa: finished\n").unwrap();
        assert_eq!(odd.states(), [NotStarted, Started, Done], "read as if it were not written");
        let why = "`finished` is no state: not-started, started, done or canceled";
        assert_eq!(odd.bad_states, [(3, why.to_string())]);
        assert_eq!(odd.state_of("nowhere"), NotStarted, "no column of this board");
        // Written as no state can be: said, and the board keeps its columns and everything else.
        let listed = BoardConfig::from_raw("columns: [todo, qa, done]\nstates: [done]\n").unwrap();
        assert_eq!((listed.columns.len(), listed.states()), (3, vec![NotStarted, Started, Done]));
        assert_eq!(listed.bad_states, [(2, "`states` maps a column to its state".to_string())]);
        let nested = BoardConfig::from_raw("columns: [todo, done]\nstates:\n  todo:\n    x: y\n").unwrap();
        assert_eq!(nested.states(), [NotStarted, Done]);
        assert_eq!(nested.bad_states, [(3, "a column's state is one word, like `done`".to_string())]);
    }

    #[test]
    fn a_column_s_state_is_written_in_its_line_and_only_when_it_says_something() {
        use ColumnState::{Canceled, Done, Started};
        let board = "columns: [inbox, doing, shipped, parked]   # ours\n";
        let parked = set_state(board, "parked", Canceled).unwrap();
        assert_eq!(parked, format!("{board}states:\n  parked: canceled\n"), "a block of its own, last");
        let shipped = set_state(&parked, "shipped", Started).unwrap();
        assert_eq!(shipped, format!("{parked}  shipped: started\n"));
        let changed = set_state(&shipped, "shipped", Canceled).unwrap();
        assert_eq!(changed, shipped.replace("shipped: started", "shipped: canceled"), "only its line");
        // Chosen as its name and place already say: its line goes, then the block with nothing.
        let back = set_state(&changed, "shipped", Done).unwrap();
        assert_eq!(back, parked, "{back}");
        assert_eq!(set_state(&parked, "parked", Done).unwrap(), board, "nothing left to say");
        assert_eq!(set_state(board, "doing", Started).unwrap(), board, "already so: nothing written");
        assert!(set_state(board, "nowhere", Done).is_err(), "a column the board does not have");
        let with_hooks =
            "columns: [todo, done, canceled]\nstates:\n  canceled: canceled\nhooks:\n  on_status:\n    done: [x]\n";
        let said = set_state(with_hooks, "todo", Started).unwrap();
        assert_eq!(said, with_hooks.replace("  canceled: canceled\n", "  canceled: canceled\n  todo: started\n"));
    }

    #[test]
    fn a_column_keeps_its_state_renamed_and_takes_it_deleted() {
        use ColumnState::{Canceled, Done, NotStarted, Started};
        let board = "columns: [inbox, doing, shipped, parked]\nstates:\n  doing: started\n  parked: canceled\n";
        let renamed = rename_column(board, "parked", "later").unwrap();
        assert_eq!(renamed, board.replace("parked", "later"));
        assert_eq!(states_of(&renamed), [NotStarted, Started, Done, Canceled]);
        let deleted = delete_column(board, "parked").unwrap();
        assert_eq!(deleted, "columns: [inbox, doing, shipped]\nstates:\n  doing: started\n");
        let last = delete_column(&deleted, "doing").unwrap();
        assert_eq!(last, "columns: [inbox, shipped]\n", "its line the last: the block goes with it");
        // Canceled after done: the done column stays, the canceled one goes.
        let after = "columns: [todo, done, canceled]\n";
        assert!(delete_column(after, "done").is_err(), "the board's only done column");
        assert_eq!(delete_column(after, "canceled").unwrap(), "columns: [todo, done]\n");
        let two = "columns: [todo, done, released]\n";
        assert_eq!(delete_column(two, "done").unwrap(), "columns: [todo, released]\n", "another is done");
    }

    #[test]
    fn a_started_column_s_pie_is_its_place_among_the_started_columns_only() {
        use Pie::{Empty, Full, Share, Struck};
        let pies = |columns: &str| BoardConfig::from_raw(&format!("columns: [{columns}]\n")).unwrap().pies();
        let share = |filled, of| Share { filled, of };
        assert_eq!(pies("todo, doing, done"), [Empty, share(1, 2), Full], "one: half");
        assert_eq!(pies("backlog, ongoing, review, done, canceled"), [Empty, share(1, 3), share(2, 3), Full, Struck]);
        assert_eq!(
            pies("triage, building, testing, review, staging, done"),
            [Empty, share(1, 5), share(2, 5), share(3, 5), share(4, 5), Full],
            "four: each step the same share, none full"
        );
        let before = pies("backlog, ongoing, review, canceled, done");
        assert_eq!(before, [Empty, share(1, 3), share(2, 3), Struck, Full], "canceled anywhere changes no started pie");
        assert_eq!(share(2, 3).share(), 2.0 / 3.0);
        assert_eq!((Empty.share(), Full.share(), Struck.share()), (0.0, 1.0, 0.0));
    }

    #[test]
    fn done_and_canceled_are_finished_and_only_done_ships() {
        let config = BoardConfig::from_raw("columns: [backlog, ongoing, done, released, canceled]\n").unwrap();
        let finished: Vec<_> = config.columns.iter().filter(|column| config.is_finished(column)).collect();
        assert_eq!(finished, ["done", "released", "canceled"]);
        assert_eq!(config.finished_columns(), finished);
        assert_eq!(config.done_columns(), ["done", "released"], "canceled never ships");
        assert!(!config.is_finished("nowhere"));
    }

    #[test]
    fn a_column_s_layout_is_what_board_yml_says_none_by_default() {
        let defaults = BoardConfig::from_raw("columns: [todo, review, done]\n").unwrap();
        assert_eq!(defaults.layout_of("review"), None, "a column named review is a name, nothing more");
        assert_eq!(defaults.layout_of("todo"), None);
        let said = BoardConfig::from_raw(
            "columns: [todo, doing, review, done]\nlayouts:\n  doing: agent-task\n  review: none\n  done: big\n",
        )
        .unwrap();
        assert_eq!(said.layout_of("doing"), Some(Preset::AgentTask));
        assert_eq!(said.layout_of("review"), None, "none, said");
        assert_eq!(said.layout_of("todo"), None, "a board that says, says for every column");
        assert_eq!(said.layout_of("done"), None);
        assert_eq!(said.bad_layouts, [(5, "`big` is no layout: review, agent-task or none".to_string())]);
    }

    #[test]
    fn a_column_s_layout_is_written_in_its_place_and_nothing_else() {
        // A board with none: only the one set is written.
        let first = set_layout("columns: [todo, doing, review]   # ours\n", "doing", Some(Preset::AgentTask)).unwrap();
        assert_eq!(first, "columns: [todo, doing, review]   # ours\nlayouts:\n  doing: agent-task\n");
        let set = set_layout(&first, "review", Some(Preset::Review)).unwrap();
        let changed = set_layout(&set, "review", None).unwrap();
        assert_eq!(changed, set.replace("  review: review", "  review: none"), "only its line");
        let added = set_layout(&changed, "todo", Some(Preset::Review)).unwrap();
        assert!(added.ends_with("  doing: agent-task\n  review: none\n  todo: review\n"), "{added}");
        assert_eq!(BoardConfig::from_raw(&added).unwrap().layout_of("todo"), Some(Preset::Review));
        assert!(set_layout(&set, "nowhere", None).is_err(), "a column the board does not have");
        // Renamed, a column keeps its layout; deleted, its layout goes.
        let renamed = rename_column(&set, "review", "qa").unwrap();
        assert_eq!(BoardConfig::from_raw(&renamed).unwrap().layout_of("qa"), Some(Preset::Review));
        let on_defaults = rename_column("columns: [todo, review, done]\n", "review", "qa").unwrap();
        assert_eq!(BoardConfig::from_raw(&on_defaults).unwrap().layout_of("qa"), None, "{on_defaults}");
        let deleted = delete_column(&set, "doing").unwrap();
        assert!(!deleted.contains("doing"), "{deleted}");
    }

    #[test]
    fn a_column_renamed_changes_its_name_where_it_is_written_and_nothing_else() {
        let renamed = rename_column(BOARD, "in-progress", "doing").unwrap();
        let columns = format!("columns: [todo, doing, done]{}# ours", " ".repeat(9));
        let expected = format!(
            "# the board\n{columns}\nhooks:\n  on_status:\n    doing: [npm run dev]\n    done:\n      - cargo test\nlater: x\n"
        );
        assert_eq!(renamed, expected, "its comment kept in its place");
        assert_eq!(
            rename_column("columns:\n  - todo\n  - done\n", "done", "shipped").unwrap(),
            "columns:\n  - todo\n  - shipped\n"
        );
        assert_eq!(
            rename_column("# defaults\n", "todo", "next").unwrap(),
            "# defaults\ncolumns: [next, ongoing, review, done]\n",
            "a board on the defaults gets its columns written"
        );
        let spaced = rename_column(BOARD, "todo", "To do: soon").unwrap();
        assert_eq!(BoardConfig::from_raw(&spaced).unwrap().columns[0], "To do: soon", "written so it reads back");
        for refused in ["done", " ", "two\nlines"] {
            assert!(rename_column(BOARD, "todo", refused).is_err(), "{refused:?}");
        }
        assert!(rename_column(BOARD, "review", "x").is_err(), "a column the board does not have");
    }

    #[test]
    fn a_column_deleted_takes_its_hooks_and_nothing_else() {
        let deleted = delete_column(BOARD, "in-progress").unwrap();
        let columns = format!("columns: [todo, done]{}# ours", " ".repeat(16));
        let expected =
            format!("# the board\n{columns}\nhooks:\n  on_status:\n    done:\n      - cargo test\nlater: x\n");
        assert_eq!(deleted, expected);
        assert_eq!(
            delete_column("columns: [a, b, c]\nhooks:\n  on_status:\n    b: x\n", "b").unwrap(),
            "columns: [a, c]\n",
            "its hooks the last: nothing left to say they are none"
        );
        assert_eq!(
            delete_column("columns: [a, b, c]\nhooks:\n  on_open: y\n  on_status:\n    b: x\n", "b").unwrap(),
            "columns: [a, c]\nhooks:\n  on_open: y\n"
        );
        assert!(delete_column(BOARD, "done").is_err(), "the only done column: where a task is done");
        assert!(delete_column("columns: [only]\n", "only").is_err());
        assert!(delete_column(BOARD, "review").is_err(), "a column the board does not have");
    }

    #[test]
    fn a_hook_is_a_command_or_a_name_and_its_cmd() {
        let raw = "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n      - name: merge into main\n        cmd: git merge --no-edit \"task/$TASK_ID\"\n      - git push\n      - name: no command\n";
        let config = BoardConfig::from_raw(raw).unwrap();
        let hook =
            |name: Option<&str>, cmd: &str| Hook { name: name.map(String::from), cmd: cmd.into(), ..Hook::default() };
        assert_eq!(
            hooks_for(&config, None, "done"),
            [hook(Some("merge into main"), "git merge --no-edit \"task/$TASK_ID\""), hook(None, "git push")],
            "both forms in one list, in order; one with no cmd left out"
        );
        assert_eq!(config.bad_hooks, [(8, "a hook named `no command` has no `cmd` to run".to_string())]);
        assert_eq!(config.columns, ["todo", "done"], "the board keeps its columns");
        let renamed = rename_column(raw, "done", "shipped").unwrap();
        assert!(
            renamed.contains("    shipped:\n      - name: merge into main\n        cmd: git merge"),
            "kept as written:\n{renamed}"
        );
    }

    /// `hooks` as `board.yml` writes them under `done:`, read.
    fn done(hooks: &str) -> BoardConfig {
        BoardConfig::from_raw(&format!("columns: [todo, done]\nhooks:\n  on_status:\n    done:\n{hooks}")).unwrap()
    }

    #[test]
    fn a_hook_says_where_it_runs_and_for_which_tasks() {
        let config = done(concat!(
            "      - name: check\n        in: github.com/oyez-sh/oyez\n        cmd: cargo xtask check\n",
            "      - name: build\n        in: [github.com/oyez-sh/oyez-site, \"git@github.com:me/b.git\"]\n        cmd: pnpm build\n",
            "      - in: [github.com/me/c]\n        cmd: make\n",
            "      - name: publish\n        tags: [release, \"#Beta\"]\n        in:\n          - github.com/oyez-sh/oyez\n        cmd: cargo xtask release\n",
            "      - name: tell\n        once: true\n        cmd: say done\n",
            "      - name: as today\n        once: false\n        tags: hotfix\n        cmd: git push\n",
            "      - git push\n",
        ));
        assert_eq!(config.bad_hooks, []);
        let scopes: Vec<Scope> = hooks_for(&config, None, "done").into_iter().map(|hook| hook.scope).collect();
        let only_in = |repos: &[&str]| Some(repos.iter().map(|repo| repo.to_string()).collect());
        let tags = |tags: &[&str]| tags.iter().map(|tag| tag.to_string()).collect();
        assert_eq!(
            scopes,
            [
                Scope { only_in: only_in(&["github.com/oyez-sh/oyez"]), in_line: 6, ..Scope::default() },
                Scope {
                    only_in: only_in(&["github.com/oyez-sh/oyez-site", "github.com/me/b"]),
                    in_line: 9,
                    ..Scope::default()
                },
                Scope { only_in: only_in(&["github.com/me/c"]), in_line: 11, ..Scope::default() },
                Scope {
                    only_in: only_in(&["github.com/oyez-sh/oyez"]),
                    tags: tags(&["release", "Beta"]),
                    in_line: 15,
                    once: false
                },
                Scope { once: true, ..Scope::default() },
                Scope { tags: tags(&["hotfix"]), ..Scope::default() },
                Scope::default(),
            ],
            "by address as repos.yml writes them, any form; tags as words, without `#`"
        );
        assert!(Scope::default().is_everywhere() && !scopes[4].is_everywhere());
        let words: Vec<Vec<String>> = scopes.iter().map(Scope::words).collect();
        assert_eq!(words[1], ["in oyez-site, b"], "by each repo's name");
        assert_eq!(words[3], ["in oyez", "tagged release or Beta"]);
        assert_eq!((words[4].as_slice(), words[6].as_slice()), (&["once".to_string()][..], &[][..]));
    }

    #[test]
    fn a_hook_that_says_where_or_for_which_tasks_wrongly_is_said_and_left_out() {
        let bad = |hook: &str| {
            let config = done(&format!("      - name: x\n{hook}        cmd: make\n      - git push\n"));
            assert_eq!(cmds(hooks_for(&config, None, "done")), ["git push"], "{hook}: the rest kept");
            config.bad_hooks
        };
        let said = |line: usize, why: &str| vec![(line, why.to_string())];
        assert_eq!(
            bad("        in: github.com/me/a\n        once: true\n"),
            said(5, "`x` says both `in` and `once`: one or the other")
        );
        assert_eq!(bad("        once: yes\n"), said(6, "`once` is true or false"));
        assert_eq!(
            bad("        tags: #release\n"),
            said(6, "`tags` names no tag: write them without `#`, like `tags: [release]` (a `#` starts a comment)"),
            "in YAML a comment: the hook would run for every task"
        );
        assert_eq!(bad("        tags:\n          a: b\n"), said(6, "`tags` is a list of words, like `[release]`"));
        assert_eq!(
            bad("        in: api\n"),
            said(6, "`api` is not a repo's address: write it like github.com/acme/api")
        );
        assert_eq!(bad("        in: []\n"), said(6, "`in` names no repo: write it like github.com/acme/api"));
    }

    #[test]
    fn a_hook_s_command_may_be_several_lines_kept_whatever_the_board_s_edits() {
        let raw = "columns: [todo, review, done]\nhooks:\n  on_status:\n    review:\n      - |\n        cargo test\n        cargo clippy\n    done:\n      - name: land\n        cmd: |\n          for i in 1 2 3; do\n            git merge --ff-only \"$TASK_BRANCH\" && exit 0\n\n            # main moved on\n          done\n          exit 1\n      - git push\n";
        let config = BoardConfig::from_raw(raw).unwrap();
        assert_eq!(cmds(hooks_for(&config, None, "review")), ["cargo test\ncargo clippy\n"]);
        let script =
            "for i in 1 2 3; do\n  git merge --ff-only \"$TASK_BRANCH\" && exit 0\n\n  # main moved on\ndone\nexit 1\n";
        assert_eq!(cmds(hooks_for(&config, None, "done")), [script, "git push"]);
        let block = &raw[raw.find("        cmd: |").unwrap()..];
        let renamed = rename_column(raw, "done", "shipped").unwrap();
        assert!(renamed.ends_with(&format!("    shipped:\n      - name: land\n{block}")), "{renamed}");
        let laid_out = set_layout(raw, "review", Some(Preset::Review)).unwrap();
        assert!(laid_out.starts_with(raw), "{laid_out}");
        let deleted = delete_column(raw, "review").unwrap();
        assert!(deleted.ends_with(&raw[raw.find("    done:").unwrap()..]), "{deleted}");
        assert!(!deleted.contains("cargo clippy"), "its own block goes with it");
    }

    #[test]
    fn a_hook_is_said_by_its_name_else_its_command_s_first_line() {
        let hook =
            |name: Option<&str>, cmd: &str| Hook { name: name.map(String::from), cmd: cmd.into(), ..Hook::default() };
        assert_eq!(hook(Some("land"), "for i in 1 2 3; do\n  x\ndone\n").title(), "land");
        assert_eq!(hook(None, "git push").title(), "git push");
        assert_eq!(hook(None, "cargo test\n").title(), "cargo test", "a block of one line");
        assert_eq!(hook(None, "\nm=main  \nfor i in 1 2 3; do\n").title(), "m=main \u{2026}", "more lines");
    }

    #[test]
    fn a_hook_s_command_is_shown_as_written_less_its_last_line_breaks() {
        let hook = |cmd: &str| Hook { name: None, cmd: cmd.into(), ..Hook::default() };
        assert_eq!(hook("git push").written(), "git push");
        assert_eq!(hook("for i in 1; do\n  x\ndone\n\n").written(), "for i in 1; do\n  x\ndone");
        assert_eq!(hook("x\r\n").written(), "x");
    }

    #[test]
    fn a_single_hook_may_be_written_as_text() {
        let config = BoardConfig::from_raw("hooks:\n  on_status:\n    done: cargo test\n").unwrap();
        assert_eq!(cmds(hooks_for(&config, None, "done")), ["cargo test"]);
    }

    #[test]
    fn an_empty_file_or_no_columns_gives_the_defaults() {
        assert_eq!(BoardConfig::from_raw("").unwrap(), BoardConfig::default());
        assert_eq!(BoardConfig::from_raw("# nothing yet\n").unwrap().columns, BoardConfig::default().columns);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let config = BoardConfig::from_raw("columns: [a, b]\nlater: [x]\nhooks:\n  on_open: x\n").unwrap();
        assert_eq!(config.columns, ["a", "b"]);
    }

    #[test]
    fn reports_a_malformed_board_with_its_line() {
        let line = |raw: &str| BoardConfig::from_raw(raw).unwrap_err().line;
        assert_eq!(line("columns: todo\n"), 1); // not a list
        assert_eq!(line("columns: [todo, todo]\n"), 1); // twice
        assert_eq!(line("columns: [\"\"]\n"), 1); // empty name
        assert_eq!(line("columns: []\n"), 1); // no columns at all
        assert_eq!(line("hooks: x\n"), 1);
        assert_eq!(line("hooks:\n  on_status: [a]\n"), 2);
        assert_eq!(line("hooks:\n  on_status:\n    done:\n      nested: x\n"), 3);
        assert_eq!(line("columns: [a\n"), 1); // the reader's own errors come through
    }
}
