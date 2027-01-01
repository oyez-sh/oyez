//! A column's pie (decisions.md §4 column states, `mockups/oyez-board.html`): its state drawn
//! before its name in its header, and as the dot of a card in it while no agent is live there.
//! The ring is a hairline on a round div and done a round div filled, as the dot is; a started
//! column's share and canceled's stroke are one path each, painted in a canvas, so any share is
//! one shape and no step needs an icon of its own.

use gpui::{AnyElement, IntoElement, ParentElement, PathBuilder, Rgba, Styled, div, point, px};

use oyez_core::board::Pie;

use crate::theme::layout;

/// `pie`, `size` across, in `colour`.
pub fn pie(pie: Pie, size: f32, colour: Rgba) -> AnyElement {
    let round = div().flex_none().size(px(size)).rounded_full();
    if pie == Pie::Full {
        return round.bg(colour).into_any_element();
    }
    let ring = round.relative().border(px(layout::HAIRLINE)).border_color(colour);
    if pie == Pie::Empty {
        return ring.into_any_element();
    }
    let drawn = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let centre = bounds.center();
            let at = |(x, y): (f32, f32)| point(centre.x + px(x), centre.y + px(y));
            let path = match pie {
                Pie::Share { .. } => {
                    let (end, long) = wedge_end(pie.share(), radius(size));
                    let mut path = PathBuilder::fill();
                    path.move_to(centre);
                    path.line_to(at((0.0, -radius(size))));
                    path.arc_to(point(px(radius(size)), px(radius(size))), px(0.0), long, true, at(end));
                    path.close();
                    path
                }
                _ => {
                    let (from, to) = stroke(radius(size));
                    let mut path = PathBuilder::stroke(px(layout::HAIRLINE));
                    path.move_to(at(from));
                    path.line_to(at(to));
                    path
                }
            };
            // A shape the path builder cannot take is left out of this frame; its ring still shows.
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .top(px(-layout::HAIRLINE))
    .left(px(-layout::HAIRLINE))
    .size(px(size));
    ring.child(drawn).into_any_element()
}

/// The circle a pie's share and stroke reach: the ring's centre line, so the wedge meets the ring
/// with no seam.
fn radius(size: f32) -> f32 {
    size / 2.0 - layout::HAIRLINE / 2.0
}

/// Where a wedge of `share` (0 to 1) ends on a circle of `radius`, from its centre, going
/// clockwise from the top (`y` down, as the screen's); and whether its arc goes the long way.
fn wedge_end(share: f32, radius: f32) -> ((f32, f32), bool) {
    let angle = share * std::f32::consts::TAU;
    ((radius * angle.sin(), -radius * angle.cos()), share > 0.5)
}

/// Canceled's stroke, from its centre: corner to corner, bottom left to top right, ending on the
/// ring.
fn stroke(radius: f32) -> ((f32, f32), (f32, f32)) {
    let d = radius * std::f32::consts::FRAC_1_SQRT_2;
    ((-d, d), (d, -d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near((x, y): (f32, f32), (ex, ey): (f32, f32)) -> bool {
        (x - ex).abs() < 1e-4 && (y - ey).abs() < 1e-4
    }

    #[test]
    fn a_wedge_goes_clockwise_from_the_top_the_long_way_past_half() {
        let (quarter, long) = wedge_end(0.25, 3.0);
        assert!(near(quarter, (3.0, 0.0)) && !long, "a quarter ends at the right: {quarter:?}");
        let (third, _) = wedge_end(1.0 / 3.0, 3.0);
        assert!(third.0 > 0.0 && third.1 > 0.0, "a third, past the right, below the middle: {third:?}");
        let (two_thirds, long) = wedge_end(2.0 / 3.0, 3.0);
        assert!(two_thirds.0 < 0.0 && two_thirds.1 > 0.0 && long, "two thirds, at the left, the long way");
    }

    #[test]
    fn canceled_is_struck_corner_to_corner_ending_on_the_ring() {
        let (from, to) = stroke(3.0);
        assert!(from.0 < 0.0 && from.1 > 0.0 && to.0 > 0.0 && to.1 < 0.0, "bottom left to top right");
        assert!(((to.0 * to.0 + to.1 * to.1).sqrt() - 3.0).abs() < 1e-4, "on the ring");
        assert_eq!(radius(layout::PIE), 3.0, "7 px: its ring's centre line at 3");
    }
}
