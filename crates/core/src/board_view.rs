//! A board as its screen shows it (decisions.md §6 Board, `mockups/oyez-board.html`): columns
//! in `board.yml`'s order, each with its task rows, newest change first. Pure: built from a board
//! and the time now, so the app only draws it.

use std::collections::BTreeSet;
use std::time::SystemTime;

use crate::agents::{Agents, Lit};
use crate::board::{ColumnState, Pie};
use crate::card::Part;
use crate::checks::Card;
use crate::date;
use crate::tags::Filter;
use crate::task::TaskId;
use crate::vault::{Board, NO_STATUS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnView {
    pub name: String,
    /// Done or canceled (`BoardConfig::is_finished`): its cards quiet.
    pub finished: bool,
    /// Its state drawn (`BoardConfig::pies`): before its name, and the dot of a card in it with no
    /// agent live.
    pub pie: Pie,
    pub rows: Vec<RowView>,
}

/// How a task's dot reads (`oyez-task-states`): its agents' state while any shows (working,
/// waiting on you), else its column's hooks running (violet), else a check that failed (coral),
/// else quiet: idle, or done in a finished column. One rule for every column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Idle,
    /// An agent works on it.
    Working,
    /// An agent waits on you.
    Waiting,
    /// In a finished column (done or canceled), it goes quiet.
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
    /// Its column's pie: its dot while no agent is live in it and nothing runs or failed there
    /// (`Idle`, `Done`), as its column's header draws it.
    pub pie: Pie,
    /// Its agents' dots when it has several, stacked where its one dot sits (`TaskAgents::dots`);
    /// empty with one agent or none, its dot `state`.
    pub agents: Vec<Lit>,
    pub assignee: Option<String>,
    /// Its tags, whole, after its line or on lines of their own (`card::tags`).
    pub tags: Vec<String>,
    /// What is happening on it, the most important first (`card::Part`): a hook that failed,
    /// what its agents need from you, its column's hook running, a command running, `bell`.
    pub now: Vec<Part>,
    /// At rest, what its work has: what its code changed, its checks (`+184 −22`, `✓ 2 checks`).
    pub work: Vec<String>,
    /// What only its tip says: how many agents (its dots show 3 at most), how long one has
    /// thought, when it last changed.
    pub aside: Vec<String>,
    /// A hook that failed in its column: which (`bring main in failed`), then where and when
    /// (`in oyez · 4m ago`), for its tip.
    pub failed: Option<(String, String)>,
}

impl RowView {
    /// Everything it says, in order, wherever it shows (its line, its tip): `needs permission 3m ·
    /// 2 agents, 1 needs you`.
    pub fn said(&self) -> String {
        let now = self.now.iter().map(Part::text);
        let all: Vec<String> = now.chain(self.work.iter().cloned()).chain(self.aside.iter().cloned()).collect();
        all.join(crate::card::SEPARATOR)
    }
}

