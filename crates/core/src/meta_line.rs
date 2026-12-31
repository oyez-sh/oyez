//! What of a card's meta line fits its column (decisions.md §6 "Calm", `oyez-task-states`):
//! its quiet parts (its id, what its code changed, its checks, `bell`), then the one thing at its
//! end, kept whole (its age, what is doing in it, a hook that failed). Counted in characters:
//! the face is monospaced, so a column's width is a number of them.

/// Between two parts.
pub const SEPARATOR: &str = " \u{b7} ";

/// The fewest of an id's letters a cut leaves, before its `…`; fewer, it goes.
const ID_LEAST: usize = 3;

/// Its quiet parts as they fit in `chars` before a last part `last` characters wide (0: none),
/// with the separator before it: the id cut with `…` first, then the parts after it gone from
/// the left, then the id. A part gone takes its separator with it.
pub fn fit(parts: &[impl AsRef<str>], last: usize, chars: usize) -> String {
    let mut parts: Vec<String> = parts.iter().map(|part| part.as_ref().to_string()).collect();
    let mut id = !parts.is_empty();
    let before_last = |parts: &[String]| match (parts.is_empty(), last) {
        (true, _) => String::new(),
        (false, 0) => parts.join(SEPARATOR),
        (false, _) => format!("{}{SEPARATOR}", parts.join(SEPARATOR)),
    };
    loop {
        let said = before_last(&parts);
        let width = said.chars().count() + last;
        if width <= chars {
            return said;
        }
        // Its id cut to what is left over, if that leaves enough of it.
        if id {
            let letters = parts[0].chars().count();
            if let Some(kept) = letters.checked_sub(width - chars + 1).filter(|kept| *kept >= ID_LEAST) {
                parts[0] = format!("{}\u{2026}", parts[0].chars().take(kept).collect::<String>());
                return before_last(&parts);
            }
        }
        // Else a part goes: the first after the id, or the id once it is alone.
        if parts.is_empty() {
            return String::new();
        }
        let gone = if id && parts.len() > 1 { 1 } else { 0 };
        parts.remove(gone);
        id = id && gone == 1;
    }
}

/// A meta line with its tags, fitted: its quiet parts (`fit`), and the tags it shows at its end,
/// each with its `#`, then how many more it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fitted {
    pub parts: String,
    pub tags: Vec<String>,
    pub more: usize,
}

/// The least room between the line and its tags, in characters.
pub const TAGS_GAP: usize = 2;

