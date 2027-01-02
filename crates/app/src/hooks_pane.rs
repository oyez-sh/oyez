//! A column's run of hooks, in a pane of its task (`mockups/oyez-hooks-pane.html`, decisions.md
//! §9): a terminal showing each hook as it runs (its heading, its command, its output as it comes,
//! how it ended; written by `core::hook_run`), and a foot saying where the task is going and what
//! is left. Once a hook failed, the same pane is the failure's: `send to <agent> ⌘L`, `copy` and
//! `retry ⌘↵` at its foot.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use oyez_core::hooks::Watch;

use crate::dot::DotState;
use crate::keymap::{Command, Scope};
use crate::pane;
use crate::terminal_view::TerminalView;
use crate::theme::{colour, layout, text};

gpui::actions!(hooks_pane, [SendOutput]);

/// What the pane asks of others: its space, a message typed to its agent; its workspace, the
/// failed hook run again.
pub enum HooksEvent {
    Send(String),
    /// The failure went to its agent, by its tab's name.
    Sent(SharedString),
    Retry,
}

impl EventEmitter<HooksEvent> for HooksPane {}

/// Where the run is.
enum State {
    /// A hook runs, or is about to: its name and since when, once it runs.
    Running { foot: String, hook: Option<(String, Instant)> },
    /// It ended with nothing to do: every hook passed, or the rest were cancelled.
    Ended { foot: String },
    /// A hook failed: what `copy` copies (its name, command and output) and what `send` types to
    /// the agent, and whether it was.
    Failed { foot: String, copy: String, message: String, sent: Sent },
}

/// A failure's output, as sent to the agent (`check-output-sent-once`): once typed, it is not
/// sent again; a send that reached no one is said.
#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Not,
    To(SharedString),
    /// It reached no one: the agent it was for.
    Missed(SharedString),
}

/// What a failure's foot says of sending its output.
#[derive(Clone, Debug, PartialEq)]
pub enum SendFoot {
    /// `send to <agent> ⌘L`, after, in coral, the agent the last send missed.
    Link { agent: SharedString, missed: Option<SharedString> },
    /// `sent to <agent>`, grey: it went, once.
    Sent(SharedString),
    /// `<agent>'s pane is gone`, coral: a send found no agent in the space.
    Gone(SharedString),
    /// `no agent in this space`, grey.
    NoAgent,
}

/// What the foot says of a send, from where it is and the space's agent now.
fn send_foot(sent: &Sent, agent: Option<&SharedString>) -> SendFoot {
    match (sent, agent) {
        (Sent::To(to), _) => SendFoot::Sent(to.clone()),
        (Sent::Missed(was), Some(agent)) => SendFoot::Link { agent: agent.clone(), missed: Some(was.clone()) },
        (Sent::Not, Some(agent)) => SendFoot::Link { agent: agent.clone(), missed: None },
        (Sent::Missed(was), None) => SendFoot::Gone(was.clone()),
        (Sent::Not, None) => SendFoot::NoAgent,
    }
}

pub struct HooksPane {
    /// The column whose hooks these are: its tab says `done hooks`.
    column: SharedString,
    terminal: Entity<TerminalView>,
    state: State,
    /// How long its hooks took, run by run: what `all 6 passed` says.
    took: Duration,
    /// The space's agent, by its tab's name.
    agent: Option<SharedString>,
    /// The agent last told, kept once its pane goes: whom a send that found no one was for.
    was: Option<SharedString>,
    in_strip: bool,
    copied: pane::Copied,
    /// Draws the running hook's time again when it next reads differently.
    _tick: Option<Task<()>>,
}

impl HooksPane {
    /// A run of `column`'s hooks, showing `restore` first (what it showed before oyez quit).
    pub fn new(column: &str, restore: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) -> HooksPane {
        let terminal = cx.new(|cx| {
            let mut terminal = TerminalView::fed(restore, window, cx);
            // Its strip, or this pane's header, says what it is: the terminal says nothing.
            terminal.set_in_strip(true, cx);
            terminal
        });
        HooksPane {
            column: column.to_string().into(),
            terminal,
            state: State::Running { foot: String::new(), hook: None },
            took: Duration::ZERO,
            agent: None,
            was: None,
            in_strip: false,
            copied: pane::Copied::default(),
            _tick: None,
        }
    }

