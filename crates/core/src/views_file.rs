//! The vault's `views.yml`: the boards' saved views, the same for everyone who opens the vault
//! (`docs/plans/board-views.md`).
//!
//! ```yaml
//! views:
//!   - name: mine
//!     show: "@me"
//!   - name: phase 5
//!     show: "#phase-5"
//!     boards: [oyez]
//! ```

use std::path::{Path, PathBuf};

use crate::repos_file::{ended, insert_lines, numbered};
use crate::task::EditError;
use crate::task::frontmatter::{self, Value, scalar_text};
use crate::text::line_ending;
use crate::yaml::{self, Entry, Item, Layout, Node, ParseError};

/// Where it is in a vault: at its root, beside `repos.yml`.
pub const FILE: &str = "views.yml";

/// A view as written: its name, what it shows (`#tags @people`, `tags::Filter`), and the boards
/// it is on (`None`: every board).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub name: String,
    pub show: String,
    pub boards: Option<Vec<String>>,
}

impl View {
    /// Whether it shows on `board`.
    pub fn on(&self, board: &str) -> bool {
        self.boards.as_ref().is_none_or(|boards| boards.iter().any(|named| named == board))
    }
}

/// `views.yml` as read: its views in order, and what is left out, each with its line and why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Views {
    pub views: Vec<View>,
    /// Each view's line, in the same order.
    pub lines: Vec<usize>,
    pub bad: Vec<(usize, String)>,
}

impl Views {
    /// Read forgivingly: a view with no name is left out, a key it does not know is passed over,
    /// each said with its line; only what cannot be read at all is an error.
    pub fn from_raw(raw: &str) -> Result<Views, ParseError> {
        let mut views = Views::default();
        for entry in yaml::parse_config(&numbered(raw))? {
            if entry.key != "views" {
                views.bad.push((entry.line, say!("`{}` is not read: views go under `views:`", entry.key)));
                continue;
            }
            let lines = item_lines(raw, &entry);
            match entry.value {
                Node::Items(items) => {
                    for (at, item) in items.into_iter().enumerate() {
                        let line = lines.get(at).copied().unwrap_or(entry.line);
                        match item {
                            Item::Map(keys) => {
                                if let Some(view) = view_of(&keys, &mut views.bad) {
                                    views.views.push(view);
                                    views.lines.push(line);
                                }
                            }
                            Item::Text(_) => views.bad.push((line, say!("a view is keys: its `name`, and `show:`"))),
                        }
                    }
                }
                Node::List(items) => {
                    let said = say!("a view is keys: its `name`, and `show:`");
                    views.bad.extend(
                        (0..items.len()).map(|at| (lines.get(at).copied().unwrap_or(entry.line), said.clone())),
                    );
                }
                Node::Text(text) if text.trim().is_empty() => {}
                _ => views.bad.push((entry.line, say!("`views:` is a list of views, one `- name:` each"))),
            }
        }
        Ok(views)
    }

    /// Each board a view names that `known` does not, with the view's line: that view shows
    /// nowhere until the file is edited (a board renamed by hand, or deleted).
    pub fn unknown_boards(&self, known: impl Fn(&str) -> bool) -> Vec<(usize, String)> {
        let named = self
            .views
            .iter()
            .zip(&self.lines)
            .flat_map(|(view, line)| view.boards.iter().flatten().map(move |board| (*line, &view.name, board)));
        named
            .filter(|(_, _, board)| !known(board))
            .map(|(line, name, board)| (line, say!("the view `{name}` names `{board}`, which is not a board here")))
            .collect()
    }

    /// What it gets wrong, each with its line, boards `known` does not have among them, as
    /// `oyez check` and the status bar say it; none when nothing.
    pub fn mistakes(&self, known: impl Fn(&str) -> bool) -> Option<String> {
        let mut bad = self.bad.clone();
        bad.extend(self.unknown_boards(known));
        bad.sort_by_key(|(line, _)| *line);
        let said: Vec<String> = bad.iter().map(|(line, why)| say!("line {line}: {why}")).collect();
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// The views shown on `board`, in the file's order.
    pub fn on<'a>(&'a self, board: &'a str) -> impl Iterator<Item = &'a View> + 'a {
        self.views.iter().filter(move |view| view.on(board))
    }
}

