//! A tags field (`oyez-new-task`, `oyez-task-menu` Tags…): words by spaces or commas, the vault's
//! tags offered under it as the last one is typed, most used first (`core::tags::offered`). ↑ and
//! ↓ light one, Return or a click takes it; Return with none offered is the field's `Entered`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Window,
    canvas, deferred, div, px,
};
use gpui_base::input::{Input, InputEvent, InputState};
use oyez_core::tags;

use crate::form;
use crate::menu;
use crate::theme::{layout, space};

/// Return pressed with nothing offered: what is typed is done.
pub struct Entered;

impl EventEmitter<Entered> for TagsField {}

pub struct TagsField {
    input: Entity<InputState>,
    /// The vault's tags and how many tasks have each, the most used first.
    known: Vec<(String, usize)>,
    /// The offer lit, among those shown.
    lit: usize,
    /// Where its offers were last drawn, while they show: they hang past what holds the field.
    offers_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    _typing: Subscription,
}

impl TagsField {
    /// A field holding `tags`, offering `known` (`tags::of_vault`).
    pub fn new(tags: &[String], known: Vec<(String, usize)>, window: &mut Window, cx: &mut Context<Self>) -> TagsField {
        let value = tags.join(" ");
        let input = cx.new(|cx| {
            let mut input = form::input(InputState::new(window, cx));
            input.set_value(value, window, cx);
            input
        });
        let typing = cx.subscribe_in(&input, window, |field, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                field.lit = 0;
                cx.notify();
            }
            // Return takes the offer lit; with none offered, what is typed is done.
            InputEvent::PressEnter { .. } => match field.offered(cx).get(field.lit).map(|(tag, _)| tag.clone()) {
                Some(tag) => field.take(&tag, window, cx),
                None => cx.emit(Entered),
            },
            _ => {}
        });
        TagsField { input, known, lit: 0, offers_at: Rc::default(), _typing: typing }
    }

    /// The tags typed, as words (`tags::words`).
    pub fn tags(&self, cx: &App) -> Vec<String> {
        let value = self.input.read(cx).value();
        tags::words([value.as_ref()]).into_iter().map(String::from).collect()
    }

    /// What is typed, as typed.
    #[cfg(test)]
    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Whether `at` is on its offers: a click there is the field's, not a click away from it.
    pub fn over_offers(&self, at: Point<Pixels>) -> bool {
        self.offers_at.get().is_some_and(|offers| offers.contains(&at))
    }

    /// The tags it offers for what is typed.
    fn offered(&self, cx: &App) -> Vec<(String, usize)> {
        let value = self.input.read(cx).value();
        tags::offered(&value, &self.known).into_iter().cloned().collect()
    }

    /// `tag` taken: the word being typed becomes it, the caret after it for the next.
    fn take(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        let value = tags::completed(&self.input.read(cx).value(), tag);
        self.input.update(cx, |input, cx| input.set_value(value, window, cx));
        window.focus(&self.input.read(cx).focus_handle(cx), cx);
        self.lit = 0;
        cx.notify();
    }

    /// ↑ or ↓ (`down`) among the offers, while there are any. What holds the field and binds
    /// them itself (the board's selection) hands them here.
    pub fn step(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let offered = self.offered(cx).len();
        if offered == 0 {
            return false;
        }
        self.lit = if down { (self.lit + 1).min(offered - 1) } else { self.lit.saturating_sub(1) };
        cx.notify();
        true
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.number_of_modifiers() > 0 {
            return;
        }
        let down = match event.keystroke.key.as_str() {
            "up" => false,
            "down" => true,
            _ => return,
        };
        if self.step(down, cx) {
            cx.stop_propagation();
        }
    }
}

impl Focusable for TagsField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for TagsField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let offered = if focused { self.offered(cx) } else { Vec::new() };
        let lit = self.lit.min(offered.len().saturating_sub(1));
        // Where they are drawn, said again as they are; none shown, none.
        self.offers_at.set(None);
        let offers_at = self.offers_at.clone();
        let offers = (!offered.is_empty()).then(|| {
            let items = offered.into_iter().enumerate().map(|(index, (tag, count))| {
                let said = oyez_core::words::count(count, "task");
                menu::item(format!("tags-offer-{index}"), SharedString::from(tag.clone()), said, true, index == lit)
                    // On the press, before the field loses the keyboard.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |field, _, window, cx| {
                            cx.stop_propagation();
                            field.take(&tag, window, cx);
                        }),
                    )
            });
            let placed =
                canvas(move |bounds, _, _| offers_at.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full();
            let panel = menu::panel(layout::TAGS_OFFER_WIDTH)
                .debug_selector(|| "tags-offers".into())
                .relative()
                .children(items)
                .child(placed);
            // Over what is under the field, as a menu.
            deferred(div().absolute().top(px(layout::FIELD_HEIGHT + space::S8)).left_0().child(panel)).with_priority(1)
        });
        div()
            .relative()
            .capture_key_down(cx.listener(Self::key_down))
            .child(form::field_box(focused).child(div().flex_1().child(Input::new(&self.input))))
            .children(offers)
    }
}
