//! Widgets that paint themselves and register what pressing them does.

use crate::{Canvas, FaceId, Point, Rect, Rgba8, Text, Theme, pt};

/// Corner radius of a button.
const CORNER: f32 = 6.0;
/// Lines of a button's text are this many cap heights apart.
const LEADING: f32 = 1.55;

/// A touch region and what pressing it does.
#[derive(Debug, Clone, PartialEq)]
pub struct HitRegion<A> {
    /// Where, in the coordinates of the scene that registered it.
    pub rect: Rect,
    /// What pressing it does.
    pub action: A,
}

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonLook {
    /// The lettering.
    pub text: Text,
    /// The button is the selected one of its set.
    pub selected: bool,
    /// The button can be pressed.
    pub enabled: bool,
    /// The knob would act on this button: it wears the cursor's outline.
    pub focused: bool,
}

impl Default for ButtonLook {
    fn default() -> Self {
        Self {
            text: Text::new(FaceId::Bold, 13.0, Theme::WHITE),
            selected: false,
            enabled: true,
            focused: false,
        }
    }
}

impl ButtonLook {
    /// This look, lit as the selected one of its set when `selected`.
    #[must_use]
    pub const fn selected(self, selected: bool) -> Self {
        Self { selected, ..self }
    }

    /// This look, greyed and dead unless `enabled`.
    #[must_use]
    pub const fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    /// This look, wearing the knob's cursor when `focused`.
    #[must_use]
    pub const fn focused(self, focused: bool) -> Self {
        Self { focused, ..self }
    }

    /// This look at the cap height `size`.
    #[must_use]
    pub const fn sized(self, size: f32) -> Self {
        Self {
            text: self.text.sized(size),
            ..self
        }
    }

    /// This look lettered in `colour`.
    #[must_use]
    pub const fn coloured(self, colour: Rgba8) -> Self {
        Self {
            text: self.text.coloured(colour),
            ..self
        }
    }
}

/// How a scrolling list is laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListLook {
    /// Height of a row, pixels.
    pub row: f32,
    /// How far the list is scrolled, pixels.
    pub scroll: f32,
}

impl ListLook {
    /// The furthest a list of `rows` scrolls in `window`.
    #[must_use]
    pub fn limit(self, rows: usize, window: Rect) -> f32 {
        (rows as f32 * self.row - window.h).max(0.0)
    }
}

/// A canvas with the touch regions of what is drawn on it. `A` is what pressing does; it
/// may carry the whole request, so a page needs no table from button to request.
pub struct Ui<'c, 'b, A> {
    /// The canvas.
    pub canvas: &'c mut Canvas<'b>,
    hits: &'c mut Vec<HitRegion<A>>,
    pressed: Option<Point>,
}

impl<'c, 'b, A> Ui<'c, 'b, A> {
    /// Widgets on `canvas`, registering in `hits`. What is under `pressed` is lit.
    pub const fn new(
        canvas: &'c mut Canvas<'b>,
        hits: &'c mut Vec<HitRegion<A>>,
        pressed: Option<Point>,
    ) -> Self {
        Self {
            canvas,
            hits,
            pressed,
        }
    }

    /// Makes `rect` do `action` when pressed. Later regions lie on top of earlier ones.
    pub fn hit(&mut self, rect: Rect, action: A) {
        self.hits.push(HitRegion { rect, action });
    }

    /// Whether a finger is pressing inside `rect`.
    #[must_use]
    pub fn is_pressed(&self, rect: Rect) -> bool {
        self.pressed.is_some_and(|at| rect.contains(at))
    }

    /// A button's body, lit when selected or pressed.
    pub fn button_body(&mut self, rect: Rect, look: ButtonLook) {
        let lit = look.enabled && (look.selected || self.is_pressed(rect));
        let (top, bottom) = if lit {
            (Theme::LIT_TOP, Theme::LIT_BOTTOM)
        } else {
            (Theme::BUTTON_TOP, Theme::BUTTON_BOTTOM)
        };
        self.canvas.rounded(rect, CORNER, Some(bottom), None);
        // The shading stops short of the rounded corners.
        let inner = Rect::new(
            rect.x + 1.0,
            rect.y + CORNER / 2.0,
            rect.w - 2.0,
            rect.h - CORNER,
        );
        self.canvas.shade(inner, top, bottom);
        let edge = if look.focused {
            (3.0, Theme::CYAN)
        } else if look.enabled {
            (1.5, Theme::EDGE)
        } else {
            (1.5, Theme::RULE)
        };
        self.canvas.rounded(rect, CORNER, None, Some(edge));
    }

    /// A button lettered with the lines of `label`.
    pub fn button(&mut self, rect: Rect, label: &str, look: ButtonLook, action: A) {
        self.button_body(rect, look);
        let style = if look.enabled {
            look.text
        } else {
            look.text.coloured(Theme::DISABLED)
        };
        self.lines(rect.inset(4.0), label, style);
        if look.enabled {
            self.hit(rect, action);
        }
    }