/// The view `keys` write, when they name it; what they get wrong said in `bad`.
fn view_of(keys: &[Entry], bad: &mut Vec<(usize, String)>) -> Option<View> {
    let text = |key: &str| match keys.iter().find(|entry| entry.key == key).map(|entry| &entry.value) {
        Some(Node::Text(text)) => text.trim().to_string(),
        _ => String::new(),
    };
    for odd in keys.iter().filter(|entry| !matches!(entry.key.as_str(), "name" | "show" | "boards")) {
        bad.push((odd.line, say!("`{}` is not part of a view (it has `name`, `show` and `boards`)", odd.key)));
    }
    let boards = keys.iter().find(|entry| entry.key == "boards").map(|entry| match &entry.value {
        Node::List(boards) => boards.clone(),
        Node::Text(board) if !board.trim().is_empty() => vec![board.trim().to_string()],
        _ => Vec::new(),
    });
    let name = text("name");
    if name.is_empty() {
        let line = keys.first().map_or(0, |entry| entry.line);
        bad.push((line, say!("a view with no `name` is left out")));
        return None;
    }
    Some(View { name, show: text("show"), boards })
}

/// The line of each `- ` item of `entry`, a block list, in order.
fn item_lines(raw: &str, entry: &Entry) -> Vec<usize> {
    let Layout::Block { indent } = &entry.layout else { return Vec::new() };
    let first = raw[..entry.span.start].matches('\n').count() + 1;
    let owned = &raw[entry.span.clone()];
    let item = format!("{indent}-");
    owned
        .lines()
        .enumerate()
        .filter(|(_, line)| line.starts_with(&item) && !line[item.len()..].starts_with(|c: char| !c.is_whitespace()))
        .map(|(at, _)| first + at)
        .collect()
}

/// The vault at `root`'s `views.yml` as read; none there reads as no views. Disk: off the UI
/// thread.
pub fn load(root: &Path) -> Result<Views, String> {
    Views::from_raw(&raw_at(root)?).map_err(|e| say!("{FILE} cannot be read: {e}"))
}

/// Saves the view `name` showing `show` on `board` in the vault at `root` (`with_view`), the file
/// made when it is not there. Disk: off the UI thread.
pub fn add_view(root: &Path, name: &str, show: &str, board: Option<&str>) -> Result<(), String> {
    rewrite(root, |raw| with_view(raw, name, show, board))
}

/// Board `from` renamed `to` in the vault at `root`'s `views.yml`, when it names it. Disk.
pub fn rename_board(root: &Path, from: &str, to: &str) -> Result<(), String> {
    rewrite(root, |raw| with_board_renamed(raw, from, to))
}

/// The file at `root` as `edit` makes it, written only when that changes it.
fn rewrite(root: &Path, edit: impl FnOnce(&str) -> Result<String, EditError>) -> Result<(), String> {
    let raw = raw_at(root)?;
    let edited = edit(&raw).map_err(|e| e.to_string())?;
    if edited == raw {
        return Ok(());
    }
    crate::fs::write_atomic(&root.join(FILE), edited.as_bytes())
        .map_err(|e| say!("{FILE} could not be written: {}.", crate::words::disk(&e)))
}

/// The file's text; empty when it is not there.
fn raw_at(root: &Path) -> Result<String, String> {
    match std::fs::read_to_string(root.join(FILE)) {
        Ok(raw) => Ok(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(say!("{FILE} could not be read: {}.", crate::words::unread(&e))),
    }
}

/// The vault at `root`'s `views.yml`, to be edited by hand: made when it is not there, saying how
/// a view is written. Disk: off the UI thread.
pub fn file_to_edit(root: &Path) -> Result<PathBuf, String> {
    let path = root.join(FILE);
    match crate::fs::write_new(&path, HOW.as_bytes()) {
        // There already, or written meanwhile: that one is edited.
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
            Err(say!("{FILE} could not be made: {}.", crate::words::disk(&e)))
        }
        _ => Ok(path),
    }
}

/// What a new `views.yml` says: how a view is written.
const HOW: &str = "# The views of this vault's boards, the same for everyone who opens it. A view shows the tasks
# with every #tag it names, assigned to any @person it names (@me is whoever looks, @none no
# one); with boards:, only on those boards.
#
# views:
#   - name: mine
#     show: \"@me\"
#   - name: web
#     show: \"#web\"
#     boards: [oyez]
";

