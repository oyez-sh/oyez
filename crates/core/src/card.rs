//! What a board's card says, and where (decisions.md §6 "A card", `mockups/oyez-card.html` C + id,
//! David, 1 January 2027): its title whole, its id on a line of its own, then one line for what is
//! happening on it, the most important first, or at rest its code and checks; its tags; and what
//! the card leaves out, in its tip. Nothing is cut with `…`: a part that does not fit goes whole.
//! Counted in characters: the face is monospaced, so a column's width is a number of them.

/// Between two parts of the line.
pub const SEPARATOR: &str = " \u{b7} ";

/// Between the line's words and its tags, and between two tags, in characters.
pub const TAGS_GAP: usize = 2;

/// The most lines a title shows; past them its last line fades (only for a title far past any
/// in a vault: the longest in oyez's own takes 3 at the least width).
pub const TITLE_LINES: usize = 5;

/// One thing a card's line says, whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A hook failed in its column: `hook failed`, in coral.
    Failed,
    /// What its agents need from you (`needs permission`, `needs you`, `finished`), in blue, and
    /// since when.
    Need { words: String, since: String },
    /// A hook or a command running (`check`, `testing`, `running`, `quiet`), its word in the
    /// primary tone, and for how long.
    Doing { word: String, time: String },
    /// One of its panes rang while out of view.
    Bell,
    /// At rest: what its code changed (`+184 −22`), its checks (`✓ 2 checks`).
    Work(String),
}

impl Part {
    /// What a failure says on its card (David, 30 December 2026).
    pub const FAILED: &str = "hook failed";

    pub fn text(&self) -> String {
        match self {
            Part::Failed => Part::FAILED.to_string(),
            Part::Need { words, since } => joined(words, since),
            Part::Doing { word, time } => joined(word, time),
            Part::Bell => "bell".to_string(),
            Part::Work(words) => words.clone(),
        }
    }
}

/// A word and its time, the time only when there is one.
fn joined(word: &str, time: &str) -> String {
    if time.is_empty() { word.to_string() } else { format!("{word} {time}") }
}

/// How many of `parts`, first to last, the line shows in `chars`: as many as fit whole with their
/// separators; the first that does not fit goes, and all after it.
pub fn shown(parts: &[Part], chars: usize) -> usize {
    let mut width = 0;
    for (count, part) in parts.iter().enumerate() {
        width += part.text().chars().count() + if count == 0 { 0 } else { SEPARATOR.chars().count() };
        if width > chars {
            return count;
        }
    }
    parts.len()
}

/// How wide `parts` are on the line, with their separators.
pub fn width(parts: &[Part]) -> usize {
    let words: usize = parts.iter().map(|part| part.text().chars().count()).sum();
    words + SEPARATOR.chars().count() * parts.len().saturating_sub(1)
}

