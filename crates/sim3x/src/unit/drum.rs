//! Readouts whose last figures roll like a counter's drums.

use sim_glass::{Canvas, Rect, Text, pt};

/// One drum: the figures it shows and how far it has rolled to the next.
struct Drum {
    /// The figures in the window, and the ones that follow and precede them.
    now: String,
    next: String,
    before: String,
    /// Share of the way to the next figures.
    rolled: f32,
}

fn draw(canvas: &mut Canvas<'_>, window: Rect, style: Text, drum: &Drum) {
    let pitch = style.size * 1.5;
    let middle = window.centre();
    let y = middle.y + drum.rolled * pitch;
    canvas.clipped(window, |c| {
        c.text(pt(middle.x, y), style, &drum.now);
        c.text(pt(middle.x, y - pitch), style, &drum.next);
        c.text(pt(middle.x, y + pitch), style, &drum.before);
    });
}

/// Figures left of the drum, ending at `right`. They roll with it on the way to `next`
/// when that differs.
fn carried(
    canvas: &mut Canvas<'_>,
    window: Rect,
    right: f32,
    style: Text,
    [now, next]: [&str; 2],
    rolled: f32,
) {
    let y = window.centre().y;
    let style = style.right();
    if now == next {
        canvas.text(pt(right, y), style, now);
        return;
    }
    let pitch = style.size * 1.5;
    canvas.clipped(window, |c| {
        c.text(pt(right, y + rolled * pitch), style, now);
        c.text(pt(right, y + (rolled - 1.0) * pitch), style, next);
    });
}

/// `value` as figures, nothing when it is zero.
fn figures(value: f64) -> String {
    if value >= 1.0 {
        format!("{value:.0}")
    } else {
        String::new()
    }
}

/// A whole number whose last figure rolls: the part before it is lettered in `head`, the
/// last in `tail`.
pub(crate) fn units(canvas: &mut Canvas<'_>, head: Rect, tail: Rect, style: Text, value: f64) {
    let value = value.max(0.0);
    let whole = value.floor();
    let rolled = (value - whole) as f32;
    let tens = |of: f64| figures((of / 10.0).floor());
    let front = [tens(whole), tens(whole + 1.0)];
    let front = front.each_ref().map(String::as_str);
    carried(canvas, head, head.right(), style, front, rolled);
    let figure = |of: f64| format!("{:.0}", of.rem_euclid(10.0));
    let drum = Drum {
        now: figure(whole),
        next: figure(whole + 1.0),
        before: figure(whole - 1.0),
        rolled,
    };
    draw(canvas, tail, style, &drum);
}

/// An altitude whose last two figures roll in twenties. `large` letters the thousands,
/// `small` the rest.
pub(crate) fn altitude(
    canvas: &mut Canvas<'_>,
    head: Rect,
    tail: Rect,
    [large, small]: [Text; 2],
    feet: f64,
) {
    let size = feet.abs();
    let twenties = (size / 20.0).floor();
    let rolled = (size / 20.0 - twenties) as f32;
    let sign = if feet < 0.0 { "-" } else { "" };
    let thousands = |of: f64| format!("{sign}{}", figures((of / 50.0).floor()));
    let hundreds = |of: f64| {
        let hundreds = (of / 5.0).floor();
        if hundreds >= 1.0 {
            format!("{:.0}", hundreds.rem_euclid(10.0))
        } else {
            String::new()
        }
    };
    let last = [hundreds(twenties), hundreds(twenties + 1.0)];
    let last = last.each_ref().map(String::as_str);
    carried(canvas, head, head.right(), small, last, rolled);
    let figure_w = if twenties >= 4.0 {
        canvas.width(small, "0")
    } else {
        0.0
    };
    let front = [thousands(twenties), thousands(twenties + 1.0)];
    let front = front.each_ref().map(String::as_str);
    carried(canvas, head, head.right() - figure_w, large, front, rolled);
    let figure = |of: f64| format!("{:02.0}", (of * 20.0).rem_euclid(100.0));
    let drum = Drum {
        now: figure(twenties),
        next: figure(twenties + 1.0),
        before: if twenties > 0.0 {
            figure(twenties - 1.0)
        } else {
            figure(1.0)
        },
        rolled,
    };
    draw(canvas, tail, small, &drum);
}
