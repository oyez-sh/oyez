//! What's new, after an update (`oyez-whats-new`): the app's side of `core::whats_new`. The first
//! launch of a new version says `new in 0.4 ↗` at the status bar's right; a click opens the newest
//! release's notes, the pointer on it shows every release since the one last launched, and its
//! close lets it go. It lasts the launch it shows in: the version is kept as launched at once.

use gpui::{
    App, Global, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use oyez_core::updates::{Brings, Version};
use oyez_core::whats_new::{self as core, Last, WhatsNew};

use crate::theme::{colour, layout};
use crate::updates::{Over, Pointer};

/// The changelog this build was made with: its own headline, and those of the releases before it.
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// What's new this launch, and where the pointer is on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    new: Option<WhatsNew>,
    pointer: Pointer,
}

impl Global for State {}

/// Starts: reads the version last launched off the UI thread, keeps this one, and says what is new
/// since. A development build run with `OYEZ_SHOW_WHATS_NEW=0.1.0` says it as if that version had
/// been launched last, keeping nothing.
pub fn start(cx: &mut App) {
    cx.set_global(State::default());
    let Some(running) = Version::parse(crate::updates::running()) else { return };
    let shown = std::env::var("OYEZ_SHOW_WHATS_NEW").ok().filter(|_| cfg!(debug_assertions));
    if let Some(last) = shown.as_deref().and_then(Version::parse) {
        show(core::whats_new(running, Last::Launched(last), &core::releases(CHANGELOG)), cx);
        return;
    }
    let Some(home) = std::env::home_dir() else { return };
    let reading = cx.background_executor().spawn(async move {
        let file = core::file(&home);
        let kept = std::fs::read_to_string(&file).ok();
        let last = core::last(kept.as_deref(), oyez_core::settings::file(&home).exists());
        if let Some(keep) = core::to_keep(running, last) {
            // A file not written is nothing yours to do: the next launch says it again.
            let _ = core::keep(&file, keep);
        }
        core::whats_new(running, last, &core::releases(CHANGELOG))
    });
    cx.spawn(async move |cx| {
        let new = reading.await;
        cx.update(|cx| show(new, cx));
    })
    .detach();
}

/// Says `new` in the status bar, or nothing.
pub fn show(new: Option<WhatsNew>, cx: &mut App) {
    cx.set_global(State { new, pointer: Pointer::default() });
    cx.refresh_windows();
}

/// The pointer on it in `window`, its card shown: for the offscreen shot, which has no pointer.
#[cfg(test)]
pub fn point_at(window: gpui::WindowId, cx: &mut App) {
    cx.global_mut::<State>().pointer.point(window, Over::Line, true);
    cx.refresh_windows();
}

/// Gone for this launch: clicked, or closed.
fn dismiss(cx: &mut App) {
    show(None, cx);
}

/// The pointer came onto `over` or left it, in `window`: redrawn when what shows changed.
fn point(window: &Window, over: Over, on: bool, cx: &mut App) {
    if cx.global_mut::<State>().pointer.point(window.window_handle().window_id(), over, on) {
        cx.refresh_windows();
    }
}

/// The status bar's `new in 0.4 ↗` and its close, at its right, while there is something new;
/// under the pointer, the releases since the one last launched above it.
pub fn element(window: &Window, cx: &App) -> Option<gpui::AnyElement> {
    let state = cx.try_global::<State>()?;
    let new = state.new.clone()?;
    let lit = state.pointer.shows(window.window_handle().window_id());
    let card = lit.then(|| {
        let brings = Brings { rows: new.rows.clone(), more: false };
        let over = |window: &mut Window, on: bool, cx: &mut App| point(window, Over::Card, on, cx);
        crate::updates::releases_card("whats-new", new.since_said(), brings, over, dismiss, window)
    });
    let notes = new.notes().to_string();
    let open = div()
        .id("whats-new-open")
        .debug_selector(|| "whats-new-open".into())
        .flex()
        .items_center()
        .gap(px(layout::WHATS_NEW_ARROW_GAP))
        .px(px(layout::UPDATE_LINE_PAD))
        .rounded(px(layout::RADIUS))
        .cursor_pointer()
        .text_color(colour::TEXT_SECONDARY)
        .when(lit, |open| open.bg(colour::HOVER).text_color(colour::TEXT))
        .on_hover(|on: &bool, window, cx| point(window, Over::Line, *on, cx))
        .on_click(move |_, _, cx| {
            dismiss(cx);
            cx.open_url(&notes);
        })
        .child(new.said())
        .child(div().text_color(colour::YOU).child("\u{2197}"));
    let close = div()
        .id("whats-new-close")
        .debug_selector(|| "whats-new-close".into())
        .size(px(layout::WHATS_NEW_CLOSE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(layout::RADIUS))
        .cursor_pointer()
        .text_color(colour::TEXT_SECONDARY)
        .hover(|close| close.bg(colour::HOVER).text_color(colour::TEXT))
        .on_click(|_, _, cx| dismiss(cx))
        .child("\u{d7}");
    let element = div()
        .id("whats-new")
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(layout::WHATS_NEW_CLOSE_GAP))
        .child(open)
        .child(close)
        .children(card.map(crate::updates::above));
    Some(element.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_build_knows_its_own_headline() {
        // `xtask release` refuses a version without one, so every release says what is new in it.
        let running = Version::parse(crate::updates::running()).unwrap();
        let releases = core::releases(CHANGELOG);
        assert!(releases.iter().any(|release| release.version == running), "CHANGELOG.md has {running}'s headline");
    }
}
