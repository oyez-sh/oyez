//! Files dragged in from Finder and let go over an element.
//!
//! GPUI's `on_drop` asks whether the pointer hovers the element, and after a key press its hover
//! says nowhere until the mouse moves; a drag from Finder brings the window no mouse move of its
//! own, so a pane typed into, then dropped on, would take nothing. A zone asks where the pointer
//! is instead, under whatever covers the element (a sheet's backdrop) as hover would.

use std::path::PathBuf;

use gpui::{
    App, DispatchPhase, DragMoveEvent, ElementId, ExternalPaths, HitboxBehavior, InteractiveElement, IntoElement,
    MouseDownEvent, MouseUpEvent, ParentElement, Styled, Window, canvas, div,
};

/// A layer over its parent, which must be `relative`, that hands `on_drop` the paths of files let
/// go over it. `id` keeps what is being dragged from frame to frame: unique in its view.
pub fn zone(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
    on_drop: impl Fn(&[PathBuf], &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    // The files being dragged, as their last move over the window said: a drop's mouse-up does not.
    let dragged = window.use_keyed_state(id, cx, |_, _| None::<ExternalPaths>);
    let held = dragged.clone();
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .on_drag_move(move |event: &DragMoveEvent<ExternalPaths>, _, cx| {
            let paths = event.drag(cx);
            // Every move of the drag says the same files: copied once, not once a move.
            if held.read(cx).as_ref() != Some(paths) {
                let paths = paths.clone();
                held.update(cx, |held, _| *held = Some(paths));
            }
        })
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    // A press starts any drag of the window's own (a tab): files are not dragged.
                    let pressed = dragged.clone();
                    window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            pressed.update(cx, |held, _| *held = None);
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some(paths) = dragged.update(cx, |held, _| held.take()) else { return };
                        if cx.has_active_drag() && hitbox.is_hovered_at(event.position, window) {
                            on_drop(paths.paths(), window, cx);
                        }
                    });
                },
            )
            .size_full(),
        )
}