    /// Where a hook's output goes as it comes: this pane's terminal, as wide as it is now.
    pub fn watch(&self, cx: &App) -> Option<Watch> {
        let feeder = self.terminal.read(cx).feeder()?;
        let columns = u16::try_from(feeder.columns()).unwrap_or(u16::MAX);
        Some(Watch { columns, out: std::sync::Arc::new(move |bytes: &[u8]| feeder.feed(bytes)) })
    }

    /// Writes a line oyez says (`hook_run`) into its terminal.
    pub fn write(&self, text: &str, cx: &App) {
        if let Some(feeder) = self.terminal.read(cx).feeder() {
            feeder.feed(text.as_bytes());
        }
    }

    /// It runs: `foot` says where the task goes and what is left; `hook`, the one running now.
    pub fn running(&mut self, foot: String, hook: Option<String>, cx: &mut Context<Self>) {
        let hook = hook.map(|hook| (hook, Instant::now()));
        let since = hook.as_ref().map(|(_, since)| *since);
        // It runs on: where it failed is no longer where the lines are.
        self.terminal.update(cx, |terminal, cx| terminal.clear_failing(cx));
        self.state = State::Running { foot, hook };
        // Drawn again only when its time reads differently (`12s`, `13s`, then `1m`, `2m`).
        self._tick = since.map(|since| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(oyez_core::date::until_short_changes(since.elapsed())).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
        });
        cx.notify();
    }

    /// A hook ended, after `took`.
    pub fn ran(&mut self, took: Duration) {
        self.took += took;
    }

    /// How long its hooks took, run by run.
    pub fn took(&self) -> Duration {
        self.took
    }

    /// It ended with nothing left to do: `foot` says how.
    pub fn ended(&mut self, foot: String, cx: &mut Context<Self>) {
        self.state = State::Ended { foot };
        self._tick = None;
        cx.notify();
    }

    /// A hook failed: `copy`, its name, command and output; `message`, what its agent is sent.
    pub fn failed(&mut self, foot: String, copy: String, message: String, cx: &mut Context<Self>) {
        self.state = State::Failed { foot, copy, message, sent: Sent::Not };
        self._tick = None;
        cx.notify();
    }

    /// What reads its output on any thread: a failure's, kept for its agent to read.
    pub fn reader(&self, cx: &App) -> Option<oyez_terminal::session::Reader> {
        self.terminal.read(cx).reader()
    }

    /// What its agent is sent of its failure, once what it named could not be kept.
    pub fn set_message(&mut self, now: String) {
        if let State::Failed { message, .. } = &mut self.state {
            *message = now;
        }
    }

    /// Whether its hooks still run.
    pub fn is_running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }

    /// All it shows, as bytes to show again (`screen::history`).
    pub fn history(&self, cx: &App) -> Vec<u8> {
        self.terminal.read(cx).history()
    }

    /// A failure's foot, what `copy` gives and what its agent is sent.
    pub fn failure(&self) -> Option<(&str, &str, &str)> {
        match &self.state {
            State::Failed { foot, copy, message, .. } => Some((foot, copy, message)),
            State::Running { .. } | State::Ended { .. } => None,
        }
    }

    /// What it shows, its last `lines` as text (`read_pane` reads it).
    pub fn tail_text(&self, lines: usize, cx: &App) -> String {
        self.terminal.read(cx).tail_text(lines)
    }

    /// Where it failed: at the line its tool first said so, marked, else at its end.
    pub fn show_failure(&mut self, cx: &mut Context<Self>) {
        self.terminal.update(cx, |terminal, cx| terminal.show_first_failing(cx));
    }

    /// The row its failing line is marked on, for tests.
    #[cfg(test)]
    pub fn failing_row(&self, cx: &App) -> Option<usize> {
        self.terminal.read(cx).failing_row()
    }

    /// How many lines into its history it is scrolled, for tests.
    #[cfg(test)]
    pub fn scrolled(&self, cx: &App) -> usize {
        self.terminal.read(cx).scrolled()
    }

    /// Scrolls `lines` into its history, for tests.
    #[cfg(test)]
    pub fn scroll(&mut self, lines: i32, cx: &mut Context<Self>) {
        self.terminal.update(cx, |terminal, cx| terminal.scroll(lines, cx));
    }

    /// What its foot says at its left, and the hook it says is running, for tests.
    #[cfg(test)]
    pub fn foot(&self) -> (String, Option<String>) {
        match &self.state {
            State::Running { foot, hook } => (foot.clone(), hook.as_ref().map(|(hook, _)| hook.clone())),
            State::Ended { foot } | State::Failed { foot, .. } => (foot.clone(), None),
        }
    }

    /// The agent its output goes to, by its tab's name, as the space says.
    pub fn set_agent(&mut self, agent: Option<SharedString>, cx: &mut Context<Self>) {
        if self.agent != agent {
            // Another agent to send to: what the last send missed no longer matters.
            if let (Some(_), State::Failed { sent: sent @ Sent::Missed(_), .. }) = (&agent, &mut self.state) {
                *sent = Sent::Not;
            }
            self.was = agent.clone().or_else(|| self.was.take());
            self.agent = agent;
            cx.notify();
        }
    }

    pub fn set_in_strip(&mut self, in_strip: bool, cx: &mut Context<Self>) {
        if in_strip != self.in_strip {
            self.in_strip = in_strip;
            cx.notify();
        }
    }

    /// Its tab: the column's hooks, after a violet dot while they run, a coral one once one failed.
    pub fn face(&self) -> pane::Face {
        let dot = match self.state {
            State::Running { .. } => Some(DotState::Automating),
            State::Failed { .. } => Some(DotState::Failed),
            State::Ended { .. } => None,
        };
        pane::Face { handle: None, label: format!("{} hooks", self.column).into(), dot, unsaved: false }
    }

    /// What the space says of a send: typed to `agent`, or reaching no one.
    pub fn sent(&mut self, agent: Option<SharedString>, cx: &mut Context<Self>) {
        let missed = self.was.clone().map(Sent::Missed);
        if let State::Failed { sent, .. } = &mut self.state
            && let Some(now) = agent.clone().map(Sent::To).or(missed)
        {
            *sent = now;
            cx.notify();
        }
        if let Some(agent) = agent {
            cx.emit(HooksEvent::Sent(agent));
        }
    }

    /// The agent a failure's output goes to from here, while it can go: not sent yet, an agent
    /// in the space (what the notice offers, `Send to <agent>`).
    pub fn sendable_to(&self) -> Option<SharedString> {
        match &self.state {
            State::Failed { sent, .. } => match send_foot(sent, self.agent.as_ref()) {
                SendFoot::Link { agent, .. } => Some(agent),
                SendFoot::Sent(_) | SendFoot::Gone(_) | SendFoot::NoAgent => None,
            },
            State::Running { .. } | State::Ended { .. } => None,
        }
    }

    /// ⌘L: the failure's output to the agent, once, while there is one it is for.
    pub fn send(&mut self, cx: &mut Context<Self>) {
        if let State::Failed { message, sent, .. } = &self.state
            && !matches!(sent, Sent::To(_))
            && self.was.is_some()
        {
            cx.emit(HooksEvent::Send(message.clone()));
        }
    }

    /// What its foot says of sending the failure's output, once one failed, for tests.
    #[cfg(test)]
    pub fn send_words(&self) -> Option<SendFoot> {
        match &self.state {
            State::Failed { sent, .. } => Some(send_foot(sent, self.agent.as_ref())),
            State::Running { .. } | State::Ended { .. } => None,
        }
    }

    /// `copy`: the hook's name, its command and its output, as one block.
    fn copy(&mut self, cx: &mut Context<Self>) {
        if let State::Failed { copy, .. } = &self.state {
            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            self.copied.now(|pane: &mut HooksPane| &mut pane.copied, cx);
        }
    }

    /// Its foot's right: the hook running and for how long; a failure's actions.
    fn foot_right(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        match &self.state {
            State::Running { hook: Some((hook, since)), .. } => Some(
                div()
                    .flex()
                    .gap(px(layout::HOOKS_LINK_GAP))
                    .child(div().text_color(colour::TEXT).child(hook.clone()))
                    .child(oyez_core::date::short(since.elapsed()))
                    .into_any_element(),
            ),
            State::Running { hook: None, .. } | State::Ended { .. } => None,
            State::Failed { sent, .. } => {
                let gone = |agent: SharedString| {
                    div().text_color(colour::FAILED).child(oyez_core::say!("{agent}'s pane is gone"))
                };
                let (missed, send) = match send_foot(sent, self.agent.as_ref()) {
                    SendFoot::Sent(agent) => (None, div().child(format!("sent to {agent}")).into_any_element()),
                    SendFoot::Link { agent, missed } => (
                        missed.map(gone),
                        link("hooks-send", format!("send to {agent}"), Some(Command::SendOutput))
                            .on_click(cx.listener(|pane, _, _, cx| pane.send(cx)))
                            .into_any_element(),
                    ),
                    SendFoot::Gone(agent) => (None, gone(agent).into_any_element()),
                    SendFoot::NoAgent => (None, div().child("no agent in this space").into_any_element()),
                };
                let copy = match self.copied.element() {
                    Some(copied) => copied.into_any_element(),
                    None => link("hooks-copy", "copy".into(), None)
                        .on_click(cx.listener(|pane, _, _, cx| pane.copy(cx)))
                        .into_any_element(),
                };
                let retry = link("hooks-retry", "retry".into(), Some(Command::RetryMove))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(HooksEvent::Retry)));
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(layout::HOOKS_FOOT_GAP))
                        .children(missed)
                        .child(send)
                        .child(copy)
                        .child(retry)
                        .into_any_element(),
                )
            }
        }
    }
}

