//! Feedback as a GitHub issue opened in the browser, its title and body written by oyez: what
//! you saw, what you expected, then this Mac's facts; after a panic, its report. Nothing is sent:
//! you read it on GitHub and submit it yourself. It is built from those facts alone, never a vault.

use std::path::Path;

/// Where a new issue is opened.
pub const ISSUES: &str = "https://github.com/oyez-sh/oyez/issues/new";

/// The longest address opened: GitHub's prefilled issues break past about 8 KB.
pub const URL_MOST: usize = 8000;

/// What an issue says of this Mac, and nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub version: String,
    /// `15.2`; `None` when the system did not say.
    pub macos: Option<String>,
    /// `Mac14,2`; `None` when the system did not say.
    pub model: Option<String>,
    /// `aarch64`.
    pub arch: String,
}

/// A panic's report, as kept in `crashes/`, and where it is.
#[derive(Clone, Copy, Debug)]
pub struct Crash<'a> {
    pub report: &'a str,
    pub file: &'a Path,
}

/// The address of a new issue: feedback, or the panic `crash` reported, its paths under `home`
/// written from `~`, at most `URL_MOST` long.
pub fn issue(facts: &Facts, crash: Option<Crash>, home: Option<&Path>) -> String {
    let facts = said(facts);
    let Some(crash) = crash else {
        let body = format!("### What happened\n\n\n\n### What you expected\n\n\n\n{facts}\n");
        return address("", &body);
    };
    let report = folded(crash.report, home);
    let message = crate::crashes::message(&report).unwrap_or("a panic");
    let title = cut(&format!("panic: {message}"), TITLE_MOST);
    let fence = fence(&report);
    let head = format!("### What you were doing\n\n\n\n<details><summary>crash report</summary>\n\n{fence}text\n");
    let tail = |note: &str| format!("{fence}\n\n</details>\n\n{note}{facts}\n");
    let whole = match report.ends_with('\n') {
        true => report.clone(),
        false => format!("{report}\n"),
    };
    let fixed = ISSUES.len() + "?title=&body=".len() + encoded_len(&title) + encoded_len(&head);
    if fixed + encoded_len(&whole) + encoded_len(&tail("")) <= URL_MOST {
        return address(&title, &format!("{head}{whole}{}", tail("")));
    }
    let file = folded(&crash.file.to_string_lossy(), home);
    let tail = tail(&format!("Cut to fit here: the whole report is `{file}`, to drag into this issue.\n\n"));
    // A line break more, when the cut falls inside a line.
    let room = URL_MOST.saturating_sub(fixed + encoded_len(&tail) + encoded_len("\n"));
    let mut taken = 0;
    let mut end = 0;
    for (at, char) in report.char_indices() {
        taken += encoded_char_len(char);
        if taken > room {
            break;
        }
        end = at + char.len_utf8();
    }
    let kept = &report[..end];
    // Cut after its last whole line, unless that loses most of what fits (one long line).
    let kept = match kept.rfind('\n') {
        Some(at) if at >= kept.len() / 2 => kept[..=at].to_string(),
        _ => format!("{kept}\n"),
    };
    address(&title, &format!("{head}{kept}{tail}"))
}

/// The code fence that holds `text` whole: a backtick longer than its longest run, three at least.
fn fence(text: &str) -> String {
    let longest = text.split(|char| char != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

/// A panic's title is at most this many characters, cut with `…`.
const TITLE_MOST: usize = 100;

/// This Mac's facts on one line: what the system did not say left out.
fn said(facts: &Facts) -> String {
    let version = format!("oyez {}", facts.version);
    let macos = facts.macos.as_ref().map(|macos| format!("macOS {macos}"));
    let parts: Vec<String> =
        [Some(version), macos, facts.model.clone(), Some(facts.arch.clone())].into_iter().flatten().collect();
    parts.join(" \u{b7} ")
}

/// `text` with the paths under `home` written from `~`.
fn folded(text: &str, home: Option<&Path>) -> String {
    match home.map(|home| home.to_string_lossy()) {
        Some(home) if !home.is_empty() && home != "/" => {
            text.replace(&format!("{}/", home.trim_end_matches('/')), "~/")
        }
        _ => text.to_string(),
    }
}

/// `text`, at most `most` characters, cut with `…`.
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most - 1) {
        Some((at, _)) if text.chars().count() > most => format!("{}\u{2026}", &text[..at]),
        _ => text.to_string(),
    }
}

fn address(title: &str, body: &str) -> String {
    format!("{ISSUES}?title={}&body={}", encoded(title), encoded(body))
}

