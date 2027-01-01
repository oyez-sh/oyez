//! A board as its screen shows it (decisions.md §6 Board, `mockups/oyez-board.html`): columns
//! in `board.yml`'s order, each with its task rows, newest change first. Pure: built from a board
//! and the time now, so the app only draws it.

use std::collections::BTreeSet;
use std::time::SystemTime;

use crate::agents::{Agents, Lit};
use crate::checks::Card;
use crate::date;
use crate::meta_line;
use crate::tags::Filter;
use crate::task::TaskId;
use crate::vault::{Board, NO_STATUS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnView {
    pub name: String,
    pub rows: Vec<RowView>,
}

/// How a task's dot reads (`oyez-task-states`): its agents' state while any shows (working,
/// waiting on you), else its column's hooks running (violet), else a check that failed (coral),
/// else quiet: idle, or done in the last column. One rule for every column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Idle,
    /// An agent works on it.
    Working,
    /// An agent waits on you.
    Waiting,
    /// In the last column: done, it goes quiet.
    Done,
    /// A check failed in its column (coral).
    Failed,
    /// Its column's hooks are running (violet).
    Automating,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowView {
    pub id: TaskId,
    /// The `# heading`, or the id when there is none.
    pub title: String,
    pub state: RowState,
    /// Its agents' dots when it has several, stacked where its one dot sits (`TaskAgents::dots`);
    /// empty with one agent or none, its dot `state`.
    pub agents: Vec<Lit>,
    pub assignee: Option<String>,
    /// Its meta line's quiet parts, first to last: its id, what its code changed, its checks,
    /// `bell` (`small-task · +2 −2 · ✓ 2 checks`), cut to its column by `meta_line::fit`.
    pub parts: Vec<String>,
    /// The one thing at its end, kept whole: what is doing in it, a hook that failed, else when it
    /// last changed. What its dot says, it does not (David, 30 December 2026).
    pub last: Option<Last>,
    /// Its tags, at its meta line's right end (`meta_line::with_tags`).
    pub tags: Vec<String>,
}

impl RowView {
    /// Its meta line, whole: `small-task · +2 −2 · 13m ago`.
    pub fn meta(&self) -> String {
        let last = self.last.as_ref().map(Last::text);
        self.parts.iter().map(String::as_str).chain(last.as_deref()).collect::<Vec<_>>().join(meta_line::SEPARATOR)
    }
}

/// What a card's meta line ends with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Last {
    /// When it last changed, quiet: `13m ago`, `done 2d ago`.
    Age(String),
    /// What is doing in it now, and for how long.
    Doing(Doing),
    /// A hook that failed in its column: `hook failed` in coral; under the pointer, `what` failed
    /// and its `context`, quiet (`bring main in failed`, `in oyez · 4m ago`).
    Failed { what: String, context: String },
}

impl Last {
    /// What a failure says on its card (David, 30 December 2026).
    pub const FAILED: &str = "hook failed";

    pub fn text(&self) -> String {
        match self {
            Last::Age(age) => age.clone(),
            Last::Doing(Doing { word: Some(word), time }) if !time.is_empty() => format!("{word} {time}"),
            Last::Doing(Doing { word, time }) => word.clone().unwrap_or_else(|| time.clone()),
            Last::Failed { .. } => Last::FAILED.to_string(),
        }
    }
}

/// What a task's agents, commands or hooks are doing, as its card says it: `testing`, `running`,
/// `needs permission`, `quiet`, for several agents `2 agents, 1 needs you`, or the hook running
/// (`push`), the word in the primary tone (`oyez-board-calm`); none where its dot says it (an
/// agent thinking, waiting on you, done); and for how long (`16s`, `4m`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doing {
    pub word: Option<String>,
    pub time: String,
}