/// A blue link at the foot, with its keys when it has them.
fn link(id: &'static str, words: String, keys: Option<Command>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .items_center()
        .gap(px(layout::HOOKS_LINK_GAP))
        .cursor_pointer()
        .text_color(colour::YOU)
        .hover(|link| link.text_color(colour::YOU_HOVER))
        .child(words)
        .children(keys.map(|keys| crate::chrome::key_hint(crate::keymap::shown(keys))))
}

impl Focusable for HooksPane {
    /// Its terminal's: what it shows is scrolled, found in and selected there.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.terminal.focus_handle(cx)
    }
}

impl Render for HooksPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = (!self.in_strip).then(|| pane::header().child(pane::name(self.face().label)));
        let foot_left = match &self.state {
            State::Running { foot, .. } | State::Ended { foot } | State::Failed { foot, .. } => foot.clone(),
        };
        let right = self.foot_right(cx);
        let (foot_y, foot_x) = layout::HOOKS_FOOT_PAD;
        let foot = div()
            .debug_selector(|| "hooks-foot".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(layout::HOOKS_FOOT_GAP))
            .py(px(foot_y))
            .px(px(foot_x))
            .border_t(px(layout::HAIRLINE))
            .border_color(colour::HAIRLINE)
            .text_size(px(text::META))
            .text_color(colour::TEXT_SECONDARY)
            .whitespace_nowrap()
            .child(div().min_w_0().truncate().child(foot_left))
            .children(right.map(|right| div().ml_auto().flex_none().child(right)));
        div()
            .id("hooks-pane")
            .debug_selector(|| "hooks-pane".into())
            .key_context(Scope::Check.context().unwrap_or_default())
            .on_action(cx.listener(|pane, _: &SendOutput, _, cx| pane.send(cx)))
            .size_full()
            .flex()
            .flex_col()
            .children(header)
            .child(div().flex_1().min_h_0().child(self.terminal.clone()))
            .child(foot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> SharedString {
        "Claude Code".into()
    }

    #[test]
    fn an_output_not_yet_sent_is_a_link_to_the_agent() {
        assert_eq!(send_foot(&Sent::Not, Some(&claude())), SendFoot::Link { agent: claude(), missed: None });
        assert_eq!(send_foot(&Sent::Not, None), SendFoot::NoAgent);
    }

    #[test]
    fn an_output_sent_says_so_whatever_the_agent_now() {
        assert_eq!(send_foot(&Sent::To(claude()), Some(&claude())), SendFoot::Sent(claude()));
        assert_eq!(send_foot(&Sent::To(claude()), None), SendFoot::Sent(claude()), "its pane closed since");
    }

    #[test]
    fn a_send_that_missed_says_whose_pane_is_gone_and_stays_a_link() {
        let missed = Sent::Missed(claude());
        assert_eq!(send_foot(&missed, None), SendFoot::Gone(claude()));
        assert_eq!(send_foot(&missed, Some(&claude())), SendFoot::Link { agent: claude(), missed: Some(claude()) });
    }
}