/// What an address carries as it is: letters, digits and `-._~`.
fn bare(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

/// `text` percent-encoded, all but what an address carries as it is.
fn encoded(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(encoded_len(text));
    for byte in text.bytes() {
        if bare(byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    out
}

fn encoded_len(text: &str) -> usize {
    text.chars().map(encoded_char_len).sum()
}

fn encoded_char_len(char: char) -> usize {
    match char.is_ascii() && bare(char as u8) {
        true => 1,
        false => 3 * char.len_utf8(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            version: "0.4.0".into(),
            macos: Some("15.2".into()),
            model: Some("Mac14,2".into()),
            arch: "aarch64".into(),
        }
    }

    /// The value of `key` in `url`'s query, decoded.
    fn query(url: &str, key: &str) -> Option<String> {
        let (_, query) = url.split_once('?')?;
        let value = query.split('&').find_map(|pair| pair.strip_prefix(&format!("{key}=")))?;
        let bytes = value.as_bytes();
        let mut out = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'%' {
                out.push(u8::from_str_radix(&value[at + 1..at + 3], 16).ok()?);
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        String::from_utf8(out).ok()
    }

    const HOME: &str = "/Users/ada";

    fn crash(report: &str) -> String {
        let file = Path::new("/Users/ada/Library/Application Support/oyez/crashes/crash-000001765000001-000000000.txt");
        issue(&facts(), Some(Crash { report, file }), Some(Path::new(HOME)))
    }

    #[test]
    fn feedback_opens_a_new_issue_asking_what_happened_above_this_mac_s_facts() {
        let url = issue(&facts(), None, Some(Path::new(HOME)));
        assert!(url.starts_with("https://github.com/oyez-sh/oyez/issues/new?"), "{url}");
        assert_eq!(query(&url, "title").as_deref(), Some(""), "the title is yours to write");
        let body = query(&url, "body").unwrap();
        let asked = body.find("What happened").unwrap();
        assert!(body.find("What you expected").unwrap() > asked, "{body}");
        assert!(body.trim_end().ends_with("oyez 0.4.0 \u{b7} macOS 15.2 \u{b7} Mac14,2 \u{b7} aarch64"), "{body}");
    }

    #[test]
    fn what_the_system_did_not_say_is_left_out() {
        let facts = Facts { macos: None, model: None, ..facts() };
        let body = query(&issue(&facts, None, None), "body").unwrap();
        assert!(body.trim_end().ends_with("oyez 0.4.0 \u{b7} aarch64"), "{body}");
    }

    #[test]
    fn the_address_is_percent_encoded_all_but_what_never_needs_it() {
        let url = issue(&facts(), None, None);
        let (_, query) = url.split_once('?').unwrap();
        let bare = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~%=&".contains(&byte);
        assert!(query.bytes().all(bare), "{query}");
        assert!(query.contains("%20") && query.contains("%0A") && query.contains("%C2%B7"), "{query}");
    }

    #[test]
    fn a_panic_is_reported_with_its_message_as_title_and_its_report_folded_away() {
        let report = crate::crashes::report(
            "index out of bounds",
            Some("crates/app/src/board.rs:120:9"),
            "0.4.0",
            "   0: oyez_app::board::draw\n             at /Users/ada/oyez/crates/app/src/board.rs:120:9\n",
        );
        let url = crash(&report);
        assert_eq!(query(&url, "title").as_deref(), Some("panic: index out of bounds"));
        let body = query(&url, "body").unwrap();
        assert!(body.contains("What you were doing"), "{body}");
        let details = body.find("<details>").expect("folded away");
        let shown = &body[details..];
        assert!(shown.contains("oyez 0.4.0 panicked at crates/app/src/board.rs:120:9:\nindex out of bounds"), "{body}");
        assert!(shown.contains("at ~/oyez/crates/app/src/board.rs:120:9"), "home is ~: {body}");
        assert!(!body.contains(HOME), "{body}");
        assert!(shown.contains("</details>"));
        assert!(body.trim_end().ends_with("oyez 0.4.0 \u{b7} macOS 15.2 \u{b7} Mac14,2 \u{b7} aarch64"), "{body}");
        assert!(!body.contains("Cut to fit"), "it fits whole");
    }

    #[test]
    fn a_report_holding_backticks_stays_in_its_one_block() {
        let report = crate::crashes::report("could not read ```yaml", None, "0.4.0", "  0: main\n");
        let body = query(&crash(&report), "body").unwrap();
        assert!(body.contains("\n````text\noyez 0.4.0 panicked"), "a fence longer than its backticks: {body}");
        assert!(body.contains("  0: main\n````\n"), "{body}");
    }

    #[test]
    fn a_long_panic_title_is_cut() {
        let report = crate::crashes::report(&"a".repeat(300), None, "0.4.0", "");
        let title = query(&crash(&report), "title").unwrap();
        assert!(title.chars().count() <= 100 && title.ends_with('\u{2026}'), "{title}");
    }

    #[test]
    fn a_backtrace_too_long_for_the_address_is_cut_on_a_line_and_says_where_the_rest_is() {
        let backtrace: String = (0..2000).map(|n| format!("  {n}: oyez_app::frame_{n}\n")).collect();
        let report = crate::crashes::report("boom", None, "0.4.0", &backtrace);
        let url = crash(&report);
        assert!(url.len() <= URL_MOST, "{}", url.len());
        let body = query(&url, "body").unwrap();
        assert!(body.contains("  0: oyez_app::frame_0\n"), "the top of it kept");
        assert!(!body.contains("frame_1999"), "the end cut");
        let fence = body.rfind("```").unwrap();
        let last = body[..fence].strip_suffix('\n').and_then(|kept| kept.lines().last()).unwrap();
        let n = last.trim_start().split(':').next().unwrap();
        assert_eq!(last, format!("  {n}: oyez_app::frame_{n}"), "cut on a line");
        assert!(
            body.contains(
                "Cut to fit here: the whole report is \
                 `~/Library/Application Support/oyez/crashes/crash-000001765000001-000000000.txt`, \
                 to drag into this issue."
            ),
            "{body}"
        );
        assert!(body.trim_end().ends_with("aarch64"), "the facts kept");
    }

    #[test]
    fn a_report_of_one_long_line_is_cut_inside_it() {
        let report = crate::crashes::report(&"\u{e9}".repeat(5000), None, "0.4.0", "");
        let url = crash(&report);
        assert!(url.len() <= URL_MOST, "{}", url.len());
        assert!(query(&url, "body").unwrap().contains("\u{e9}\u{e9}\u{e9}"), "what fits is kept");
    }
}