/// `rang`: tasks whose pane rang the bell while their space was out of view: their meta line says
/// `bell` (decisions.md §16 Terminal).
/// `code`: what a task's code changed, as its card says it (`+184 −22`; decisions.md §12 Code).
pub fn columns(
    board: &Board,
    now: SystemTime,
    rang: &BTreeSet<TaskId>,
    agents: &Agents,
    code: &dyn Fn(&TaskId) -> Option<String>,
    checks: &CheckWords<'_>,
) -> Vec<ColumnView> {
    let names = board.shown_columns();
    let mut tasks: Vec<_> = board.tasks().collect();
    // Newest change first; a tie, or no time at all, by id.
    tasks.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
    let mut columns: Vec<ColumnView> =
        names.iter().map(|name| ColumnView { name: name.to_string(), rows: Vec::new() }).collect();
    let last = names.len() - 1;
    for task in tasks {
        let column = board.column_of(task);
        let index = names.iter().position(|name| *name == column).unwrap_or(0);
        // Its agents first: they are live. Without, the column says.
        let working = agents.of_task(&task.id);

        // What is doing in it, most yours first: an agent waiting on you or a turn over not seen,
        // or several agents, say themselves (one, only for how long: its dot says it); else a
        // command running (`testing` for a test run); else an agent at work, for how long.
        // Nothing doing: when it last changed.
        let for_how_long = |since: SystemTime| date::short(now.duration_since(since).unwrap_or_default());
        let agents_say = |since: Option<SystemTime>| {
            let (word, time) = (working.words(), since.map(for_how_long).unwrap_or_default());
            (word.is_some() || !time.is_empty()).then_some(Doing { word, time })
        };
        let several = working.working + working.needs_you + working.done > 1;
        let doing = match agents.running(&task.id) {
            _ if working.needs_you + working.done > 0 || several => agents_say(working.since),
            Some(running) => Some(match running.quiet_since {
                Some(quiet) => Doing { word: Some("quiet".into()), time: for_how_long(quiet) },
                None => {
                    let line = running.line.as_deref().unwrap_or_default();
                    let word = if crate::results::might_say(line) { "testing" } else { "running" };
                    Doing { word: Some(word.into()), time: for_how_long(running.started) }
                }
            }),
            None if working.working > 0 => agents_say(working.since),
            None => None,
        };
        // Its checks in the column it is in: passing ones said with its code, a failure in place
        // of what is doing (the dot says an agent is at it), a hook running as what it is doing.
        let card = checks(&task.id, column);
        let state = state(working.lit(), card.as_ref(), index == last);
        let (checked, last_part) = match card {
            Some(Card::Said(words)) => (Some(words), doing.map(Last::Doing)),
            Some(Card::Failed { hook, repo, at }) => {
                let ago = date::ago(now.duration_since(at).unwrap_or_default());
                let context = match repo {
                    Some(repo) => say!("in {repo} \u{b7} {ago}"),
                    None => ago,
                };
                // As the status bar says it: one message, `{title} failed` (`docs/messages.md`).
                let title = hook;
                (None, Some(Last::Failed { what: say!("{title} failed"), context }))
            }
            // As a command says itself (`push 3s`), unless an agent says first.
            Some(Card::Running { hook, since }) if working.lit().is_none() => {
                (None, Some(Last::Doing(Doing { word: Some(hook), time: for_how_long(since) })))
            }
            Some(Card::Running { .. }) | None => (None, doing.map(Last::Doing)),
        };
        // What is happening now says more than its age, and takes its place.
        let last_part = last_part.or_else(|| {
            task.modified.map(|since| {
                let ago = date::ago(now.duration_since(since).unwrap_or_default());
                // Done, and when (`done 2d ago`).
                Last::Age(if index == last { format!("done {ago}") } else { ago })
            })
        });
        let bell = rang.contains(&task.id).then(|| "bell".to_string());
        columns[index].rows.push(RowView {
            id: task.id.clone(),
            title: task.title.clone().unwrap_or_else(|| task.id.to_string()),
            state,
            agents: working.dots(),
            assignee: task.assignee.clone(),
            parts: [Some(task.id.to_string()), code(&task.id), checked, bell].into_iter().flatten().collect(),
            last: last_part,
            tags: task.tags.clone(),
        });
    }
    columns
}

/// The board filtered (`oyez-board-tag`, `oyez-board-view`): each column in its place with only
/// the tasks `filter` shows, `me` being you when known. Their cards leave unsaid what every one
/// of them has: the tags it names, and the assignee when it names one person.
pub fn filtered(mut columns: Vec<ColumnView>, filter: &Filter, me: Option<&str>) -> Vec<ColumnView> {
    if filter.is_empty() {
        return columns;
    }
    let one = filter.one_person().is_some();
    for column in &mut columns {
        column.rows.retain(|row| filter.shows(&row.tags, row.assignee.as_deref(), me));
        for row in &mut column.rows {
            row.tags.retain(|has| !filter.has_tag(has));
            if one {
                row.assignee = None;
            }
        }
    }
    columns
}

/// The board's assignees, the most assigned first, then by name; each once in any case, as first
/// written: who Filter ▸ offers after you.
pub fn people(board: &Board) -> Vec<(String, usize)> {
    crate::tags::by_use(board.tasks().map(|task| task.assignee.as_slice()))
}

/// What the title says after the board's name (`oyez-board-view`, `oyez-board-tag`): nothing on a
/// board with no view and no filter; else the view shown, the filter not saved, or all tasks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Crumb {
    Plain,
    AllTasks,
    View(String),
    Filter(String),
}