/// What `views.yml` at `root` gets wrong, each with its line, boards `known` does not have among
/// them, as `oyez check` and the status bar say it. None when it reads, or is not there. Disk.
pub fn problem(root: &Path, known: impl Fn(&str) -> bool) -> Option<crate::vault::Problem> {
    let path = PathBuf::from(FILE);
    let message = match load(root) {
        Ok(views) => views.mistakes(known)?,
        Err(why) => why,
    };
    Some(crate::vault::Problem { path, message })
}

/// `raw` with the view `name` showing `show` on `board` (`None`: every board): appended under
/// `views:`, the key made when the file has none; a view of that name shown there already shows
/// `show` instead. The rest of the file as it was, and the edit read back before it is kept.
pub fn with_view(raw: &str, name: &str, show: &str, board: Option<&str>) -> Result<String, EditError> {
    let (name, show) = (name.trim(), show.trim());
    if name.is_empty() {
        return Err(EditError::Invalid(say!("a view has a name")));
    }
    let views = read(raw)?;
    let here = |view: &View| match board {
        Some(board) => view.on(board),
        None => view.boards.is_none(),
    };
    let same = |view: &View| crate::tags::same(&view.name, name) && here(view);
    let mut expected = views.views.clone();
    let eol = line_ending(raw);
    let entries = yaml::parse_config(&numbered(raw)).map_err(|e| invalid(&e))?;
    let listed = entries.iter().find(|entry| entry.key == "views");
    if let Some(at) = expected.iter().position(same) {
        if expected[at].show == show {
            return Ok(raw.to_string());
        }
        expected[at].show = show.to_string();
        let keys = listed.and_then(|entry| nth_view_keys(entry, at)).ok_or_else(unread)?;
        let text = match keys.iter().find(|key| key.key == "show") {
            Some(key) => frontmatter::replace(raw, "show", &key.span, &key.layout, &Value::Text(show.to_string())),
            None => {
                let last = keys.last().ok_or_else(unread)?;
                let indent = indent_of(raw, last.span.start);
                insert_lines(raw, last.span.end, &format!("{indent}show: {}{eol}", scalar_text(show, false)))
            }
        };
        return verified(text, &expected);
    }
    expected.push(View { name: name.to_string(), show: show.to_string(), boards: board.map(|b| vec![b.to_string()]) });
    let item = |indent: &str| {
        let keys = format!("{indent}  ");
        let boards =
            board.map(|board| format!("{keys}boards: {}{eol}", Value::List(vec![board.to_string()]).to_inline()));
        format!(
            "{indent}- name: {}{eol}{keys}show: {}{eol}{}",
            scalar_text(name, false),
            scalar_text(show, false),
            boards.unwrap_or_default()
        )
    };
    let text = match listed {
        Some(entry) => match &entry.layout {
            Layout::Block { indent } => insert_lines(raw, entry.span.end, &item(indent)),
            Layout::Nested | Layout::Literal => insert_lines(raw, entry.span.end, &item("  ")),
            // `views: []`, or nothing, on its line: that line becomes the list's key.
            Layout::Inline { .. } => {
                let line_end = raw[entry.span.start..].find('\n').map_or(raw.len(), |at| entry.span.start + at + 1);
                let block = format!("views:{eol}{}", item("  "));
                crate::text::splice(raw, entry.span.start..line_end, &block)
            }
        },
        None => format!("{}views:{eol}{}", ended(raw), item("  ")),
    };
    verified(text, &expected)
}

/// The keys of the `at`th view read (the items with no name left out, as `from_raw` leaves them).
fn nth_view_keys(entry: &Entry, at: usize) -> Option<&[Entry]> {
    let Node::Items(items) = &entry.value else { return None };
    let named = |keys: &[Entry]| {
        keys.iter().any(|key| key.key == "name" && matches!(&key.value, Node::Text(name) if !name.trim().is_empty()))
    };
    items
        .iter()
        .filter_map(|item| match item {
            Item::Map(keys) if named(keys) => Some(keys.as_slice()),
            _ => None,
        })
        .nth(at)
}

