//! A menu as the mockups draw them (the task menu of `oyez-task-menu`, a column's, the
//! vaults'): a panel a step above the ground, its items, rules and section labels.
//! Views add what each item does.

use gpui::{
    Div, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful, StyleRefinement, Styled, div,
    prelude::FluentBuilder, px, relative,
};

use crate::theme::{colour, layout, text};

/// The panel, `width` wide, its items to add: its `surface`, with its shadow; it takes the clicks
/// over what is under it.
pub fn panel(width: f32) -> Div {
    let (down, blur, strength) = layout::MENU_SHADOW;
    surface(width).occlude().shadow(vec![gpui::BoxShadow {
        color: Hsla::black().opacity(strength),
        offset: gpui::point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }])
}

/// A panel's surface alone, `width` wide: the sheet's grey, a hairline border, rounded, its type.
pub fn surface(width: f32) -> Div {
    div()
        .w(px(width))
        .p(px(layout::MENU_PAD))
        .flex()
        .flex_col()
        .bg(colour::SHEET)
        .border(px(layout::HAIRLINE))
        .border_color(colour::HAIRLINE)
        .rounded(px(layout::MENU_RADIUS))
        .text_size(px(text::BODY))
        .line_height(relative(text::LINE_HEIGHT))
        .text_color(colour::TEXT)
        .cursor_default()
}

/// An item: its title, and at its right what it says (a key, `current`, `not installed`), in the
/// secondary tone. One that can be chosen (`enabled`) shows the hover grey under the pointer;
/// `lit` keeps it there (a submenu open from it). Found in tests by `selector`.
pub fn item(
    selector: String,
    title: impl Into<SharedString>,
    right: impl Into<SharedString>,
    enabled: bool,
    lit: bool,
) -> Stateful<Div> {
    entry(selector, title.into(), None, right.into(), enabled, lit, false)
}

/// An item with a quiet note after its title (a view's query: `mine  @me`), else as `item`.
pub fn noted(
    selector: String,
    title: impl Into<SharedString>,
    note: impl Into<SharedString>,
    right: impl Into<SharedString>,
    lit: bool,
) -> Stateful<Div> {
    entry(selector, title.into(), Some(note.into()), right.into(), true, lit, false)
}

/// An item that removes or deletes something: as `item`, its title coral under the pointer.
pub fn destructive(
    selector: String,
    title: impl Into<SharedString>,
    right: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    entry(selector, title.into(), None, right.into(), enabled, false, true)
}

/// An item, its hover set once: GPUI allows one.
fn entry(
    selector: String,
    title: SharedString,
    note: Option<SharedString>,
    right: SharedString,
    enabled: bool,
    lit: bool,
    destructive: bool,
) -> Stateful<Div> {
    let shown = selector.clone();
    div()
        .id(SharedString::from(selector))
        .debug_selector(move || shown)
        .flex()
        .gap(px(layout::MENU_ITEM_GAP))
        .py(px(layout::MENU_ITEM_PAD.0))
        .px(px(layout::MENU_ITEM_PAD.1))
        .rounded(px(layout::RADIUS))
        .when(enabled, |item| item.cursor_pointer().hover(move |style| hovered(style, destructive)))
        .when(lit, |item| item.bg(colour::HOVER))
        .child(title)
        .children(note.map(|note| div().text_size(px(text::META)).text_color(colour::TEXT_SECONDARY).child(note)))
        .child(div().ml_auto().text_size(px(text::META)).text_color(colour::TEXT_SECONDARY).child(right))
}

/// An item under the pointer: the hover grey, and a destructive one's title coral (David: coral is
/// failure, danger and destructive actions).
fn hovered(style: StyleRefinement, destructive: bool) -> StyleRefinement {
    let style = style.bg(colour::HOVER);
    if destructive { style.text_color(colour::FAILED) } else { style }
}

/// Where the pointer is for a menu that opens under it (the title's `+`, a board's `▾`): on its
/// button, on the menu. Open while either has it; once neither has, it closes after a grace
/// (`NEW_MENU_GRACE`), so the pointer can cross the gap between them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hover {
    on_button: bool,
    on_menu: bool,
}

impl Hover {
    /// The pointer onto or off the button (`button`) or the menu (`menu`), what is not said as it
    /// was: whether either has it now.
    pub fn moved(&mut self, button: Option<bool>, menu: Option<bool>) -> bool {
        self.on_button = button.unwrap_or(self.on_button);
        self.on_menu = menu.unwrap_or(self.on_menu);
        self.on_button || self.on_menu
    }
}

/// A section's label over its items (`assignee`, `tags`): quiet, at the meta size.
pub fn label(title: &'static str) -> impl IntoElement {
    let (top, side, bottom) = layout::MENU_LABEL_PAD;
    div()
        .pt(px(top))
        .px(px(side))
        .pb(px(bottom))
        .text_size(px(text::META))
        .text_color(colour::TEXT_SECONDARY)
        .child(title)
}

/// A hairline between groups of items.
pub fn rule() -> impl IntoElement {
    div().my(px(layout::MENU_RULE_MARGIN)).h(px(layout::HAIRLINE)).bg(colour::HAIRLINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_under_the_pointer_is_open_while_its_button_or_it_has_the_pointer() {
        let mut hover = Hover::default();
        assert!(hover.moved(Some(true), None), "onto the button");
        assert!(hover.moved(None, Some(true)), "onto the menu, the button's still said");
        assert!(hover.moved(Some(false), None), "off the button, on the menu");
        assert!(!hover.moved(None, Some(false)), "off both: it closes");
        assert!(!hover.moved(Some(false), Some(false)));
    }

    #[test]
    fn a_destructive_item_turns_coral_under_the_pointer() {
        let coral = Some(Hsla::from(colour::FAILED));
        assert_eq!(hovered(StyleRefinement::default(), true).text.color, coral);
        assert_eq!(hovered(StyleRefinement::default(), false).text.color, None, "the others keep their tone");
        let ground = Some(gpui::Fill::from(colour::HOVER));
        assert_eq!(hovered(StyleRefinement::default(), true).background, ground, "on the hover grey");
    }
}