pub fn crumb(view: Option<&str>, filter: &Filter, views_here: bool) -> Crumb {
    match view {
        Some(view) => Crumb::View(view.to_string()),
        None if !filter.is_empty() => Crumb::Filter(filter.text()),
        None if views_here => Crumb::AllTasks,
        None => Crumb::Plain,
    }
}

/// A line of Filter ▸ (`oyez-board-filter-menu`): a person or a tag, ticked while the filter
/// names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub what: Offered,
    pub ticked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offered {
    Person(crate::tags::Person),
    Tag(String),
}

impl Offer {
    /// As Filter ▸ says it: `me`, `marie`, `no one`, `#web`.
    pub fn text(&self) -> String {
        use crate::tags::Person;
        match &self.what {
            Offered::Person(Person::Me) => "me".into(),
            Offered::Person(Person::NoOne) => "no one".into(),
            Offered::Person(Person::Named(name)) => name.clone(),
            Offered::Tag(tag) => format!("#{tag}"),
        }
    }
}

/// The most of each Filter ▸ offers, the most used first: a rare tag is still a click on a card.
pub const OFFERED: usize = 10;

/// What Filter ▸ offers on `board`: you, the board's other assignees, no one; then its tags.
/// Whatever `filter` names is offered, ticked, even when no task has it now.
pub fn offers(board: &Board, filter: &Filter, me: Option<&str>) -> (Vec<Offer>, Vec<Offer>) {
    use crate::tags::{Person, same};
    let person = |person: Person| Offer { ticked: filter.has_person(&person), what: Offered::Person(person) };
    let mut people = vec![person(Person::Me)];
    let others = people_of(board).into_iter().filter(|name| !me.is_some_and(|me| same(me, name)));
    people.extend(others.take(OFFERED).map(|name| person(Person::Named(name))));
    for named in &filter.people {
        if let Person::Named(name) = named
            && !people.iter().any(|offer| matches!(&offer.what, Offered::Person(Person::Named(had)) if same(had, name)))
        {
            people.push(person(named.clone()));
        }
    }
    people.push(person(Person::NoOne));
    let tag = |tag: String| Offer { ticked: filter.has_tag(&tag), what: Offered::Tag(tag) };
    let board_tags = crate::tags::by_use(board.tasks().map(|task| task.tags.as_slice()));
    let mut tags: Vec<Offer> = board_tags.into_iter().take(OFFERED).map(|(name, _)| tag(name)).collect();
    for named in &filter.tags {
        if !tags.iter().any(|offer| matches!(&offer.what, Offered::Tag(had) if same(had, named))) {
            tags.push(tag(named.clone()));
        }
    }
    (people, tags)
}

/// The board's assignees' names, the most assigned first.
fn people_of(board: &Board) -> Vec<String> {
    people(board).into_iter().map(|(name, _)| name).collect()
}

/// What a task's card says of its checks in a column (`Checks::card`).
pub type CheckWords<'a> = dyn Fn(&TaskId, &str) -> Option<Card> + 'a;

/// What a board with no task says, in its first column: the vault's first (`oyez-empty-first-run`)
/// says what a task is, with New task as its main action; another empty board, how to fill it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Empty {
    /// No task anywhere in the vault yet.
    Vault,
    /// This board has none; others do.
    Board(String),
}

impl Empty {
    pub fn title(&self) -> String {
        match self {
            Empty::Vault => "no tasks yet".into(),
            Empty::Board(board) => format!("{board} is empty"),
        }
    }

    /// One sentence: what a task is, or how this board fills (every markdown file in its folder
    /// is a task).
    pub fn text(&self) -> String {
        match self {
            Empty::Vault => {
                "A task is a markdown file. Each one opens in its own space, where an agent works on it.".into()
            }
            Empty::Board(board) => format!("Add a task, or put a markdown file in boards/{board}."),
        }
    }
}

/// Whether `board` says it is empty, and how: a board with a task says nothing.
pub fn empty(board: &crate::vault::Board, vault: &crate::vault::Vault) -> Option<Empty> {
    if board.tasks().next().is_some() {
        return None;
    }
    let anywhere = vault.boards().any(|board| board.tasks().next().is_some());
    Some(if anywhere { Empty::Board(board.name().to_string()) } else { Empty::Vault })
}