/// `raw` with board `from` named `to` in each `boards:`, as each is written.
pub fn with_board_renamed(raw: &str, from: &str, to: &str) -> Result<String, EditError> {
    let views = read(raw)?;
    let expected: Vec<View> = views
        .views
        .iter()
        .cloned()
        .map(|mut view| {
            for board in view.boards.iter_mut().flatten().filter(|board| *board == from) {
                *board = to.to_string();
            }
            view
        })
        .collect();
    if expected == views.views {
        return Ok(raw.to_string());
    }
    let entries = yaml::parse_config(&numbered(raw)).map_err(|e| invalid(&e))?;
    let Some(Node::Items(items)) = entries.iter().find(|entry| entry.key == "views").map(|entry| &entry.value) else {
        return Err(unread());
    };
    let mut boards: Vec<&Entry> = items
        .iter()
        .filter_map(|item| match item {
            Item::Map(keys) => keys.iter().find(|key| key.key == "boards"),
            Item::Text(_) => None,
        })
        .collect();
    // From the last, so each span still holds.
    boards.sort_by_key(|entry| std::cmp::Reverse(entry.span.start));
    let mut text = raw.to_string();
    for entry in boards {
        let value = match &entry.value {
            Node::List(names) if names.iter().any(|name| name == from) => {
                Value::List(names.iter().map(|name| if name == from { to.to_string() } else { name.clone() }).collect())
            }
            Node::Text(name) if name.trim() == from => Value::Text(to.to_string()),
            _ => continue,
        };
        text = frontmatter::replace(&text, "boards", &entry.span, &entry.layout, &value);
    }
    verified(text, &expected)
}

/// The spaces the line holding `at` starts with.
fn indent_of(raw: &str, at: usize) -> String {
    let start = raw[..at].rfind('\n').map_or(0, |at| at + 1);
    raw[start..].chars().take_while(|c| *c == ' ').collect()
}

fn read(raw: &str) -> Result<Views, EditError> {
    Views::from_raw(raw).map_err(|e| invalid(&e))
}

fn invalid(e: &ParseError) -> EditError {
    EditError::Invalid(say!("{FILE} cannot be read: {e}"))
}

fn unread() -> EditError {
    EditError::Unverified(say!("{FILE} would not read back as the edit says"))
}