/// Its meta line with `tags` at its end (David, 31 December 2026, `oyez-task-states` "A card
/// with tags", B): the first tag kept whole, then `+n`, more of them only while the line fits
/// uncut; the parts before them fitted to what is left (`fit`). A first tag too long beside its
/// last part is cut with `…`, to no fewer than 3 letters; fewer, the tags go.
pub fn with_tags(parts: &[impl AsRef<str>], last: usize, tags: &[impl AsRef<str>], chars: usize) -> Fitted {
    let none = || Fitted { parts: fit(parts, last, chars), tags: Vec::new(), more: 0 };
    if tags.is_empty() {
        return none();
    }
    let hashed: Vec<String> = tags.iter().map(|tag| format!("#{}", tag.as_ref())).collect();
    let more = |shown: usize| tags.len() - shown;
    let width = |shown: &[String], more: usize| {
        let words: usize = shown.iter().map(|tag| tag.chars().count() + 1).sum::<usize>() - 1;
        words + if more > 0 { format!(" +{more}").len() } else { 0 }
    };
    let uncut = fit(parts, last, usize::MAX).chars().count() + last;
    let count = (1..=tags.len())
        .rev()
        .find(|count| uncut + TAGS_GAP + width(&hashed[..*count], more(*count)) <= chars)
        .unwrap_or(1);
    let mut shown = hashed[..count].to_vec();
    let room = chars.saturating_sub(last + TAGS_GAP);
    if width(&shown, more(count)) > room {
        // `#`, its letters and `…`.
        let letters = room.saturating_sub(width(&[String::new()], more(count)) + 2);
        if letters < ID_LEAST {
            return none();
        }
        shown[0] = format!("{}\u{2026}", shown[0].chars().take(letters + 1).collect::<String>());
    }
    let parts = fit(parts, last, chars - TAGS_GAP - width(&shown, more(count)));
    Fitted { parts, tags: shown, more: more(count) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the line reads, `last` after the fitted parts.
    fn line(parts: &[&str], last: &str, chars: usize) -> String {
        format!("{}{last}", fit(parts, last.chars().count(), chars))
    }

    #[test]
    fn what_fits_is_said_whole() {
        assert_eq!(line(&["app-follows-repo"], "2h ago", 28), "app-follows-repo \u{b7} 2h ago");
        assert_eq!(line(&["m4-6", "+46 \u{2212}9"], "", 28), "m4-6 \u{b7} +46 \u{2212}9", "no last: no separator");
    }

    #[test]
    fn the_id_is_cut_first_what_is_newest_kept_whole() {
        // The drawing's 220 px card holds 28 characters, its 300 px one 39.
        let long = ["card-fits-hook-failures", "+184 \u{2212}22"];
        assert_eq!(line(&long, "13m ago", 28), "card-f\u{2026} \u{b7} +184 \u{2212}22 \u{b7} 13m ago");
        assert_eq!(line(&long, "13m ago", 39), "card-fits-hook-fa\u{2026} \u{b7} +184 \u{2212}22 \u{b7} 13m ago");
        assert_eq!(line(&["app-follows-repo"], "hook failed", 28), "app-follows-r\u{2026} \u{b7} hook failed");
        assert_eq!(
            line(&["small-task", "\u{2713} 2 checks"], "13m ago", 28),
            "smal\u{2026} \u{b7} \u{2713} 2 checks \u{b7} 13m ago"
        );
    }

    #[test]
    fn too_short_to_cut_the_parts_after_the_id_go_then_the_id() {
        // `m4-6` cut to 3 letters and `…` saves nothing: the code goes, the id stays.
        let parts = ["m4-6", "+46 \u{2212}9", "\u{2713} 2 checks"];
        assert_eq!(line(&parts, "2h ago", 28), "m4-6 \u{b7} \u{2713} 2 checks \u{b7} 2h ago");
        assert_eq!(line(&parts, "2h ago", 16), "m4-6 \u{b7} 2h ago");
        assert_eq!(line(&parts, "2h ago", 12), "2h ago", "the id last, and its separator with it");
    }

    #[test]
    fn never_a_stray_separator() {
        // The screenshot (29 December 2026): `· running 42s · × bring mai`.
        for chars in 0..40 {
            let fitted = fit(&["app-follows-repo", "+2 \u{2212}2"], "running 42s".len(), chars);
            assert!(!fitted.starts_with(SEPARATOR.trim_start()) && !fitted.starts_with(' '), "{chars}: {fitted:?}");
            assert!(fitted.is_empty() || fitted.ends_with(SEPARATOR), "{chars}: {fitted:?}");
            assert!(!fitted.contains(&format!("{SEPARATOR}{SEPARATOR}")), "{chars}: {fitted:?}");
        }
        assert_eq!(fit(&["app-follows-repo"], 0, 10), "app-follo\u{2026}", "no last: nothing after it");
    }

    /// The line with its tags, as `oyez-task-states` "A card with tags" draws it: the gap a `|`.
    fn tagged_line(parts: &[&str], last: &str, tags: &[&str], chars: usize) -> String {
        let fitted = with_tags(parts, last.chars().count(), tags, chars);
        let more = (fitted.more > 0).then(|| format!("+{}", fitted.more));
        let tags: Vec<&str> = fitted.tags.iter().map(String::as_str).chain(more.as_deref()).collect();
        format!("{}{last}|{}", fitted.parts, tags.join(" "))
    }

    #[test]
    fn tags_end_the_line_kept_whole_the_id_cut_first() {
        assert_eq!(tagged_line(&["task-tags"], "42s", &["app"], 28), "task-tags \u{b7} 42s|#app");
        assert_eq!(
            tagged_line(&["app-follows-repo"], "2h ago", &["app"], 28),
            "app-follows-\u{2026} \u{b7} 2h ago|#app"
        );
        assert_eq!(tagged_line(&["app-follows-repo"], "2h ago", &["app"], 39), "app-follows-repo \u{b7} 2h ago|#app");
        let pricing = ["pricing-page-voice", "+64 \u{2212}12"];
        assert_eq!(tagged_line(&pricing, "13m ago", &["web"], 28), "pricing-pag\u{2026} \u{b7} 13m ago|#web");
        assert_eq!(
            tagged_line(&pricing, "13m ago", &["web"], 39),
            "pricing-page\u{2026} \u{b7} +64 \u{2212}12 \u{b7} 13m ago|#web"
        );
        assert_eq!(
            tagged_line(&["notarize-build"], "hook failed", &["app"], 28),
            "notariz\u{2026} \u{b7} hook failed|#app"
        );
        assert_eq!(tagged_line(&["release-notes"], "3m", &[], 28), "release-notes \u{b7} 3m|", "none: as before");
    }

    #[test]
    fn the_first_tag_then_how_many_more_the_rest_only_when_the_line_fits_uncut() {
        let three = ["app", "phase-5", "auth"];
        assert_eq!(tagged_line(&["github-sign-in"], "3d ago", &three, 28), "github-si\u{2026} \u{b7} 3d ago|#app +2");
        assert_eq!(tagged_line(&["github-sign-in"], "3d ago", &three, 39), "github-sign-in \u{b7} 3d ago|#app +2");
        assert_eq!(
            tagged_line(&["github-sign-in"], "3d ago", &three, 41),
            "github-sign-in \u{b7} 3d ago|#app #phase-5 +1"
        );
        assert_eq!(tagged_line(&["m4"], "3d ago", &three, 40), "m4 \u{b7} 3d ago|#app #phase-5 #auth");
    }

    #[test]
    fn a_tag_too_long_for_beside_the_last_part_is_cut_then_goes() {
        let long = ["infrastructure-migration"];
        assert_eq!(tagged_line(&["x-id"], "hook failed", &long, 28), "hook failed|#infrastructur\u{2026}");
        assert_eq!(tagged_line(&["x-id"], "hook failed", &long, 18), "hook failed|#inf\u{2026}");
        assert_eq!(tagged_line(&["x-id"], "hook failed", &long, 17), "hook failed|", "no room for 3 of its letters");
    }

    #[test]
    fn a_last_part_wider_than_the_line_leaves_nothing_before_it() {
        assert_eq!(fit(&["app-follows-repo"], 30, 28), "");
        assert_eq!(fit(&[] as &[&str], 6, 28), "");
    }
}