/// A task's dot, wherever it shows (its row, go to, search): its agents' while any shows; else
/// violet while its column's hooks run; else coral while a check failed in its column; else quiet,
/// done in the last column.
pub fn state(lit: Option<Lit>, checks: Option<&Card>, in_last_column: bool) -> RowState {
    match lit {
        Some(Lit::Working) => RowState::Working,
        Some(Lit::Waiting) => RowState::Waiting,
        None => match checks {
            Some(Card::Running { .. }) => RowState::Automating,
            Some(Card::Failed { .. }) => RowState::Failed,
            _ if in_last_column => RowState::Done,
            _ => RowState::Idle,
        },
    }
}

/// Which way a task moves across columns (⌥← / ⌥→).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The column beside a task's, on `side`; `None` at the board's edge or for no such task.
pub fn beside<'a>(board: &'a Board, id: &TaskId, side: Side) -> Option<&'a str> {
    let columns = &board.config().columns;
    let current = board.column_of(board.task(id)?);
    // Out of `no status`, into the first column; none is put in it.
    if current == NO_STATUS {
        return if side == Side::Right { columns.first().map(String::as_str) } else { None };
    }
    let index = columns.iter().position(|column| column == current)?;
    let next = match side {
        Side::Left => index.checked_sub(1)?,
        Side::Right => index + 1,
    };
    columns.get(next).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{Change, Vault};
    use std::time::Duration;

    fn board(files: &[(&str, &str, u64)]) -> (Vault, SystemTime) {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let mut vault = Vault::default();
        for (path, contents, minutes_ago) in files {
            let modified = Some(now - Duration::from_secs(minutes_ago * 60));
            vault.apply(Change::Written { path: path.into(), contents: contents.to_string(), modified });
        }
        (vault, now)
    }

    fn names(column: &ColumnView) -> Vec<&str> {
        column.rows.iter().map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn columns_follow_the_board_and_rows_the_newest_change() {
        let (vault, now) = board(&[
            ("boards/b/board.yml", "columns: [todo, doing, done]\n", 0),
            ("boards/b/old.md", "---\nstatus: todo\n---\n# Old\n", 90),
            ("boards/b/new.md", "---\nstatus: todo\n---\n# New\n", 2),
            ("boards/b/same-a.md", "---\nstatus: doing\n---\n", 5),
            ("boards/b/same-b.md", "---\nstatus: doing\n---\n", 5),
            ("boards/b/lost.md", "---\nstatus: nowhere\n---\n# Lost\n", 1),
        ]);
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        assert_eq!(columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), [NO_STATUS, "todo", "doing", "done"]);
        assert_eq!(names(&columns[0]), ["lost"], "a status that is no column: no status");
        assert_eq!(names(&columns[1]), ["new", "old"]);
        assert_eq!(names(&columns[2]), ["same-a", "same-b"], "a tie goes by id");
        assert!(columns[3].rows.is_empty());
    }

    #[test]
    fn a_row_carries_its_tags_for_the_end_of_its_meta_line() {
        let (vault, now) =
            board(&[("boards/b/sign-in.md", "---\nstatus: todo\ntags: [app, phase-5]\n---\n# Sign in\n", 3)]);
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        assert_eq!(columns[0].rows[0].tags, ["app", "phase-5"]);
    }

    #[test]
    fn a_board_filtered_to_a_tag_keeps_its_columns_and_its_cards_leave_the_tag_unsaid() {
        let (vault, now) = board(&[
            ("boards/b/board.yml", "columns: [todo, doing, done]\n", 0),
            ("boards/b/pricing.md", "---\nstatus: todo\ntags: [Web, copy]\n---\n# Pricing\n", 3),
            ("boards/b/sign-in.md", "---\nstatus: todo\ntags: [app]\n---\n# Sign in\n", 4),
            ("boards/b/site.md", "---\nstatus: done\ntags: [web]\n---\n# Site\n", 5),
        ]);
        let all =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        let web = filtered(all, &Filter::read("#web"), None);
        assert_eq!(
            web.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["todo", "doing", "done"],
            "in their places"
        );
        assert_eq!(web.iter().map(names).collect::<Vec<_>>(), [vec!["pricing"], vec![], vec!["site"]]);
        assert_eq!(web[0].rows[0].tags, ["copy"], "every card has it: none says it");
        assert!(web[2].rows[0].tags.is_empty());
    }

    #[test]
    fn a_board_filtered_to_people_shows_any_of_them_and_leaves_one_person_unsaid() {
        let (vault, now) = board(&[
            ("boards/b/board.yml", "columns: [todo, done]\n", 0),
            ("boards/b/mine.md", "---\nstatus: todo\nassignee: xd4v\ntags: [web]\n---\n# Mine\n", 3),
            ("boards/b/hers.md", "---\nstatus: todo\nassignee: marie\ntags: [web]\n---\n# Hers\n", 4),
            ("boards/b/free.md", "---\nstatus: done\n---\n# Free\n", 5),
        ]);
        let all =
            || columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        let shown = |show: &str| filtered(all(), &Filter::read(show), Some("XD4V"));
        assert_eq!(shown("@me").iter().map(names).collect::<Vec<_>>(), [vec!["mine"], vec![]]);
        assert_eq!(shown("@me")[0].rows[0].assignee, None, "every card is yours: none says it");
        let both = shown("@me @marie");
        assert_eq!(both.iter().map(names).collect::<Vec<_>>(), [vec!["mine", "hers"], vec![]]);
        assert_eq!(both[0].rows[1].assignee.as_deref(), Some("marie"), "several: each says whose");
        assert_eq!(shown("@none").iter().map(names).collect::<Vec<_>>(), [vec![], vec!["free"]]);
        assert_eq!(shown("#web @marie").iter().map(names).collect::<Vec<_>>(), [vec!["hers"], vec![]]);
        assert_eq!(shown("nothing sensible"), all(), "a view that reads nothing: every task, as it is");
    }

    #[test]
    fn a_board_s_people_are_its_assignees_most_assigned_first_in_any_case_once() {
        let (vault, _) = board(&[
            ("boards/b/a.md", "---\nstatus: todo\nassignee: marie\n---\n", 1),
            ("boards/b/b.md", "---\nstatus: todo\nassignee: Gizem\n---\n", 1),
            ("boards/b/c.md", "---\nstatus: todo\nassignee: gizem\n---\n", 1),
            ("boards/b/d.md", "---\nstatus: todo\n---\n", 1),
        ]);
        assert_eq!(people(vault.board("b").unwrap()), [("Gizem".to_string(), 2), ("marie".to_string(), 1)]);
    }

    #[test]
    fn the_title_says_the_view_the_filter_or_all_tasks_once_a_board_has_views() {
        let none = Filter::default();
        assert_eq!(crumb(None, &none, false), Crumb::Plain, "a board as it always was");
        assert_eq!(crumb(None, &none, true), Crumb::AllTasks);
        assert_eq!(crumb(Some("mine"), &Filter::read("@me"), true), Crumb::View("mine".into()));
        assert_eq!(crumb(None, &Filter::read("@me #web"), false), Crumb::Filter("#web @me".into()));
        assert_eq!(crumb(None, &Filter::read("#web"), true), Crumb::Filter("#web".into()));
    }

    #[test]
    fn filter_offers_you_the_board_s_people_no_one_then_its_tags_each_ticked_as_named() {
        let (vault, _) = board(&[
            ("boards/b/a.md", "---\nstatus: todo\nassignee: marie\ntags: [web]\n---\n", 1),
            ("boards/b/b.md", "---\nstatus: todo\nassignee: XD4V\ntags: [app, web]\n---\n", 1),
            ("boards/b/c.md", "---\nstatus: todo\nassignee: gizem\n---\n", 1),
            ("boards/b/d.md", "---\nstatus: todo\nassignee: gizem\n---\n", 1),
        ]);
        let (people, tags) = offers(vault.board("b").unwrap(), &Filter::read("#web @gizem #gone"), Some("xd4v"));
        let said = |offers: &[Offer]| offers.iter().map(|o| (o.text(), o.ticked)).collect::<Vec<_>>();
        let p = |text: &str, ticked| (text.to_string(), ticked);
        assert_eq!(said(&people), [p("me", false), p("gizem", true), p("marie", false), p("no one", false)]);
        assert_eq!(said(&tags), [p("#web", true), p("#app", false), p("#gone", true)], "named: offered, to untick");
        let (people, _) = offers(vault.board("b").unwrap(), &Filter::default(), None);
        assert_eq!(people[0].text(), "me", "you, known or not");
        assert_eq!(people.len(), 5, "you unknown: XD4V is another");
    }

    #[test]
    fn a_row_says_what_its_code_changed_after_its_id() {
        let (vault, now) = board(&[("boards/b/pane-layout.md", "---\nstatus: review\n---\n# Pane layout\n", 6)]);
        let code = |id: &TaskId| (id.as_str() == "pane-layout").then(|| "+184 \u{2212}22".to_string());
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &code, &|_, _| None);
        assert_eq!(columns[2].rows[0].meta(), "pane-layout \u{b7} +184 \u{2212}22 \u{b7} 6m ago");
    }

    #[test]
    fn a_row_says_what_it_is_and_when_it_last_changed() {
        let (vault, now) = board(&[
            ("boards/b/fix-auth.md", "---\nstatus: todo\nassignee: david\n---\n# Fix auth\n", 14),
            ("boards/b/untitled.md", "---\nstatus: review\n---\n", 60 * 50),
            ("boards/b/shipped.md", "---\nstatus: done\n---\n# Shipped\n", 3 * 24 * 60),
        ]);
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        let row = |column: usize| columns[column].rows[0].clone();
        let fix = row(0);
        assert_eq!(
            (fix.title.as_str(), fix.state, fix.assignee.as_deref()),
            ("Fix auth", RowState::Idle, Some("david"))
        );
        assert_eq!(fix.meta(), "fix-auth \u{b7} 14m ago");
        assert!(fix.tags.is_empty());
        let untitled = row(2);
        assert_eq!(untitled.title, "untitled", "no heading: the id");
        assert_eq!(untitled.state, RowState::Idle, "in review, its dot is its agents', as any task's");
        assert_eq!(untitled.meta(), "untitled \u{b7} 2d ago");
        assert_eq!(row(3).state, RowState::Done, "the last column");
        assert_eq!(row(3).meta(), "shipped \u{b7} done 3d ago", "done, and when (`oyez-board`)");
    }

    #[test]
    fn a_check_that_failed_lights_a_coral_dot_unless_an_agent_is_at_it() {
        use crate::agents::Report;
        use crate::space::PaneId;
        let (vault, now) = board(&[
            ("boards/b/stopped.md", "---\nstatus: review\n---\n# Stopped\n", 1),
            ("boards/b/fixing.md", "---\nstatus: review\n---\n# Fixing\n", 1),
        ]);
        let failed = |_: &TaskId, _: &str| Some(Card::Failed { hook: "cargo test".into(), repo: None, at: now });
        let mut agents = Agents::default();
        agents.report(&TaskId::parse("fixing").unwrap(), PaneId(0), Report::Working, now);
        let columns = columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &failed);
        let row = |id: &str| columns.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        assert_eq!(row("stopped").state, RowState::Failed, "check failed: coral");
        assert_eq!(row("fixing").state, RowState::Working, "an agent at it says so first");
    }

    #[test]
    fn a_hook_running_breathes_violet_and_says_itself_unless_an_agent_is_at_it() {
        use crate::agents::Report;
        use crate::space::PaneId;
        let (vault, now) = board(&[
            ("boards/b/pushing.md", "---\nstatus: review\n---\n# Pushing\n", 1),
            ("boards/b/fixing.md", "---\nstatus: review\n---\n# Fixing\n", 1),
            ("boards/b/asking.md", "---\nstatus: review\n---\n# Asking\n", 1),
        ]);
        let since = now - Duration::from_secs(3);
        let running = |_: &TaskId, _: &str| Some(Card::Running { hook: "push".into(), since });
        let mut agents = Agents::default();
        agents.report(&TaskId::parse("fixing").unwrap(), PaneId(0), Report::Working, now);
        agents.report(&TaskId::parse("asking").unwrap(), PaneId(0), Report::NeedsYou, now);
        let columns = columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &running);
        let row = |id: &str| columns.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        let pushing = row("pushing");
        assert_eq!(pushing.state, RowState::Automating, "its hooks at work: violet");
        let push = Last::Doing(Doing { word: Some("push".into()), time: "3s".into() });
        assert_eq!(pushing.last, Some(push), "the hook, as `testing 16s`");
        assert_eq!(pushing.meta(), "pushing \u{b7} push 3s", "what it is doing in place of its age");
        assert_eq!(row("fixing").state, RowState::Working, "an agent at work says so first");
        assert_eq!(row("fixing").meta(), "fixing \u{b7} 0s", "thinking: its dot says it, its line for how long");
        assert_eq!(row("asking").state, RowState::Waiting);
        assert_eq!(state(None, Some(&Card::Running { hook: "push".into(), since }), true), RowState::Automating);
        assert_eq!(state(None, Some(&Card::Failed { hook: "x".into(), repo: None, at: now }), false), RowState::Failed);
        assert_eq!(state(None, Some(&Card::Said("\u{2713} 1 check".into())), true), RowState::Done);
    }

    #[test]
    fn a_task_s_agents_light_its_dot_and_say_themselves_in_its_meta_line() {
        use crate::agents::Report;
        use crate::space::PaneId;
        let (vault, now) = board(&[
            ("boards/b/drag-cards.md", "---\nstatus: todo\n---\n# Drag\n", 30),
            ("boards/b/pane-layout.md", "---\nstatus: done\n---\n# Layout\n", 30),
            ("boards/b/quiet.md", "---\nstatus: todo\n---\n# Quiet\n", 30),
        ]);
        let mut agents = Agents::default();
        let id = |id: &str| TaskId::parse(id).unwrap();
        let minutes_ago = |minutes: u64| now - std::time::Duration::from_secs(minutes * 60);
        agents.report(&id("drag-cards"), PaneId(0), Report::Working, minutes_ago(20));
        agents.report(&id("drag-cards"), PaneId(1), Report::NeedsYou, minutes_ago(12));
        agents.report(&id("pane-layout"), PaneId(0), Report::Done, minutes_ago(6));
        let columns = columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let row = |id: &str| columns.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        let doing = |word: &str, time: &str| Some(Last::Doing(Doing { word: Some(word.into()), time: time.into() }));
        let drag = row("drag-cards");
        assert_eq!((drag.state, drag.parts.as_slice()), (RowState::Working, ["drag-cards".to_string()].as_slice()));
        assert_eq!(drag.last, doing("2 agents, 1 needs you", "12m"), "its agents, and since when: no age");
        assert_eq!(drag.agents, [Lit::Waiting, Lit::Working], "a dot each, waiting on you first");
        let layout = row("pane-layout");
        assert!(layout.agents.is_empty(), "one agent: its one dot");
        assert_eq!(
            (layout.state, layout.meta().as_str()),
            (RowState::Waiting, "pane-layout \u{b7} 6m"),
            "a turn over is blue until seen: its dot says it, its line since when"
        );
        let quiet = row("quiet");
        assert_eq!((quiet.state, quiet.meta().as_str()), (RowState::Idle, "quiet \u{b7} 30m ago"));
        assert_eq!(quiet.last, Some(Last::Age("30m ago".into())));

        // A command running says itself, unless an agent waits on you.
        let running =
            crate::agents::Running { line: Some("cargo test".into()), started: minutes_ago(4), quiet_since: None };
        agents.set_running(&id("quiet"), PaneId(0), Some(running.clone()));
        agents.set_running(&id("drag-cards"), PaneId(0), Some(running));
        let again = super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let row = |id: &str| again.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        assert_eq!(row("quiet").last, doing("testing", "4m"), "a test run");
        assert_eq!(row("drag-cards").last, doing("2 agents, 1 needs you", "12m"), "an agent waiting on you first");
        // One agent at work: what it runs says the word, else it thinks.
        agents.report(&id("quiet"), PaneId(1), Report::Working, minutes_ago(3));
        agents.set_running(&id("quiet"), PaneId(0), None);
        let thinking =
            super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let quiet = thinking.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == "quiet").unwrap();
        assert_eq!(quiet.meta(), "quiet \u{b7} 3m", "thinking: its dot says it");
        let build =
            crate::agents::Running { line: Some("cargo build".into()), started: minutes_ago(1), quiet_since: None };
        agents.set_running(&id("quiet"), PaneId(2), Some(build));
        let running =
            super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let quiet = running.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == "quiet").unwrap();
        assert_eq!(quiet.last, doing("running", "1m"), "another command");
    }

    #[test]
    fn a_card_says_its_checks_never_what_its_agent_wrote() {
        let implementation = "## Implementation\nPane layout saves on every change. Sizes are ratios.\n";
        let (vault, now) = board(&[
            ("boards/b/board.yml", "columns: [todo, review, done]\n", 0),
            ("boards/b/passed.md", &format!("---\nstatus: review\n---\n# Passed\n\n{implementation}"), 6),
            ("boards/b/failed.md", "---\nstatus: done\n---\n# Failed\n", 2),
            ("boards/b/early.md", &format!("---\nstatus: todo\n---\n# Early\n\n{implementation}"), 1),
        ]);
        let checks = |task: &TaskId, column: &str| match (task.as_str(), column) {
            ("passed", "review") => Some(Card::Said("\u{2713} 2 checks".to_string())),
            ("failed", "done") => Some(Card::Failed {
                hook: "bring main in".into(),
                repo: Some("oyez".into()),
                at: now - Duration::from_secs(240),
            }),
            _ => None,
        };
        let columns = columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &checks);
        let row = |id: &str| columns.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        let passed = row("passed");
        assert_eq!(passed.meta(), "passed \u{b7} \u{2713} 2 checks \u{b7} 6m ago", "as drawn: after its code");
        let failed = row("failed");
        assert_eq!(failed.meta(), "failed \u{b7} hook failed", "in place of its age, as what it is doing is");
        assert_eq!(
            failed.last,
            Some(Last::Failed { what: "bring main in failed".into(), context: "in oyez \u{b7} 4m ago".into() }),
            "the whole of it, under the pointer (David, 30 December 2026)"
        );
    }

    #[test]
    fn an_empty_board_says_what_a_task_is_first_then_how_to_fill_it() {
        let first = Vault::from_raw([("boards/tasks/board.yml", "columns: [todo, done]\n")]);
        let said = empty(first.board("tasks").unwrap(), &first);
        assert_eq!(said, Some(Empty::Vault), "nothing anywhere yet");
        let said = said.unwrap();
        assert_eq!(said.title(), "no tasks yet");
        assert_eq!(
            said.text(),
            "A task is a markdown file. Each one opens in its own space, where an agent works on it."
        );
        let more = Vault::from_raw([
            ("boards/ideas/board.yml", "columns: [todo, done]\n"),
            ("boards/core/x.md", "---\nstatus: todo\n---\n# X\n"),
        ]);
        let ideas = empty(more.board("ideas").unwrap(), &more).unwrap();
        assert_eq!(
            (ideas.title(), ideas.text()),
            ("ideas is empty".to_string(), "Add a task, or put a markdown file in boards/ideas.".to_string())
        );
        assert_eq!(empty(more.board("core").unwrap(), &more), None, "a board with a task says nothing");
    }

    #[test]
    fn the_column_beside_a_task_stops_at_the_board_s_edges() {
        let (vault, _) = board(&[
            ("boards/b/first.md", "---\nstatus: todo\n---\n", 0),
            ("boards/b/middle.md", "---\nstatus: review\n---\n", 0),
            ("boards/b/lost.md", "---\nstatus: nowhere\n---\n", 0),
        ]);
        let board = vault.board("b").unwrap();
        let id = |s: &str| TaskId::parse(s).unwrap();
        assert_eq!(beside(board, &id("first"), Side::Right), Some("ongoing"));
        assert_eq!(beside(board, &id("first"), Side::Left), None, "the first column");
        assert_eq!(beside(board, &id("middle"), Side::Left), Some("ongoing"));
        assert_eq!(beside(board, &id("middle"), Side::Right), Some("done"));
        assert_eq!(beside(board, &id("lost"), Side::Right), Some("todo"), "out of no status, into the first column");
        assert_eq!(beside(board, &id("lost"), Side::Left), None);
        assert_eq!(beside(board, &id("missing"), Side::Right), None);
    }

    #[test]
    fn tasks_with_no_status_or_one_the_board_has_not_are_in_a_no_status_column_first() {
        let (vault, now) = board(&[
            ("boards/b/notes.md", "# Notes\nno frontmatter\n", 0),
            ("boards/b/lost.md", "---\nstatus: nowhere\n---\n", 0),
            ("boards/b/first.md", "---\nstatus: todo\n---\n", 0),
        ]);
        let shown =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        let names: Vec<&str> = shown.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(names, [NO_STATUS, "todo", "ongoing", "review", "done"]);
        let ids: Vec<&str> = shown[0].rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["lost", "notes"]);
        assert_eq!(shown[0].rows[1].title, "Notes", "a file with nothing but its text: its heading");
        let (tidy, now) = board(&[("boards/b/first.md", "---\nstatus: todo\n---\n", 0)]);
        let shown =
            columns(tidy.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        assert_eq!(shown[0].name, "todo", "no such task, no such column");
    }

    #[test]
    fn a_task_whose_pane_rang_says_bell() {
        let (vault, now) = board(&[("boards/b/fix-auth.md", "---\nstatus: todo\n---\n# Fix auth\n", 2)]);
        let rang = BTreeSet::from([TaskId::parse("fix-auth").unwrap()]);
        let shown = columns(vault.board("b").unwrap(), now, &rang, &Agents::default(), &|_| None, &|_, _| None);
        assert_eq!(shown[0].rows[0].meta(), "fix-auth \u{b7} bell \u{b7} 2m ago");
        let plain = Vault::from_raw([("boards/b/plain.md", "---\nstatus: todo\n---\n")]);
        let rang = BTreeSet::from([TaskId::parse("plain").unwrap()]);
        assert_eq!(
            columns(plain.board("b").unwrap(), now, &rang, &Agents::default(), &|_| None, &|_, _| None)[0].rows[0]
                .meta(),
            "plain \u{b7} bell"
        );
    }

    #[test]
    fn a_task_with_no_time_says_only_its_id() {
        let vault = Vault::from_raw([("boards/b/plain.md", "---\nstatus: todo\n---\n# Plain\n")]);
        let columns = columns(
            vault.board("b").unwrap(),
            SystemTime::now(),
            &BTreeSet::new(),
            &Agents::default(),
            &|_| None,
            &|_, _| None,
        );
        assert_eq!(columns[0].rows[0].meta(), "plain");
    }
}