/// `text`, once its views read back as `expected`: an edit never changes more than it says.
fn verified(text: String, expected: &[View]) -> Result<String, EditError> {
    match Views::from_raw(&text) {
        Ok(views) if views.views == expected => Ok(text),
        Ok(_) => Err(unread()),
        Err(e) => Err(EditError::Unverified(say!("{FILE} would not read back: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(name: &str, show: &str, boards: Option<&[&str]>) -> View {
        let boards = boards.map(|boards| boards.iter().map(|board| board.to_string()).collect());
        View { name: name.into(), show: show.into(), boards }
    }

    const FILE_RAW: &str = "# the team's views\nviews:\n  - name: mine\n    show: \"@me\"\n  - name: phase 5 # soon\n    show: \"#phase-5\"\n    boards: [oyez]\n";

    #[test]
    fn reads_each_view_in_order_with_its_boards() {
        let views = Views::from_raw(FILE_RAW).unwrap();
        assert_eq!(views.views, [view("mine", "@me", None), view("phase 5", "#phase-5", Some(&["oyez"]))]);
        assert!(views.bad.is_empty(), "{:?}", views.bad);
        let block = Views::from_raw("views:\n  - name: web\n    boards:\n      - oyez\n      - site\n").unwrap();
        assert_eq!(block.views, [view("web", "", Some(&["oyez", "site"]))], "no show: every task");
    }

    #[test]
    fn reads_forgivingly_and_says_what_it_leaves_out() {
        assert_eq!(Views::from_raw("").unwrap(), Views::default(), "no file, no views");
        assert_eq!(Views::from_raw("views:\n").unwrap(), Views::default(), "an empty list");
        let raw =
            "views:\n  - show: \"@me\"\n  - name: ok\n    show: \"#a\"\n    colour: red\n  - just words\nother: 1\n";
        let views = Views::from_raw(raw).unwrap();
        assert_eq!(views.views, [view("ok", "#a", None)]);
        let lines: Vec<usize> = views.bad.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [2, 5, 6, 7], "{:?}", views.bad);
        assert!(views.bad[0].1.contains("no `name`"), "{:?}", views.bad);
        assert!(Views::from_raw("views: mine\n").unwrap().bad[0].1.contains("list"));
        assert!(
            Views::from_raw("views:\n  - name: a\n   show: b\n").is_err(),
            "what cannot be read at all, with its line"
        );
    }

    #[test]
    fn a_view_shows_on_the_boards_it_names_or_on_every_board() {
        let views = Views::from_raw(FILE_RAW).unwrap();
        let on = |board| views.on(board).map(|view| view.name.as_str()).collect::<Vec<_>>();
        assert_eq!(on("oyez"), ["mine", "phase 5"]);
        assert_eq!(on("tomo"), ["mine"]);
        let empty = Views::from_raw("views:\n  - name: nowhere\n    boards: []\n").unwrap();
        assert_eq!(empty.on("oyez").count(), 0, "boards: [] names none");
    }

    #[test]
    fn a_board_a_view_names_that_is_not_there_is_said_with_the_view_s_line() {
        let raw = "views:\n  - name: mine\n    show: \"@me\"\n  - name: old\n    boards: [gone, oyez]\n";
        let views = Views::from_raw(raw).unwrap();
        assert_eq!(views.lines, [2, 4]);
        let unknown = views.unknown_boards(|board| board == "oyez");
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].0, 4);
        assert!(unknown[0].1.contains("`gone`"), "{unknown:?}");
    }

    #[test]
    fn a_view_saved_is_appended_the_rest_of_the_file_as_it_was() {
        let saved = with_view(FILE_RAW, "my web", "#web @me", Some("oyez")).unwrap();
        assert_eq!(saved, format!("{FILE_RAW}  - name: my web\n    show: \"#web @me\"\n    boards: [oyez]\n"));
        let everywhere = with_view(FILE_RAW, "up for grabs", "@none", None).unwrap();
        assert_eq!(everywhere, format!("{FILE_RAW}  - name: up for grabs\n    show: \"@none\"\n"));
        let first = with_view("", "mine", "@me", None).unwrap();
        assert_eq!(first, "views:\n  - name: mine\n    show: \"@me\"\n", "no file: made");
        let other = with_view("# mine\nfoo: 1", "mine", "@me", None).unwrap();
        assert_eq!(other, "# mine\nfoo: 1\nviews:\n  - name: mine\n    show: \"@me\"\n", "no views: key yet");
        let crlf = with_view("views:\r\n  - name: a\r\n    show: \"#a\"\r\n", "b", "#b", None).unwrap();
        assert_eq!(
            crlf, "views:\r\n  - name: a\r\n    show: \"#a\"\r\n  - name: b\r\n    show: \"#b\"\r\n",
            "its line endings"
        );
        let inline = with_view("views: [] # none yet\nother: 1\n", "b", "#b", None).unwrap();
        assert_eq!(
            inline, "views:\n  - name: b\n    show: \"#b\"\nother: 1\n",
            "an empty list on its line: made a block"
        );
        let bare = with_view("views:\n", "a", "#a", None).unwrap();
        assert_eq!(bare, "views:\n  - name: a\n    show: \"#a\"\n", "a key with nothing under it");
        let indented = with_view("views:\n- name: a\n  show: \"#a\"\n", "b", "#b", None).unwrap();
        assert_eq!(indented, "views:\n- name: a\n  show: \"#a\"\n- name: b\n  show: \"#b\"\n", "its items' indent");
    }

    #[test]
    fn a_view_saved_under_a_name_shown_there_changes_what_it_shows() {
        let saved = with_view(FILE_RAW, "Phase 5", "#phase-5 @me", Some("oyez")).unwrap();
        assert_eq!(saved, FILE_RAW.replace("show: \"#phase-5\"", "show: \"#phase-5 @me\""));
        let elsewhere = with_view(FILE_RAW, "phase 5", "#x", Some("tomo")).unwrap();
        assert!(
            elsewhere.ends_with("  - name: phase 5\n    show: \"#x\"\n    boards: [tomo]\n"),
            "not on tomo: a new one"
        );
        assert_eq!(with_view(FILE_RAW, "mine", "@me", Some("oyez")).unwrap(), FILE_RAW, "unchanged");
        assert!(with_view(FILE_RAW, "  ", "@me", None).is_err(), "a view has a name");
    }

    #[test]
    fn a_board_renamed_is_renamed_in_each_boards_list() {
        let raw = "views:\n  - name: a\n    boards: [oyez, site] # both\n  - name: b\n    boards:\n      - oyez\n  - name: c\n";
        let renamed = with_board_renamed(raw, "oyez", "app").unwrap();
        // Its comment where it was, as every edit of a line keeps it.
        assert_eq!(
            renamed,
            "views:\n  - name: a\n    boards: [app, site]  # both\n  - name: b\n    boards:\n      - app\n  - name: c\n"
        );
        assert_eq!(with_board_renamed(raw, "tomo", "x").unwrap(), raw, "named nowhere: unchanged");
    }
}