/// `word` on lines of `chars`: whole on one when it fits; longer, broken after a hyphen (an id's
/// words, `flaky-hook-confirm-and-dmg-` `tests`), and only where it has none, at the line's end.
pub fn broken(word: &str, chars: usize) -> Vec<String> {
    if chars == 0 || word.chars().count() <= chars {
        return vec![word.to_string()];
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for piece in word.split_inclusive('-') {
        if line.chars().count() + piece.chars().count() <= chars {
            line.push_str(piece);
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        // A piece longer than a line: at the line's end, what is left starting the next.
        let letters: Vec<char> = piece.chars().collect();
        let mut rest = letters.as_slice();
        while rest.len() > chars {
            lines.push(rest[..chars].iter().collect());
            rest = &rest[chars..];
        }
        line = rest.iter().collect();
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A card's tags (each with its `#`): beside the line's words when all of them fit there, two
/// characters after its `lead` characters; else on lines of their own, each whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub beside: Vec<String>,
    pub lines: Vec<Vec<String>>,
}

pub fn tags(tags: &[String], chars: usize, lead: usize) -> Tags {
    let hashed: Vec<String> = tags.iter().map(|tag| format!("#{tag}")).collect();
    if hashed.is_empty() {
        return Tags::default();
    }
    let all = hashed.iter().map(|tag| tag.chars().count()).sum::<usize>() + TAGS_GAP * (hashed.len() - 1);
    if lead > 0 && lead + TAGS_GAP + all <= chars {
        return Tags { beside: hashed, lines: Vec::new() };
    }
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut width = 0;
    for tag in hashed.iter().flat_map(|tag| broken(tag, chars)) {
        let letters = tag.chars().count();
        match lines.last_mut() {
            Some(line) if width + TAGS_GAP + letters <= chars => {
                line.push(tag);
                width += TAGS_GAP + letters;
            }
            _ => {
                lines.push(vec![tag]);
                width = letters;
            }
        }
    }
    Tags { beside: Vec::new(), lines }
}

/// How many lines `title` takes on lines of `chars`, wrapped at its spaces as the text system
/// wraps it (a word longer than a line, at the line's end).
pub fn title_lines(title: &str, chars: usize) -> usize {
    let chars = chars.max(1);
    let (mut lines, mut width) = (1, 0);
    for word in title.split_whitespace() {
        let mut letters = word.chars().count();
        if width > 0 && width + 1 + letters <= chars {
            width += 1 + letters;
            continue;
        }
        if width > 0 {
            lines += 1;
        }
        // A word past a line goes on at the line's end.
        while letters > chars {
            lines += 1;
            letters -= chars;
        }
        width = letters;
    }
    lines
}

/// What a card's tip says, under the pointer (never for being selected): which hook failed, where
/// and when; its id, when the card does not show it; then what the card leaves out (what its line
/// had no room for, how many agents, how long one has thought, its age).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tip {
    pub failed: Option<(String, String)>,
    pub id: Option<String>,
    pub rest: Vec<String>,
}

impl Tip {
    pub fn is_empty(&self) -> bool {
        self.failed.is_none() && self.id.is_none() && self.rest.is_empty()
    }
}

/// A card laid out for its width: its id's lines (none with ids hidden), the parts its line
/// shows, its tags, and its tip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Laid {
    pub id: Vec<String>,
    pub line: Vec<Part>,
    pub tags: Tags,
    pub tip: Tip,
}

/// `row` as its card says it in `chars`: its id under its title while `ids` (Settings › Boards
/// › Show task ids on cards), else in its tip; then what is happening on it, or at rest its
/// work; its tags. In the last column (`quiet`) only a failure and its id: no line else, no tags.
pub fn lay_out(row: &crate::board_view::RowView, chars: usize, quiet: bool, ids: bool) -> Laid {
    let parts: Vec<Part> = if quiet {
        row.now.iter().filter(|part| **part == Part::Failed).cloned().collect()
    } else if row.now.is_empty() {
        row.work.iter().cloned().map(Part::Work).collect()
    } else {
        row.now.clone()
    };
    let count = shown(&parts, chars);
    let (line, dropped) = parts.split_at(count);
    let tags = if quiet { Tags::default() } else { tags(&row.tags, chars, width(line)) };
    let rest = dropped.iter().map(Part::text).chain(row.aside.iter().cloned()).collect();
    let tip = Tip { failed: row.failed.clone(), id: (!ids).then(|| row.id.to_string()), rest };
    Laid { id: if ids { broken(row.id.as_str(), chars) } else { Vec::new() }, line: line.to_vec(), tags, tip }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board_view::{RowState, RowView};
    use crate::task::TaskId;

    fn row(id: &str) -> RowView {
        RowView {
            id: TaskId::parse(id).unwrap(),
            title: id.to_string(),
            state: RowState::Idle,
            pie: crate::board::Pie::Empty,
            agents: Vec::new(),
            assignee: None,
            tags: Vec::new(),
            now: Vec::new(),
            work: Vec::new(),
            aside: Vec::new(),
            failed: None,
        }
    }

    #[test]
    fn a_card_says_its_id_then_what_is_happening_then_its_tags() {
        let mut wikilinks = row("wikilinks");
        wikilinks.now = vec![need("needs permission", "3m")];
        wikilinks.tags = strings(&["memory"]);
        wikilinks.aside = strings(&["13m ago"]);
        let laid = lay_out(&wikilinks, 28, false, true);
        assert_eq!(laid.id, ["wikilinks"]);
        assert_eq!(laid.line, [need("needs permission", "3m")]);
        assert_eq!(laid.tags.beside, ["#memory"]);
        assert_eq!(laid.tip, Tip { failed: None, id: None, rest: strings(&["13m ago"]) }, "its id is on the card");
        let hidden = lay_out(&wikilinks, 28, false, false);
        assert!(hidden.id.is_empty(), "ids off: none under its title");
        assert_eq!(hidden.tip.id.as_deref(), Some("wikilinks"), "in its tip instead");
    }

    #[test]
    fn at_rest_its_work_what_the_line_cannot_hold_goes_to_its_tip() {
        let mut review = row("card-fits-hook-failures");
        review.work = strings(&["+184 \u{2212}22", "\u{2713} 2 checks"]);
        review.aside = strings(&["13m ago"]);
        let work = |words: &str| Part::Work(words.into());
        assert_eq!(lay_out(&review, 28, false, true).line, [work("+184 \u{2212}22"), work("\u{2713} 2 checks")]);
        let narrow = lay_out(&review, 12, false, true);
        assert_eq!(narrow.line, [work("+184 \u{2212}22")]);
        assert_eq!(narrow.tip.rest, strings(&["\u{2713} 2 checks", "13m ago"]), "what had no room first");
        let mut fixing = row("hook-secret-not-inherited");
        fixing.now = vec![Part::Failed, doing("running", "42s")];
        fixing.work = strings(&["+2 \u{2212}2"]);
        fixing.failed = Some(("check failed".into(), "in oyez \u{b7} 9m ago".into()));
        let laid = lay_out(&fixing, 28, false, true);
        assert_eq!(laid.line, fixing.now, "what is happening, not its work");
        assert_eq!(laid.tip.failed, fixing.failed, "which hook, where and when");
        assert_eq!(laid.id, ["hook-secret-not-inherited"]);
        assert_eq!(
            lay_out(&fixing, 24, false, true).id,
            ["hook-secret-not-", "inherited"],
            "whole, broken after a hyphen"
        );
    }

    #[test]
    fn the_last_column_says_its_title_its_id_and_only_a_failure() {
        let mut done = row("task-tags");
        done.tags = strings(&["app"]);
        done.aside = strings(&["done 1d ago"]);
        let laid = lay_out(&done, 28, true, true);
        assert_eq!((laid.id.as_slice(), laid.line.as_slice()), (["task-tags".to_string()].as_slice(), [].as_slice()));
        assert_eq!(laid.tags, Tags::default(), "quiet: no tags");
        assert_eq!(laid.tip.rest, ["done 1d ago"]);
        let mut coral = row("yaml-markdown-colours");
        coral.now = vec![Part::Failed, Part::Bell];
        assert_eq!(lay_out(&coral, 28, true, true).line, [Part::Failed], "a coral card says why (coral-dots-settle)");
        assert!(lay_out(&row("quiet"), 28, true, true).tip.rest.is_empty());
        assert!(!lay_out(&row("quiet"), 28, true, false).tip.is_empty(), "ids off: its tip says it");
    }

    fn need(words: &str, since: &str) -> Part {
        Part::Need { words: words.into(), since: since.into() }
    }

    fn doing(word: &str, time: &str) -> Part {
        Part::Doing { word: word.into(), time: time.into() }
    }

    #[test]
    fn the_line_shows_its_parts_while_they_fit_whole_never_one_cut() {
        // The drawing's 220 px card holds 28 characters, its 300 px one 39.
        let fixing = [Part::Failed, doing("running", "42s")];
        assert_eq!(shown(&fixing, 28), 2, "hook failed · running 42s: 25");
        assert_eq!(shown(&fixing, 24), 1, "the second goes whole, its separator with it");
        assert_eq!(shown(&fixing, 10), 0, "not even the first: nothing, never `hook fa…`");
        let both = [Part::Failed, need("needs permission", "3m")];
        assert_eq!(shown(&both, 28), 1, "33 characters: the failure keeps the line");
        assert_eq!(shown(&both, 39), 2);
        let work = [Part::Work("+184 \u{2212}22".into()), Part::Work("\u{2713} 2 checks".into())];
        assert_eq!(shown(&work, 28), 2);
        assert_eq!(shown(&[], 28), 0);
    }

    #[test]
    fn a_part_says_its_word_then_its_time() {
        assert_eq!(need("needs permission", "3m").text(), "needs permission 3m");
        assert_eq!(doing("check", "").text(), "check", "no time: no space");
        assert_eq!(Part::Failed.text(), "hook failed");
        assert_eq!(Part::Bell.text(), "bell");
    }

    #[test]
    fn a_word_past_its_line_breaks_after_a_hyphen_else_at_the_line_s_end() {
        assert_eq!(broken("card-redesign", 28), ["card-redesign"], "it fits: whole");
        assert_eq!(broken("flaky-hook-confirm-and-dmg-tests", 28), ["flaky-hook-confirm-and-dmg-", "tests"]);
        assert_eq!(broken("flaky-hook-confirm-and-dmg-tests", 39), ["flaky-hook-confirm-and-dmg-tests"]);
        assert_eq!(broken("a-b-c-d", 4), ["a-b-", "c-d"]);
        assert_eq!(broken("abcdefghij", 4), ["abcd", "efgh", "ij"], "no hyphen: at the line's end");
        assert_eq!(broken("ab-cdefghij", 4), ["ab-", "cdef", "ghij"]);
        assert_eq!(broken("x", 0), ["x"], "no room at all: whole, never lost");
    }

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn tags_go_beside_the_line_when_all_fit_else_on_lines_of_their_own_every_one_whole() {
        let memory = strings(&["memory"]);
        // `needs permission 3m` is 19 characters.
        assert_eq!(tags(&memory, 28, 19), Tags { beside: strings(&["#memory"]), lines: vec![] });
        assert_eq!(tags(&memory, 26, 19), Tags { beside: vec![], lines: vec![strings(&["#memory"])] });
        let two = strings(&["across-all", "commitments"]);
        assert_eq!(
            tags(&two, 28, 20),
            Tags { beside: vec![], lines: vec![strings(&["#across-all", "#commitments"])] },
            "25 with their gap: one line"
        );
        let three = strings(&["across-all", "watches", "reviews"]);
        assert_eq!(
            tags(&three, 28, 0),
            Tags { beside: vec![], lines: vec![strings(&["#across-all", "#watches"]), strings(&["#reviews"])] },
            "no line: from the start, wrapped whole"
        );
        assert_eq!(tags(&three, 53, 0).lines, vec![strings(&["#across-all", "#watches", "#reviews"])]);
        assert_eq!(tags(&[], 28, 19), Tags::default());
        let long = strings(&["infrastructure-migration-2027"]);
        assert_eq!(
            tags(&long, 20, 0).lines,
            vec![strings(&["#infrastructure-"]), strings(&["migration-2027"])],
            "a tag past a line breaks as an id does"
        );
    }

    #[test]
    fn a_title_takes_the_lines_its_words_wrap_to() {
        let long = "Clicking task name in title bar should allow renaming";
        // 220 px with an avatar holds 24 characters of title, 300 px 35.
        assert_eq!(title_lines(long, 24), 3);
        assert_eq!(title_lines(long, 35), 2);
        assert_eq!(title_lines("Images in task files", 24), 1);
        assert_eq!(title_lines("", 24), 1);
        assert_eq!(title_lines("abcdefghijklmnopqrstuvwxyz", 10), 3, "a word past a line, at its end");
        let past = "Crash on launch after the update when a vault's board.yml has a hook with a multi-line \
                    command and a tab before its first line, seen twice";
        assert!(title_lines(past, 24) > TITLE_LINES);
    }
}
