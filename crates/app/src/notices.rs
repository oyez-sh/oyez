//! What needs you, as a notice at the window's bottom right (decisions.md §16 "Messages",
//! `mockups/oyez-trouble-notice.html`): its words in the text's tone after a coral mark, what you
//! can do in blue under them, × to close it. The status bar keeps the agents, what runs and what
//! was just done.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, EntityId, Global, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowId, div, prelude::FluentBuilder, px, relative, svg,
};
use oyez_core::words::Trouble;

use crate::theme::{colour, layout, text};
use crate::trouble::{Act, Action};

/// The most notices shown at once; older ones fold into `N more`.
pub const MOST: usize = 3;

/// A window's notices as you left them: those closed (by what they say), and whether `N more` was
/// opened.
#[derive(Default, Debug)]
pub struct Kept {
    closed: HashSet<String>,
    all: bool,
}

/// Which of `keys` (each notice's identity, oldest first) show: those not closed, the newest
/// `MOST` unless `N more` was opened; and how many older ones fold into it. A notice closed and no
/// longer there is forgotten, so it shows again if it happens again; with `MOST` or fewer left,
/// `N more` is closed again.
pub fn shown(keys: &[String], hidden: &[bool], kept: &mut Kept) -> (Vec<usize>, usize) {
    kept.closed.retain(|key| keys.contains(key));
    let drawn = |at: &usize| !kept.closed.contains(&keys[*at]) && !hidden.get(*at).copied().unwrap_or(false);
    let open: Vec<usize> = (0..keys.len()).filter(drawn).collect();
    if open.len() <= MOST {
        kept.all = false;
    }
    if kept.all || open.len() <= MOST {
        return (open, 0);
    }
    let more = open.len() - MOST;
    (open[more..].to_vec(), more)
}

/// The task a notice is about, for where a click on it lands (`lands`); `here` is whether its
/// space is the one shown. A notice about no task (an update, a crash report, the vault's sync,
/// `settings.json`) has none, and a click on it does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// A task: a delete that failed. One about the space shown (what it could not do, its folder,
    /// a repo not on this Mac) shows only there, so opens nothing, and is not asked.
    Task { here: bool },
    /// A task's move a hook stopped, `run` whether its run's pane is kept (Show output).
    Failure { here: bool, run: bool },
}

/// Whether a notice about `about` is not drawn, `on_screen` whether its failure's pane is: a notice
/// shows wherever you are, except where what it is about is already on screen (a failed hook's
/// run's pane says it whole, with its own links, and the notice would only cover them).
pub fn hidden(about: Option<About>, on_screen: bool) -> bool {
    matches!(about, Some(About::Failure { .. })) && on_screen
}

/// Where a click on a notice lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lands {
    /// Its task's space, as opening the task does.
    Task,
    /// Its task's space, on its failure's pane, as Show output does (`Workspace::show_failure`).
    Failure,
}

/// Where a click on a notice about `about` lands: its task, opened as its Open does, from the
/// board, another space or another vault; nowhere when its space is already shown and there is no
/// failure's pane to bring in front.
pub fn lands(about: About) -> Option<Lands> {
    match about {
        About::Task { here: true } | About::Failure { here: true, run: false } => None,
        About::Task { here: false } => Some(Lands::Task),
        About::Failure { .. } => Some(Lands::Failure),
    }
}

/// Something that needs you, for a notice: its words (the folder they name a link under ⌘, what
/// a tool printed behind Copy output), what is only so under them in grey, what you can do.
pub struct Notice {
    /// Found in tests by it; its actions' selectors start with it.
    pub selector: String,
    pub trouble: Trouble,
    pub sub: Option<String>,
    pub actions: Vec<Action>,
    /// What × does as well as close it: a crash report marked as said.
    pub closing: Option<Act>,
    /// What a click on it elsewhere than its links and × does: opens the task it is about.
    pub opens: Option<Act>,
    /// Not drawn, what it is about being on screen (`hidden`); still kept closed if it was.
    pub hidden: bool,
    /// What it is, for closing it, when not what it says: a failure followed to its end stays
    /// closed through all it says after (`fix-auth-1`), until it fails again.
    pub kept_as: Option<String>,
    pub mark: Mark,
    /// Its words in grey: nothing in it needs you any more (a failure fixed, landed).
    pub quiet: bool,
    /// Which state it shows: a new one fades its words in (`motion::NOTICE_TURN`).
    pub turn: Option<String>,
}

