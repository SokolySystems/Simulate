//! What a frame draws, read back out of its scenes in the screen's own pixels.

use indicate_instrument_scene::{Cmd, PaintMode, SceneCmds};
use sim_glass::{Point, Rect, Rgba8, UnitFrame, pt};

/// A chain of lines.
#[derive(Debug, Clone)]
pub(super) struct Line {
    pub(super) points: Vec<Point>,
    pub(super) width: f32,
    pub(super) colour: Rgba8,
}

/// Some lettering and the place it is anchored at.
#[derive(Debug, Clone)]
pub(super) struct Word {
    pub(super) text: String,
    pub(super) at: Point,
    pub(super) size: f32,
    pub(super) colour: Rgba8,
}

/// Something filled with a colour.
#[derive(Debug, Clone)]
pub(super) struct Fill {
    /// Its middle.
    pub(super) at: Point,
    /// What it covers.
    pub(super) over: Rect,
    pub(super) colour: Rgba8,
    /// How many corners it has; none for a disc.
    pub(super) corners: usize,
}

/// Everything a frame draws.
#[derive(Debug, Clone, Default)]
pub(super) struct Ink {
    pub(super) lines: Vec<Line>,
    pub(super) words: Vec<Word>,
    pub(super) fills: Vec<Fill>,
}

/// Where the coordinates and the paint of a scene are.
#[derive(Debug, Clone, Copy)]
struct Pen {
    origin: Point,
    turned: f32,
    stroke: Rgba8,
    fill: Rgba8,
    width: f32,
}

impl Pen {
    fn place(&self, [x, y]: [f32; 2]) -> Point {
        let (sin, cos) = self.turned.sin_cos();
        pt(
            self.origin.x + x * cos - y * sin,
            self.origin.y + x * sin + y * cos,
        )
    }

    fn line(&self, points: impl IntoIterator<Item = [f32; 2]>) -> Line {
        Line {
            points: points.into_iter().map(|p| self.place(p)).collect(),
            width: self.width,
            colour: self.stroke,
        }
    }
}

fn fills(mode: PaintMode) -> bool {
    mode != PaintMode::Stroke
}

impl Ink {
    /// The ink of every scene of `frame`.
    pub(super) fn of(frame: &UnitFrame) -> Self {
        let mut ink = Self::default();
        for sheet in &frame.sheets {
            for slot in &sheet.scenes {
                ink.read(&slot.scene);
            }
        }
        ink
    }

    fn read(&mut self, scene: &[u8]) {
        let mut pen = Pen {
            origin: pt(0.0, 0.0),
            turned: 0.0,
            stroke: Rgba8::rgb(0, 0, 0),
            fill: Rgba8::rgb(0, 0, 0),
            width: 0.0,
        };
        let mut saved = Vec::new();
        for command in SceneCmds::new(scene).unwrap() {
            match command.unwrap() {
                Cmd::Save => saved.push(pen),
                Cmd::Restore => pen = saved.pop().unwrap(),
                Cmd::Translate { x, y } => pen.origin = pen.place([x, y]),
                Cmd::Rotate { radians } => pen.turned += radians,
                Cmd::Stroke { color, width } => (pen.stroke, pen.width) = (color, width),
                Cmd::Line { x1, y1, x2, y2 } => {
                    self.lines.push(pen.line([[x1, y1], [x2, y2]]));
                }
                Cmd::Polyline { points } => self.lines.push(pen.line(points.iter())),
                Cmd::Text {
                    x, y, text, size, ..
                } => self.words.push(Word {
                    text: text.to_owned(),
                    at: pen.place([x, y]),
                    size,
                    colour: pen.fill,
                }),
                Cmd::FillColor { color } => pen.fill = color,
                Cmd::Polygon { mode, points } if fills(mode) => {
                    let edge: Vec<_> = points.iter().collect();
                    self.fill(&pen, &edge, edge.len());
                }
                Cmd::Rect { mode, x, y, w, h } if fills(mode) => {
                    let edge = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
                    self.fill(&pen, &edge, 4);
                }
                Cmd::Circle { mode, cx, cy, r } if fills(mode) => {
                    let edge = [[cx - r, cy], [cx, cy - r], [cx + r, cy], [cx, cy + r]];
                    self.fill(&pen, &edge, 0);
                }
                _ => {}
            }
        }
    }

    fn fill(&mut self, pen: &Pen, edge: &[[f32; 2]], corners: usize) {
        let edge: Vec<Point> = edge.iter().map(|p| pen.place(*p)).collect();
        let count = edge.len() as f32;
        let sum = edge
            .iter()
            .fold(pt(0.0, 0.0), |sum, p| pt(sum.x + p.x, sum.y + p.y));
        let [mut low, mut high] = [edge[0]; 2];
        for p in &edge {
            low = pt(low.x.min(p.x), low.y.min(p.y));
            high = pt(high.x.max(p.x), high.y.max(p.y));
        }
        self.fills.push(Fill {
            at: pt(sum.x / count, sum.y / count),
            over: Rect::new(low.x, low.y, high.x - low.x, high.y - low.y),
            colour: pen.fill,
            corners,
        });
    }

    /// Whether `text` is lettered in `rect`.
    pub(super) fn says(&self, rect: Rect, text: &str) -> bool {
        self.words_in(rect).any(|word| word.text == text)
    }

    /// The words in `rect`.
    pub(super) fn words_in(&self, rect: Rect) -> impl Iterator<Item = &Word> + '_ {
        self.words.iter().filter(move |word| rect.contains(word.at))
    }

    /// The lines of `colour`.
    pub(super) fn lines_of(&self, colour: Rgba8) -> impl Iterator<Item = &Line> + '_ {
        self.lines.iter().filter(move |line| line.colour == colour)
    }
}