    /// A button that shows a setting: its name above, its value in cyan below.
    pub fn setting(&mut self, rect: Rect, name: &str, value: &str, look: ButtonLook, action: A) {
        self.button_body(rect, look);
        let (upper, lower) = rect.inset(4.0).split_top((rect.h - 8.0) * 0.48);
        let named = if look.enabled {
            Theme::WHITE
        } else {
            Theme::DISABLED
        };
        let valued = if look.enabled {
            Theme::CYAN
        } else {
            Theme::DISABLED
        };
        let text = look.text;
        self.canvas
            .text_within(upper.centre(), text.coloured(named), upper.w, name);
        self.canvas
            .text_within(lower.centre(), text.coloured(valued), lower.w, value);
        if look.enabled {
            self.hit(rect, action);
        }
    }

    /// A button with a lamp bar beneath its name, green when `on`.
    pub fn toggle(&mut self, rect: Rect, name: &str, on: bool, look: ButtonLook, action: A) {
        self.button_body(rect, look);
        let (upper, lower) = rect.inset(4.0).split_bottom(10.0);
        let style = if look.enabled {
            look.text
        } else {
            look.text.coloured(Theme::DISABLED)
        };
        self.lines(upper, name, style);
        let lamp = Rect::centred(lower.centre(), (rect.w * 0.5).min(64.0), 5.0);
        let lit = if on { Theme::GREEN } else { Theme::RULE };
        self.canvas.fill(lamp, lit);
        if look.enabled {
            self.hit(rect, action);
        }
    }

    /// The lines of `label`, centred in `rect` and narrowed to fit it.
    pub fn lines(&mut self, rect: Rect, label: &str, style: Text) {
        let count = label.lines().count().max(1) as f32;
        let step = style.size * LEADING;
        let middle = rect.centre();
        let first = middle.y - step * (count - 1.0) / 2.0;
        for (index, line) in label.lines().enumerate() {
            let at = pt(middle.x, first + index as f32 * step);
            self.canvas.text_within(at, style, rect.w, line);
        }
    }

    /// A window: its body, its edge and its title bar. Returns what is inside. Touches
    /// that miss everything in it do `outside`.
    pub fn window(&mut self, rect: Rect, title: &str, outside: Option<A>) -> Rect {
        if let Some(action) = outside {
            self.hit(rect, action);
        }
        self.canvas
            .rounded(rect, CORNER, Some(Theme::WINDOW), Some((2.0, Theme::EDGE)));
        if title.is_empty() {
            return rect.inset(8.0);
        }
        let (bar, body) = rect.inset(2.0).split_top(30.0);
        self.canvas
            .shade(bar, Theme::BUTTON_TOP, Theme::BUTTON_BOTTOM);
        self.canvas.text_within(
            bar.centre(),
            Text::new(FaceId::Bold, 14.0, Theme::WHITE),
            bar.w - 16.0,
            title,
        );
        body.inset(6.0)
    }

    /// A scrolling list: draws the rows of `count` that show in `window` with `draw`,
    /// which is given each row's index and place, and a bar that shows where the list is.
    pub fn list(
        &mut self,
        window: Rect,
        look: ListLook,
        count: usize,
        mut draw: impl FnMut(&mut Ui<'_, '_, A>, usize, Rect),
    ) {
        let limit = look.limit(count, window);
        let scroll = look.scroll.clamp(0.0, limit);
        let bar = if limit > 0.0 { 8.0 } else { 0.0 };
        let first = (scroll / look.row).floor().max(0.0) as usize;
        let shown = (window.h / look.row).ceil() as usize + 1;
        let hits_before = self.hits.len();
        self.clip(window, |ui| {
            for index in (first..count).take(shown) {
                let y = window.y + index as f32 * look.row - scroll;
                // Nothing can be pressed of a row that is wholly out of sight.
                if y >= window.bottom() {
                    break;
                }
                draw(ui, index, Rect::new(window.x, y, window.w - bar, look.row));
            }
        });
        for region in self.hits.iter_mut().skip(hits_before) {
            region.rect = clipped_to(region.rect, window);
        }
        if limit > 0.0 {
            let whole = count as f32 * look.row;
            let track = Rect::new(window.right() - 5.0, window.y, 5.0, window.h);
            self.canvas.fill(track, Theme::RULE);
            let thumb = Rect::new(
                track.x,
                track.y + track.h * scroll / whole,
                track.w,
                track.h * window.h / whole,
            );
            self.canvas.fill(thumb, Theme::CYAN);
        }
    }

    /// Draws `inside` clipped to `window`.
    pub fn clip(&mut self, window: Rect, inside: impl FnOnce(&mut Ui<'_, '_, A>)) {
        let hits = &mut *self.hits;
        let pressed = self.pressed;
        self.canvas.clipped(window, |canvas| {
            inside(&mut Ui {
                canvas,
                hits,
                pressed,
            });
        });
    }
}

fn clipped_to(rect: Rect, window: Rect) -> Rect {
    let x = rect.x.max(window.x);
    let y = rect.y.max(window.y);
    Rect::new(
        x,
        y,
        (rect.right().min(window.right()) - x).max(0.0),
        (rect.bottom().min(window.bottom()) - y).max(0.0),
    )
}