/// A notice's mark, at its top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// What needs you, in coral.
    NeedsYou,
    /// Who has it now: an agent (lime), its hooks (violet).
    Dot(crate::dot::DotState),
    /// Landed, in grey.
    Landed,
}

impl Notice {
    pub fn new(selector: impl Into<String>, trouble: Trouble) -> Notice {
        Notice {
            selector: selector.into(),
            trouble,
            sub: None,
            actions: Vec::new(),
            closing: None,
            opens: None,
            hidden: false,
            kept_as: None,
            mark: Mark::NeedsYou,
            quiet: false,
            turn: None,
        }
    }

    pub fn kept_as(self, key: impl Into<String>) -> Notice {
        Notice { kept_as: Some(key.into()), ..self }
    }

    pub fn mark(self, mark: Mark) -> Notice {
        Notice { mark, ..self }
    }

    pub fn quiet(self) -> Notice {
        Notice { quiet: true, ..self }
    }

    pub fn turn(self, turn: impl Into<String>) -> Notice {
        Notice { turn: Some(turn.into()), ..self }
    }

    pub fn hidden(self, hidden: bool) -> Notice {
        Notice { hidden, ..self }
    }

    pub fn sub(self, sub: impl Into<String>) -> Notice {
        Notice { sub: Some(sub.into()), ..self }
    }

    pub fn action(mut self, action: Action) -> Notice {
        self.actions.push(action);
        self
    }

    pub fn closing(self, act: Act) -> Notice {
        Notice { closing: Some(act), ..self }
    }

    pub fn opens(self, act: Act) -> Notice {
        Notice { opens: Some(act), ..self }
    }

    /// What it is, for closing it: where it comes from and what it says.
    fn key(&self) -> String {
        match &self.kept_as {
            Some(key) => format!("{}\n{key}", self.selector),
            None => format!("{}\n{}", self.selector, self.trouble.words),
        }
    }
}

/// A note's fact and why the rest did not happen, as one notice says them: a sentence after a full
/// stop, a reason after a colon (`board core not renamed: board web already exists`).
pub fn fact_then_why(fact: &str, why: &str) -> String {
    match why.chars().next().is_some_and(char::is_uppercase) {
        true => format!("{fact}. {why}"),
        false => format!("{fact}: {why}"),
    }
}

/// Each window's notices as you left them.
#[derive(Default)]
struct Windows(HashMap<WindowId, Kept>);

impl Global for Windows {}

/// `notices` (oldest first) in `window`, newest nearest the status bar, `view` saying where a
/// folder they name goes; nothing when none shows.
pub fn stack(notices: Vec<Notice>, view: EntityId, window: &Window, cx: &mut App) -> Option<AnyElement> {
    let id = window.window_handle().window_id();
    let keys: Vec<String> = notices.iter().map(Notice::key).collect();
    let hidden: Vec<bool> = notices.iter().map(|notice| notice.hidden).collect();
    // A window closed takes its notices as you left them with it.
    let open: Vec<WindowId> = cx.windows().iter().map(|window| window.window_id()).collect();
    cx.default_global::<Windows>().0.retain(|window, _| open.contains(window));
    let (open, more) = shown(&keys, &hidden, cx.default_global::<Windows>().0.entry(id).or_default());
    if open.is_empty() {
        return None;
    }
    let mut notices: Vec<Option<Notice>> = notices.into_iter().map(Some).collect();
    let shown = open.into_iter().filter_map(|at| Some((notices[at].take()?, keys[at].clone())));
    let shown: Vec<AnyElement> = shown.map(|(notice, key)| element(notice, key, id, view, window, cx)).collect();
    let stack = div()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(layout::NOTICE_STACK_GAP))
        .when(more > 0, |stack| stack.child(more_element(more, id)))
        .children(shown);
    Some(stack.into_any_element())
}

