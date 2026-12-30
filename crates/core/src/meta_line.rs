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

    #[test]
    fn a_last_part_wider_than_the_line_leaves_nothing_before_it() {
        assert_eq!(fit(&["app-follows-repo"], 30, 28), "");
        assert_eq!(fit(&[] as &[&str], 6, 28), "");
    }
}