/// `rang`: tasks whose pane rang the bell while their space was out of view: their card says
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
    let config = board.config();
    let (all_states, all_pies) = (config.states(), config.pies());
    // `no status` is none of the board's columns: not started, an empty ring.
    let at = |name: &str| config.columns.iter().position(|column| column == name);
    let states: Vec<_> =
        names.iter().map(|name| at(name).map_or(ColumnState::NotStarted, |at| all_states[at])).collect();
    let pies: Vec<_> = names.iter().map(|name| at(name).map_or(Pie::Empty, |at| all_pies[at])).collect();
    let mut columns: Vec<ColumnView> = names
        .iter()
        .zip(states.iter().zip(&pies))
        .map(|(name, (state, pie))| ColumnView {
            name: name.to_string(),
            finished: state.is_finished(),
            pie: *pie,
            rows: Vec::new(),
        })
        .collect();
    for task in tasks {
        let column = board.column_of(task);
        let index = names.iter().position(|name| *name == column).unwrap_or(0);
        // Its agents first: they are live. Without, the column says.
        let working = agents.of_task(&task.id);
        let for_how_long = |since: SystemTime| date::short(now.duration_since(since).unwrap_or_default());
        let ago = |since: SystemTime| date::ago(now.duration_since(since).unwrap_or_default());
        // Its checks in the column it is in: passing ones are its work, a failure what is
        // happening, a hook running what it is doing.
        let card = checks(&task.id, column);
        let state = state(working.lit(), card.as_ref(), states[index].is_finished());
        // What is happening on it, the most important first (`oyez-card`): a failure, what its
        // agents need from you, its column's hook running, a command running, a bell.
        let mut happening = Vec::new();
        let mut failed = None;
        let mut work: Vec<String> = code(&task.id).into_iter().collect();
        let mut hook = None;
        match card {
            Some(Card::Failed { hook, repo, at }) => {
                let ago = ago(at);
                let context = match repo {
                    Some(repo) => say!("in {repo} \u{b7} {ago}"),
                    None => ago,
                };
                // As the status bar says it: one message, `{title} failed` (`docs/messages.md`).
                let title = hook;
                happening.push(Part::Failed);
                failed = Some((say!("{title} failed"), context));
            }
            Some(Card::Running { hook: running, since }) => hook = Some((running, since)),
            Some(Card::Said(words)) => work.push(words),
            None => {}
        }
        if let Some(words) = working.need() {
            let since = working.since.map(for_how_long).unwrap_or_default();
            happening.push(Part::Need { words: words.to_string(), since });
        }
        if let Some((word, since)) = hook {
            happening.push(Part::Doing { word, time: for_how_long(since) });
        }
        if let Some(running) = agents.running(&task.id) {
            happening.push(match running.quiet_since {
                Some(quiet) => Part::Doing { word: "quiet".into(), time: for_how_long(quiet) },
                None => {
                    let line = running.line.as_deref().unwrap_or_default();
                    let word = if crate::results::might_say(line) { "testing" } else { "running" };
                    Part::Doing { word: word.into(), time: for_how_long(running.started) }
                }
            });
        }
        if rang.contains(&task.id) {
            happening.push(Part::Bell);
        }
        // What only its tip says: how many agents (its dots show them), how long one has thought;
        // with no agent and no failure saying when, its age (`done 2d ago`, `canceled 2d ago` in a
        // finished column).
        let mut aside = Vec::new();
        let count = working.working + working.needs_you + working.done;
        if let Some(several) = working.words() {
            aside.push(several);
        } else if working.working == 1 {
            aside.push(format!("thinking {}", working.since.map(for_how_long).unwrap_or_default()));
        }
        if count == 0 && failed.is_none() {
            aside.extend(task.modified.map(|since| {
                let ago = ago(since);
                if states[index].is_finished() { format!("{} {ago}", states[index].name()) } else { ago }
            }));
        }
        columns[index].rows.push(RowView {
            id: task.id.clone(),
            title: task.title.clone().unwrap_or_else(|| task.id.to_string()),
            state,
            pie: pies[index],
            agents: working.dots(),
            assignee: task.assignee.clone(),
            tags: task.tags.clone(),
            now: happening,
            work,
            aside,
            failed,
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
/// done in a finished column.
pub fn state(lit: Option<Lit>, checks: Option<&Card>, finished: bool) -> RowState {
    match lit {
        Some(Lit::Working) => RowState::Working,
        Some(Lit::Waiting) => RowState::Waiting,
        None => match checks {
            Some(Card::Running { .. }) => RowState::Automating,
            Some(Card::Failed { .. }) => RowState::Failed,
            _ if finished => RowState::Done,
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
    fn a_row_carries_its_tags() {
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
    fn a_row_at_rest_says_what_its_code_changed_its_age_left_to_its_tip() {
        let (vault, now) = board(&[("boards/b/pane-layout.md", "---\nstatus: review\n---\n# Pane layout\n", 6)]);
        let code = |id: &TaskId| (id.as_str() == "pane-layout").then(|| "+184 \u{2212}22".to_string());
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &code, &|_, _| None);
        let row = &columns[2].rows[0];
        assert_eq!(
            (row.now.as_slice(), row.work.as_slice()),
            ([].as_slice(), ["+184 \u{2212}22".to_string()].as_slice())
        );
        assert_eq!(row.aside, ["6m ago"]);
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
        assert_eq!(fix.said(), "14m ago", "its id is its own line, drawn from `id`");
        assert!(fix.now.is_empty() && fix.work.is_empty() && fix.tags.is_empty());
        let untitled = row(2);
        assert_eq!(untitled.title, "untitled", "no heading: the id");
        assert_eq!(untitled.state, RowState::Idle, "in review, its dot is its agents', as any task's");
        assert_eq!(untitled.aside, ["2d ago"]);
        assert_eq!(row(3).state, RowState::Done, "a done column");
        assert_eq!(row(3).aside, ["done 3d ago"], "done, and when, in its tip");
    }

    #[test]
    fn done_and_canceled_columns_are_both_quiet_wherever_they_sit() {
        let (vault, now) = board(&[
            ("boards/b/board.yml", "columns: [todo, ongoing, done, canceled]\n", 0),
            ("boards/b/shipped.md", "---\nstatus: done\n---\n# Shipped\n", 60),
            ("boards/b/dropped.md", "---\nstatus: canceled\n---\n# Dropped\n", 2 * 60),
            ("boards/b/going.md", "---\nstatus: ongoing\n---\n# Going\n", 5),
        ]);
        let columns =
            columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &Agents::default(), &|_| None, &|_, _| None);
        let finished: Vec<_> = columns.iter().map(|column| column.finished).collect();
        assert_eq!(finished, [false, false, true, true]);
        use crate::board::Pie;
        let pies: Vec<_> = columns.iter().map(|column| column.pie).collect();
        assert_eq!(
            pies,
            [Pie::Empty, Pie::Share { filled: 1, of: 2 }, Pie::Full, Pie::Struck],
            "its header's, and its cards'"
        );
        let (going, shipped, dropped) = (&columns[1].rows[0], &columns[2].rows[0], &columns[3].rows[0]);
        assert_eq!((going.state, shipped.state, dropped.state), (RowState::Idle, RowState::Done, RowState::Done));
        assert_eq!(dropped.aside, ["canceled 2h ago"], "finished, and when, in its tip");
        assert_eq!((going.pie, dropped.pie), (Pie::Share { filled: 1, of: 2 }, Pie::Struck), "a card has its column's");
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
        assert_eq!(row("stopped").now, [Part::Failed], "said whatever the dot is");
        assert_eq!(row("stopped").failed, Some(("cargo test failed".into(), "now".into())));
        assert!(row("stopped").aside.is_empty(), "the failure says when");
        assert_eq!(row("fixing").state, RowState::Working, "an agent at it says so first");
        assert_eq!(row("fixing").now, [Part::Failed], "and the card still says what failed");
    }

    #[test]
    fn a_hook_running_breathes_violet_and_says_itself() {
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
        let push = Part::Doing { word: "push".into(), time: "3s".into() };
        assert_eq!(pushing.now, std::slice::from_ref(&push), "the hook, as `testing 16s`");
        assert_eq!(pushing.aside, ["1m ago"]);
        assert_eq!(row("fixing").state, RowState::Working, "an agent at work lights the dot");
        assert_eq!(row("fixing").now, std::slice::from_ref(&push), "and the line says the hook the dot cannot");
        assert_eq!(row("fixing").aside, ["thinking 0s"], "thinking: its dot says it, its tip for how long");
        assert_eq!(row("asking").state, RowState::Waiting);
        let needs = Part::Need { words: "needs you".into(), since: "0s".into() };
        assert_eq!(row("asking").now, [needs, push], "what it needs from you first");
        assert_eq!(state(None, Some(&Card::Running { hook: "push".into(), since }), true), RowState::Automating);
        assert_eq!(state(None, Some(&Card::Failed { hook: "x".into(), repo: None, at: now }), false), RowState::Failed);
        assert_eq!(state(None, Some(&Card::Said("\u{2713} 1 check".into())), true), RowState::Done);
    }

    #[test]
    fn a_task_s_agents_light_its_dot_and_say_what_they_need_from_you() {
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
        let doing = |word: &str, time: &str| Part::Doing { word: word.into(), time: time.into() };
        let need = |words: &str, since: &str| Part::Need { words: words.into(), since: since.into() };
        let drag = row("drag-cards");
        assert_eq!(drag.state, RowState::Working);
        assert_eq!(drag.now, [need("needs you", "12m")], "what it needs from you, and since when");
        assert_eq!(drag.aside, ["2 agents, 1 needs you"], "how many, in its tip: its dots show them");
        assert_eq!(drag.agents, [Lit::Waiting, Lit::Working], "a dot each, waiting on you first");
        let layout = row("pane-layout");
        assert!(layout.agents.is_empty(), "one agent: its one dot");
        assert_eq!(
            (layout.state, layout.now.as_slice()),
            (RowState::Waiting, [need("finished", "6m")].as_slice()),
            "a turn over is blue until seen, and says it is over, not stuck"
        );
        let quiet = row("quiet");
        assert_eq!((quiet.state, quiet.said().as_str()), (RowState::Idle, "30m ago"));

        // A command running says itself, after what an agent needs from you.
        let running =
            crate::agents::Running { line: Some("cargo test".into()), started: minutes_ago(4), quiet_since: None };
        agents.set_running(&id("quiet"), PaneId(0), Some(running.clone()));
        agents.set_running(&id("drag-cards"), PaneId(2), Some(running));
        let again = super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let row = |id: &str| again.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == id).unwrap().clone();
        assert_eq!(row("quiet").now, [doing("testing", "4m")], "a test run");
        assert_eq!(
            row("drag-cards").now,
            [need("needs you", "12m"), doing("testing", "4m")],
            "an agent waiting on you first, then what runs"
        );
        // One agent at work: what it runs says the word, else it thinks.
        agents.report(&id("quiet"), PaneId(1), Report::Working, minutes_ago(3));
        agents.set_running(&id("quiet"), PaneId(0), None);
        let thinking =
            super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let quiet = thinking.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == "quiet").unwrap();
        assert!(quiet.now.is_empty(), "thinking: its dot says it");
        assert_eq!(quiet.aside, ["thinking 3m"], "and its tip for how long");
        let build =
            crate::agents::Running { line: Some("cargo build".into()), started: minutes_ago(1), quiet_since: None };
        agents.set_running(&id("quiet"), PaneId(2), Some(build));
        let running =
            super::columns(vault.board("b").unwrap(), now, &BTreeSet::new(), &agents, &|_| None, &|_, _| None);
        let quiet = running.iter().flat_map(|c| &c.rows).find(|row| row.id.as_str() == "quiet").unwrap();
        assert_eq!(quiet.now, [doing("running", "1m")], "another command");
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
        assert_eq!(passed.work, ["\u{2713} 2 checks"], "as drawn: after its code");
        let failed = row("failed");
        assert_eq!(failed.now, [Part::Failed]);
        assert_eq!(
            failed.failed,
            Some(("bring main in failed".into(), "in oyez \u{b7} 4m ago".into())),
            "the whole of it, in its tip (David, 30 December 2026)"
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
        assert_eq!(shown[0].rows[0].now, [Part::Bell]);
        assert_eq!(shown[0].rows[0].said(), "bell \u{b7} 2m ago");
        let plain = Vault::from_raw([("boards/b/plain.md", "---\nstatus: todo\n---\n")]);
        let rang = BTreeSet::from([TaskId::parse("plain").unwrap()]);
        assert_eq!(
            columns(plain.board("b").unwrap(), now, &rang, &Agents::default(), &|_| None, &|_, _| None)[0].rows[0]
                .said(),
            "bell"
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
        assert_eq!(columns[0].rows[0].said(), "", "nothing to say: its title and id");
    }
}