/// A notice's panel: a menu's, its padding and its type.
fn panel() -> gpui::Div {
    let (top, right, bottom, left) = layout::NOTICE_PAD;
    crate::menu::panel(layout::NOTICE_WIDTH)
        .max_w_full()
        .flex_row()
        .pt(px(top))
        .pr(px(right))
        .pb(px(bottom))
        .pl(px(left))
        .text_size(px(text::META))
        .line_height(relative(text::LINE_HEIGHT))
}

/// One notice: its mark, its words, its grey line and its actions, its ×.
fn element(notice: Notice, key: String, window_id: WindowId, view: EntityId, window: &Window, cx: &App) -> AnyElement {
    let Notice { selector, trouble, sub, actions, closing, opens, mark, quiet, turn, .. } = notice;
    let copy = crate::trouble::copy(&trouble, &selector, ("Copy output", "Copied"), cx);
    let actions: Vec<AnyElement> =
        actions.into_iter().chain(copy).map(|action| crate::trouble::link(action, &selector)).collect();
    let close_id = format!("{selector}-close");
    let close = div()
        .id(SharedString::from(close_id.clone()))
        .debug_selector(move || close_id)
        .flex_none()
        .size(px(layout::NOTICE_CLOSE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(layout::RADIUS))
        .cursor_pointer()
        .text_color(colour::TEXT_SECONDARY)
        .hover(|close| close.bg(colour::HOVER).text_color(colour::TEXT))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            if let Some(closing) = &closing {
                closing(window, cx);
            }
            close(window_id, &key, cx);
        })
        .child(
            svg()
                .path("icons/close.svg")
                .size(px(layout::NOTICE_CLOSE_ICON))
                .text_color(Hsla::from(colour::TEXT_SECONDARY)),
        );
    let body = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(layout::NOTICE_LINE_GAP))
        .when(quiet, |body| body.text_color(colour::TEXT_SECONDARY))
        .child(crate::trouble::words(&trouble, &selector, view, window, cx))
        .children(sub.map(|sub| div().text_color(colour::TEXT_SECONDARY).child(sub)))
        .when(!actions.is_empty(), |body| {
            body.child(
                div()
                    .pt(px(layout::NOTICE_LINE_GAP))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(layout::NOTICE_ACTION_GAP))
                    .children(actions),
            )
        });
    let icon =
        |path: &'static str, tone| svg().path(path).size(px(layout::NOTICE_MARK)).text_color(tone).into_any_element();
    let mark = div().flex_none().pt(px(layout::NOTICE_MARK_DOWN)).child(match mark {
        Mark::NeedsYou => icon("icons/needs-you.svg", colour::FAILED),
        Mark::Landed => icon("icons/landed.svg", colour::TEXT_SECONDARY),
        Mark::Dot(state) => div()
            .size(px(layout::NOTICE_MARK))
            .flex()
            .items_center()
            .justify_center()
            .child(crate::dot::dot(state, SharedString::from(format!("{selector}-dot")), cx.reduce_motion()))
            .into_any_element(),
    });
    // A new state fades its words in, as the same notice turns (none with Reduce motion).
    let body: AnyElement = match turn.filter(|_| !cx.reduce_motion()) {
        Some(turn) => gpui::AnimationExt::with_animation(
            body,
            SharedString::from(format!("{selector}-turn-{turn}")),
            gpui::Animation::new(crate::theme::motion::NOTICE_TURN),
            |body, delta| body.opacity(delta),
        )
        .into_any_element(),
        None => body.into_any_element(),
    };
    panel()
        .id(SharedString::from(format!("{selector}-notice")))
        .debug_selector(move || selector)
        .gap(px(layout::NOTICE_MARK_GAP))
        // The hand only over a notice that opens something; it stays, as opening is not closing.
        .when_some(opens, |panel, opens| panel.cursor_pointer().on_click(move |_, window, cx| opens(window, cx)))
        .child(mark)
        .child(body)
        .child(close)
        .into_any_element()
}

