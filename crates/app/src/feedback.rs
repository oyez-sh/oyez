//! Send feedback (⇧⌘P, the Help menu) and a panic's `report it` (the status bar): a new issue on
//! GitHub, opened in the browser, written by `core::feedback` from this Mac's facts.

use std::path::PathBuf;

use gpui::App;
use oyez_core::feedback::{self, Crash, Facts};

gpui::actions!(feedback, [SendFeedback]);

/// The docs, on the site: the ? menu's Read the docs.
pub const DOCS: &str = "https://oyez.sh/docs";

/// Send feedback opens its issue, wherever it is asked for.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &SendFeedback, cx| open(None, cx));
}

/// Opens a new issue reporting the panic kept in `file`.
pub fn report(file: PathBuf, cx: &mut App) {
    open(Some(file), cx);
}

/// Opens a new issue, the panic kept in `file` with it if any, written off the UI thread. A
/// report that cannot be read opens the issue without it: what you saw is still yours to say.
fn open(file: Option<PathBuf>, cx: &mut App) {
    let writing = cx.background_executor().spawn(async move {
        let home = std::env::home_dir();
        let report = file.as_deref().and_then(|file| Some((std::fs::read_to_string(file).ok()?, file)));
        let crash = report.as_ref().map(|(report, file)| Crash { report, file });
        feedback::issue(&facts(), crash, home.as_deref())
    });
    cx.spawn(async move |cx| {
        let url = writing.await;
        cx.update(|cx| cx.open_url(&url));
    })
    .detach();
}

/// This Mac's facts, as the system says them.
fn facts() -> Facts {
    Facts {
        version: env!("CARGO_PKG_VERSION").into(),
        macos: system("kern.osproductversion"),
        model: system("hw.model"),
        arch: std::env::consts::ARCH.into(),
    }
}

/// What the system says of `name` (`sysctl -n`), a word or two.
#[cfg(target_os = "macos")]
fn system(name: &str) -> Option<String> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut size = 0;
    // SAFETY: asks only how long the answer is, into `size`.
    let asked = unsafe { libc::sysctlbyname(name.as_ptr(), std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) };
    if asked != 0 || size == 0 {
        return None;
    }
    let mut answer = vec![0u8; size];
    // SAFETY: `answer` holds the `size` bytes asked for.
    let asked =
        unsafe { libc::sysctlbyname(name.as_ptr(), answer.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    if asked != 0 {
        return None;
    }
    answer.truncate(size);
    let said = String::from_utf8(answer).ok()?;
    let said = said.trim_end_matches('\0').trim();
    (!said.is_empty()).then(|| said.to_string())
}

#[cfg(not(target_os = "macos"))]
fn system(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn send_feedback_opens_a_new_issue_with_this_mac_s_facts(cx: &mut TestAppContext) {
        cx.update(|cx| {
            init(cx);
            cx.dispatch_action(&SendFeedback);
        });
        cx.run_until_parked();
        let url = cx.opened_url().expect("the browser");
        assert!(url.starts_with(oyez_core::feedback::ISSUES), "{url}");
        let version = format!("oyez%20{}", env!("CARGO_PKG_VERSION"));
        assert!(url.contains(&version), "{url}");
        assert!(url.contains(std::env::consts::ARCH), "{url}");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_system_says_its_version_and_model() {
        let macos = system("kern.osproductversion").expect("macOS says its version");
        assert!(macos.split('.').all(|part| part.parse::<u32>().is_ok()), "{macos}");
        assert!(system("hw.model").is_some_and(|model| model.contains("Mac")), "a Mac's model");
        assert_eq!(system("no.such.name"), None);
    }
}