/// `N more`: the older notices folded, a click opens them.
fn more_element(more: usize, window_id: WindowId) -> AnyElement {
    panel()
        .id("notices-more")
        .debug_selector(|| "notices-more".into())
        .cursor_pointer()
        .text_color(colour::YOU)
        .hover(|more| more.text_color(colour::YOU_HOVER))
        .on_click(move |_, _, cx| {
            cx.default_global::<Windows>().0.entry(window_id).or_default().all = true;
            cx.refresh_windows();
        })
        .child(oyez_core::say!("{more} more"))
        .into_any_element()
}

/// Closes the notice `key` in the window: it stays closed while it says the same.
fn close(window_id: WindowId, key: &str, cx: &mut App) {
    cx.default_global::<Windows>().0.entry(window_id).or_default().closed.insert(key.to_string());
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};

    struct Shown(Vec<(&'static str, Trouble)>);

    impl gpui::Render for Shown {
        fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let view = cx.entity_id();
            let again: Act = std::rc::Rc::new(|_, _| {});
            let notices = self
                .0
                .iter()
                .map(|(selector, trouble)| {
                    Notice::new(*selector, trouble.clone()).action(Action::new("Try again", again.clone()))
                })
                .collect();
            div().size_full().children(stack(notices, view, window, cx))
        }
    }

    #[gpui::test]
    fn a_notice_says_its_words_and_what_to_do_and_closed_it_stays_closed_while_it_says_the_same(
        cx: &mut TestAppContext,
    ) {
        let printed = Trouble::new("acme/api could not be cloned.").printed("fatal: repository not found\n");
        let (shown, cx) = cx.add_window_view(|_, _| Shown(vec![("clone", printed)]));
        cx.run_until_parked();
        let words = cx.debug_bounds("clone-words").expect("its words");
        let again = cx.debug_bounds("clone-try-again").expect("what to do, in blue");
        let copy = cx.debug_bounds("clone-copy-output").expect("what git printed, behind Copy output");
        assert!(words.bottom() <= again.top() && again.top() == copy.top(), "the words, then the actions on a line");
        let close = cx.debug_bounds("clone-close").expect("its \u{d7}");
        cx.simulate_click(close.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("clone").is_none(), "closed");
        shown.update(cx, |shown, cx| {
            shown.0.push(("sync", Trouble::new("The vault is not synced.")));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("clone").is_none(), "still saying it: still closed");
        assert!(cx.debug_bounds("sync").is_some());
        shown.update(cx, |shown, cx| {
            shown.0[0].1 = Trouble::new("acme/api could not be cloned again.");
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("clone").is_some(), "it says otherwise: shown again");
    }

    #[gpui::test]
    fn a_notice_kept_as_one_thing_stays_closed_whatever_it_says_next(cx: &mut TestAppContext) {
        struct Turning(&'static str, &'static str);
        impl gpui::Render for Turning {
            fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
                let notice = Notice::new("fix", Trouble::new(self.0)).kept_as(self.1);
                div().size_full().children(stack(vec![notice], cx.entity_id(), window, cx))
            }
        }
        let (turning, cx) = cx.add_window_view(|_, _| Turning("Not moved to done: check failed", "1"));
        cx.run_until_parked();
        let close = cx.debug_bounds("fix-close").unwrap();
        cx.simulate_click(close.center(), Modifiers::default());
        cx.run_until_parked();
        turning.update(cx, |turning, cx| {
            turning.0 = "pi is on it";
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("fix").is_none(), "closed for all it says after");
        turning.update(cx, |turning, cx| {
            *turning = Turning("Not moved to done: check failed twice", "2");
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("fix").is_some(), "it failed again: shown");
    }

    #[gpui::test]
    fn a_window_closed_takes_its_notices_as_left_with_it(cx: &mut TestAppContext) {
        let one = || Shown(vec![("sync", Trouble::new("The vault is not synced."))]);
        let first = cx.add_window(|_, _| one());
        let mut seen = gpui::VisualTestContext::from_window(*first, cx);
        seen.run_until_parked();
        let gone = first.window_id();
        let close = seen.debug_bounds("sync-close").unwrap().center();
        seen.simulate_click(close, Modifiers::default());
        seen.run_until_parked();
        let kept = |cx: &mut TestAppContext| cx.update(|cx| cx.global::<Windows>().0.contains_key(&gone));
        assert!(kept(cx), "closed in it: kept for it");
        first.update(cx, |_, window, _| window.remove_window()).unwrap();
        let second = cx.add_window(|_, _| one());
        gpui::VisualTestContext::from_window(*second, cx).run_until_parked();
        assert!(!kept(cx), "gone with its window");
    }

    #[gpui::test]
    fn past_three_the_oldest_fold_into_more_which_opens_them(cx: &mut TestAppContext) {
        let five = ["a", "b", "c", "d", "e"].map(|selector| (selector, Trouble::new(format!("{selector} failed."))));
        let (_, cx) = cx.add_window_view(|_, _| Shown(five.to_vec()));
        cx.run_until_parked();
        assert!(cx.debug_bounds("a").is_none() && cx.debug_bounds("b").is_none(), "the oldest, folded");
        let (c, e) = (cx.debug_bounds("c").unwrap(), cx.debug_bounds("e").unwrap());
        assert!(c.bottom() <= e.top(), "the newest nearest the bar");
        let more = cx.debug_bounds("notices-more").expect("2 more");
        assert!(more.bottom() <= c.top(), "above them");
        cx.simulate_click(more.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("a").is_some() && cx.debug_bounds("notices-more").is_none(), "opened");
    }

    #[gpui::test]
    fn a_click_on_a_notice_about_a_task_opens_it_and_not_on_its_links_or_its_close(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        struct Clicked(Rc<Cell<(u32, u32)>>);
        impl gpui::Render for Clicked {
            fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
                let (opened, acted) = (self.0.clone(), self.0.clone());
                let opens: Act = Rc::new(move |_, _| opened.set((opened.get().0 + 1, opened.get().1)));
                let act: Act = Rc::new(move |_, _| acted.set((acted.get().0, acted.get().1 + 1)));
                let trouble = Trouble::new("Not moved to done: cargo test failed");
                let notices = vec![
                    Notice::new("stopped", trouble).action(Action::new("Try again", act)).opens(opens),
                    Notice::new("update", Trouble::new("oyez could not update itself.")),
                ];
                div().size_full().children(stack(notices, cx.entity_id(), window, cx))
            }
        }
        let clicks = Rc::new(Cell::new((0, 0)));
        let (_, cx) = cx.add_window_view(|_, _| Clicked(clicks.clone()));
        cx.run_until_parked();
        let words = cx.debug_bounds("stopped-words").expect("its words");
        cx.simulate_click(words.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(clicks.get(), (1, 0), "its task opened");
        assert!(cx.debug_bounds("stopped").is_some(), "opening it is not closing it");
        let again = cx.debug_bounds("stopped-try-again").unwrap();
        cx.simulate_click(again.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(clicks.get(), (1, 1), "its action, and only it");
        let close = cx.debug_bounds("stopped-close").unwrap();
        cx.simulate_click(close.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(clicks.get(), (1, 1), "closed, not opened");
        assert!(cx.debug_bounds("stopped").is_none());
        let words = cx.debug_bounds("update-words").expect("one about no task");
        cx.simulate_click(words.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("update").is_some() && clicks.get() == (1, 1), "nothing");
    }

    #[test]
    fn a_click_on_a_notice_lands_on_its_task_unless_it_is_the_one_shown_then_on_its_failure_s_pane() {
        assert_eq!(lands(About::Task { here: false }), Some(Lands::Task), "from the board, another space");
        assert_eq!(lands(About::Task { here: true }), None, "its space already shown");
        assert_eq!(lands(About::Failure { here: false, run: true }), Some(Lands::Failure), "another vault");
        assert_eq!(lands(About::Failure { here: false, run: false }), Some(Lands::Failure), "its space, then");
        assert_eq!(lands(About::Failure { here: true, run: true }), Some(Lands::Failure), "its run's pane");
        assert_eq!(lands(About::Failure { here: true, run: false }), None, "its pane closed, its space shown");
    }

    fn keys(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_notice_is_hidden_only_where_what_it_is_about_is_on_screen() {
        let failure = Some(About::Failure { here: true, run: true });
        assert!(hidden(failure, true), "a failure, its run's pane on screen: that pane says it");
        assert!(!hidden(failure, false), "its pane behind a tab, or closed");
        assert!(!hidden(Some(About::Failure { here: false, run: true }), false), "the board, another space");
        assert!(!hidden(Some(About::Task { here: true }), true), "a delete that failed: no pane says it");
        assert!(!hidden(None, true), "about no task");
    }

    #[test]
    fn a_notice_hidden_keeps_its_place_closed_and_is_not_counted() {
        let mut kept = Kept::default();
        kept.closed.insert("b".into());
        assert_eq!(shown(&keys(&["a", "b"]), &[false, true], &mut kept), (vec![0], 0), "b hidden");
        assert_eq!(shown(&keys(&["a", "b"]), &[false, false], &mut kept), (vec![0], 0), "shown again: still closed");
        let mut kept = Kept::default();
        let five = keys(&["a", "b", "c", "d", "e"]);
        assert_eq!(shown(&five, &[false, false, false, false, true], &mut kept), (vec![1, 2, 3], 1), "4 drawn");
    }

    #[test]
    fn a_fact_and_its_why_read_as_one() {
        assert_eq!(
            fact_then_why("board core not renamed", "board `web` already exists"),
            "board core not renamed: board `web` already exists"
        );
        assert_eq!(
            fact_then_why("fix-auth moved to web", "This task's folder stayed on core."),
            "fix-auth moved to web. This task's folder stayed on core."
        );
    }

    #[test]
    fn the_newest_three_show_and_the_rest_fold_into_more() {
        let mut kept = Kept::default();
        assert_eq!(shown(&keys(&["a", "b"]), &[false; 2], &mut kept), (vec![0, 1], 0));
        assert_eq!(shown(&keys(&["a", "b", "c", "d", "e"]), &[false; 5], &mut kept), (vec![2, 3, 4], 2));
        kept.all = true;
        let all = shown(&keys(&["a", "b", "c", "d", "e"]), &[false; 5], &mut kept);
        assert_eq!(all, (vec![0, 1, 2, 3, 4], 0), "2 more, opened");
        assert_eq!(shown(&keys(&["a", "b"]), &[false; 2], &mut kept), (vec![0, 1], 0));
        assert!(!kept.all, "three or fewer: more closes again");
    }

    #[test]
    fn a_notice_closed_stays_closed_while_it_says_the_same_and_shows_again_once_it_happens_again() {
        let mut kept = Kept::default();
        kept.closed.insert("b".into());
        assert_eq!(shown(&keys(&["a", "b"]), &[false; 2], &mut kept), (vec![0], 0), "closed");
        assert_eq!(shown(&keys(&["a", "b2"]), &[false; 2], &mut kept), (vec![0, 1], 0), "it says otherwise: shown");
        assert_eq!(shown(&keys(&["a", "b"]), &[false; 2], &mut kept), (vec![0, 1], 0), "gone, then back: shown");
    }
}
