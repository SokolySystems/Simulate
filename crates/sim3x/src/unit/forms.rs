//! Rows of names, values and switches, and grids of buttons: what most windows are made
//! of.

use sim_glass::{Align, ButtonLook, ListLook, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::settings::DisplaySetup;

use super::act::{Act, Choices, Entry, ListId, Popup, Slider, Tabs};
use super::state::State;
use super::style::{bold, plain};

/// Height of a row.
pub(crate) const ROW: f32 = 48.0;
/// Gap between buttons.
pub(crate) const GAP: f32 = 6.0;

/// A row of a form.
#[derive(Debug, Clone)]
pub(crate) enum Row {
    /// A heading over the rows that follow.
    Heading(&'static str),
    /// A name and a value that pressing changes.
    Value(String, String, Act),
    /// A name and a switch.
    Switch(String, bool, Act),
    /// A name and a value that cannot be changed here.
    Fact(String, String),
    /// A button across the row.
    Button(String, Act),
    /// A name and buttons side by side, each lit or not.
    Buttons(String, Vec<(String, bool, Act)>),
    /// A name and a value between a button that lowers it and one that raises it. Pressing
    /// the value may do something too.
    Steps(&'static str, String, Box<[Act; 2]>, Option<Act>),
    /// A name and a slider that stands at this part of its track.
    Slider(&'static str, Slider, f32),
    /// A button across the row with a lamp that is green while something is on.
    Lamp(String, bool, Act),
}

impl Row {
    /// A value chosen from a list. `options` are its names and what choosing each does.
    pub(crate) fn choice(name: &str, chosen: usize, options: Vec<(String, Act)>) -> Self {
        let value = options
            .get(chosen)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let choices = Choices {
            title: name.to_owned(),
            options,
            chosen: Some(chosen),
        };
        Self::Value(
            name.to_owned(),
            value,
            Act::Open(Popup::Choices(Box::new(choices))),
        )
    }

    /// A value with a button on each side that makes it less or more.
    pub(crate) fn stepped(name: &'static str, value: String, acts: [Act; 2]) -> Self {
        Self::Steps(name, value, Box::new(acts), None)
    }

    /// A value typed on a keypad.
    pub(crate) fn typed(name: &str, value: String, entry: Entry) -> Self {
        Self::Value(name.to_owned(), value, Act::Enter(entry))
    }

    /// A button that asks `question` and does `act` when the answer is yes.
    pub(crate) fn sure(name: &str, question: &str, act: Act) -> Self {
        Self::Button(name.to_owned(), Act::Instead(Popup::asking(question, act)))
    }

    /// A switch.
    pub(crate) fn switch(name: &str, on: bool, act: Act) -> Self {
        Self::Switch(name.to_owned(), on, act)
    }
}

/// A scrolling list whose place the display remembers.
pub(crate) fn list(
    ui: &mut Ui<'_, '_, Act>,
    state: &State,
    (id, window, row): (ListId, Rect, f32),
    count: usize,
    draw: impl FnMut(&mut Ui<'_, '_, Act>, usize, Rect),
) {
    let look = ListLook {
        row,
        scroll: state.scroll(id),
    };
    let limit = look.limit(count, window).ceil() as u32;
    ui.hit(window, Act::Scroll(id, limit));
    ui.list(window, look, count, draw);
}

/// Draws `rows` in a scrolling form.
pub(crate) fn form(ui: &mut Ui<'_, '_, Act>, state: &State, id: ListId, area: Rect, rows: &[Row]) {
    list(ui, state, (id, area, ROW), rows.len(), |ui, index, cell| {
        if let Some(row) = rows.get(index) {
            draw_row(ui, cell.inset(2.0), row);
        }
    });
}

fn draw_row(ui: &mut Ui<'_, '_, Act>, cell: Rect, row: &Row) {
    let y = cell.centre().y;
    let name_at = pt(cell.x + 8.0, y);
    let value = Rect::new(cell.x + cell.w * 0.52, cell.y, cell.w * 0.48, cell.h);
    let look = ButtonLook::default().sized(12.0);
    let named = |ui: &mut Ui<'_, '_, Act>, name: &str, colour| {
        let style = bold(12.0, colour).left();
        ui.canvas.text_within(name_at, style, cell.w * 0.5, name);
    };
    match row {
        Row::Heading(name) => {
            named(ui, name, Theme::CYAN);
            let line = cell.bottom() - 4.0;
            ui.canvas
                .line(pt(cell.x, line), pt(cell.right(), line), 1.5, Theme::RULE);
        }
        Row::Value(name, shown, act) => {
            named(ui, name, Theme::WHITE);
            let look = look.coloured(Theme::CYAN);
            ui.button(value, shown, look, act.clone());
        }
        Row::Switch(name, on, act) => {
            named(ui, name, Theme::WHITE);
            let shown = if *on { "On" } else { "Off" };
            ui.toggle(value, shown, *on, look, act.clone());
        }
        Row::Fact(name, shown) => {
            named(ui, name, Theme::LABEL);
            let style = bold(12.0, Theme::WHITE);
            ui.canvas.text_within(value.centre(), style, value.w, shown);
        }
        Row::Button(name, act) => ui.button(cell, name, look, act.clone()),
        Row::Buttons(name, buttons) => {
            named(ui, name, Theme::WHITE);
            for (index, (name, lit, act)) in buttons.iter().enumerate() {
                let place = value.cell([buttons.len(), 1], [index, 0], 4.0);
                ui.button(place, name, look.selected(*lit), act.clone());
            }
        }
        Row::Steps(name, shown, acts, act) => {
            named(ui, name, Theme::WHITE);
            let [less, more] = &**acts;
            steps(ui, value, shown, [less, more], act.as_ref());
        }
        Row::Slider(name, slider, at) => {
            named(ui, name, Theme::WHITE);
            draw_slider(ui, value, *slider, *at);
        }
        Row::Lamp(name, on, act) => ui.toggle(cell, name, *on, look, act.clone()),
    }
}

/// A value between a button that lowers it and one that raises it.
pub(crate) fn steps(
    ui: &mut Ui<'_, '_, Act>,
    area: Rect,
    shown: &str,
    [less, more]: [&Act; 2],
    act: Option<&Act>,
) {
    let look = ButtonLook::default().sized(15.0);
    let side = (area.w * 0.24).min(52.0);
    let (minus, rest) = area.split_left(side);
    let (middle, plus) = rest.split_left(rest.w - side);
    ui.button(minus, "-", look, less.clone());
    ui.button(plus, "+", look, more.clone());
    let middle = Rect::new(middle.x + 2.0, middle.y, middle.w - 4.0, middle.h);
    let value = look.sized(12.0).coloured(Theme::CYAN);
    if let Some(act) = act {
        ui.button(middle, shown, value, act.clone());
    } else {
        let style = bold(12.0, Theme::CYAN);
        ui.canvas
            .text_within(middle.centre(), style, middle.w, shown);
    }
}

/// The part of a slider's place that its handle runs along.
fn track(place: Rect) -> Rect {
    Rect::new(place.x + 14.0, place.centre().y - 3.0, place.w - 84.0, 6.0)
}

fn draw_slider(ui: &mut Ui<'_, '_, Act>, place: Rect, slider: Slider, at: f32) {
    let track = track(place);
    let x = track.x + track.w * at.clamp(0.0, 1.0);
    ui.canvas.rounded(track, 3.0, Some(Theme::RULE), None);
    let filled = Rect::new(track.x, track.y, x - track.x, track.h);
    ui.canvas.fill(filled, Theme::CYAN);
    let handle = Rect::centred(pt(x, track.centre().y), 18.0, 30.0);
    let edge = Some((1.5, Theme::EDGE));
    ui.canvas
        .rounded(handle, 5.0, Some(Theme::BUTTON_TOP), edge);
    let shown = format!("{:.0}%", at * 100.0);
    let right = pt(place.right() - 4.0, track.centre().y);
    ui.canvas
        .text(right, bold(12.0, Theme::CYAN).right(), &shown);
    ui.hit(place, Act::Slide(slider));
}

/// What a finger at `x` on `slider`, which stands at `place`, sets.
pub(crate) fn slid(slider: Slider, place: Rect, x: f32, suite: &Suite) -> Command {
    let track = track(place);
    let part = ((x - track.x) / track.w).clamp(0.0, 1.0);
    let part = (part * 100.0).round() / 100.0;
    let settings = &suite.settings;
    match slider {
        Slider::Volume(level) => level.slid(place, x),
        Slider::Backlight => {
            let mut display = settings.display;
            display.backlight = part.max(DisplaySetup::DIMMEST);
            Command::Set(Setting::Display(display))
        }
        Slider::MessageVolume => {
            let mut sound = settings.sound;
            sound.messages = part;
            Command::Set(Setting::Sound(sound))
        }
    }
}

/// A frame with its title set into the top edge. Returns what lies inside it.
pub(crate) fn group(ui: &mut Ui<'_, '_, Act>, area: Rect, title: &str) -> Rect {
    let r = Rect::new(area.x, area.y + 8.0, area.w, area.h - 8.0);
    ui.canvas.rounded(r, 6.0, None, Some((1.5, Theme::EDGE)));
    let style = bold(11.0, Theme::WHITE);
    let wide = ui.canvas.width(style, title) + 14.0;
    let at = pt(r.centre().x, r.y);
    ui.canvas.fill(Rect::centred(at, wide, 14.0), Theme::PANEL);
    ui.canvas.text(at, style, title);
    r.inset(8.0)
}

/// A button of a grid.
#[derive(Debug, Clone)]
pub(crate) struct Tile {
    pub(crate) label: String,
    pub(crate) act: Act,
    pub(crate) look: ButtonLook,
    /// A lamp beneath the name, for a switch.
    pub(crate) lamp: Option<bool>,
    /// A value beneath the name.
    pub(crate) value: Option<String>,
}

impl Tile {
    pub(crate) fn new(label: &str, act: Act) -> Self {
        Self {
            label: label.to_owned(),
            act,
            look: ButtonLook::default().sized(12.0),
            lamp: None,
            value: None,
        }
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.look = self.look.enabled(enabled);
        self
    }

    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.look = self.look.selected(selected);
        self
    }

    pub(crate) const fn lamp(mut self, on: bool) -> Self {
        self.lamp = Some(on);
        self
    }

    pub(crate) fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub(crate) fn draw(self, ui: &mut Ui<'_, '_, Act>, cell: Rect) {
        match (self.value, self.lamp) {
            (Some(value), _) => ui.setting(cell, &self.label, &value, self.look, self.act),
            (None, Some(on)) => ui.toggle(cell, &self.label, on, self.look, self.act),
            (None, None) => ui.button(cell, &self.label, self.look, self.act),
        }
    }
}

/// Draws `tiles` in rows of `columns`, each `tall`.
pub(crate) fn grid(
    ui: &mut Ui<'_, '_, Act>,
    area: Rect,
    columns: usize,
    tall: f32,
    tiles: Vec<Tile>,
) {
    let wide = (area.w - GAP * (columns as f32 - 1.0)) / columns as f32;
    for (index, tile) in tiles.into_iter().enumerate() {
        let (column, row) = ((index % columns) as f32, (index / columns) as f32);
        let cell = Rect::new(
            area.x + column * (wide + GAP),
            area.y + row * (tall + GAP),
            wide,
            tall,
        );
        tile.draw(ui, cell);
    }
}

/// Draws a row of tabs and returns what lies beneath them.
pub(crate) fn tabs(
    ui: &mut Ui<'_, '_, Act>,
    state: &State,
    area: Rect,
    set: Tabs,
    names: &[&str],
) -> Rect {
    let (bar, body) = area.split_top(34.0);
    let chosen = state.tab(set).min(names.len().saturating_sub(1));
    for (index, name) in names.iter().enumerate() {
        let cell = bar.cell([names.len(), 1], [index, 0], 3.0);
        let lit = index == chosen;
        let (ground, letters) = if lit {
            (Theme::WINDOW, Theme::WHITE)
        } else {
            (Rgba8::rgb(46, 50, 54), Theme::LABEL)
        };
        let shape = [
            pt(cell.x, cell.bottom()),
            pt(cell.x + 6.0, cell.y + 2.0),
            pt(cell.right() - 6.0, cell.y + 2.0),
            pt(cell.right(), cell.bottom()),
        ];
        ui.canvas.polygon(&shape, ground);
        let edge = if lit { Theme::CYAN } else { Theme::EDGE };
        ui.canvas.path(&shape, if lit { 2.5 } else { 1.5 }, edge);
        if name.contains('\n') {
            ui.lines(cell, name, bold(9.5, letters));
        } else {
            ui.canvas
                .text_within(cell.centre(), bold(11.5, letters), cell.w - 12.0, name);
        }
        ui.hit(cell, Act::Tab(set, index));
    }
    ui.canvas.line(
        pt(bar.x, bar.bottom()),
        pt(bar.right(), bar.bottom()),
        1.5,
        Theme::EDGE,
    );
    Rect::new(body.x, body.y + 6.0, body.w, body.h - 6.0)
}

/// `text` broken into lines no wider than `width`.
pub(crate) fn wrapped(
    ui: &mut Ui<'_, '_, Act>,
    style: sim_glass::Text,
    width: f32,
    text: &str,
) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let longer = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if ui.canvas.width(style, &longer) <= width {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        lines.push(line);
    }
    lines
}

/// A line of text at the left of `cell` and one at its right.
pub(crate) fn facing(ui: &mut Ui<'_, '_, Act>, cell: Rect, left: &str, right: &str) {
    let y = cell.centre().y;
    let style = plain(12.0, Theme::LABEL);
    ui.canvas
        .text_within(pt(cell.x, y), style.left(), cell.w * 0.6, left);
    ui.canvas.runs(
        pt(cell.right(), y),
        Align::Right,
        &[(bold(12.5, Theme::WHITE), right)],
    );
}

/// A figure that ends at `right`, with its unit after it: one of two letters stands on
/// its side, the first over the second.
pub(crate) fn measured(
    ui: &mut Ui<'_, '_, Act>,
    right: Point,
    style: sim_glass::Text,
    (text, unit): (&str, &str),
) {
    let small = style.sized(style.size * 0.62);
    let mut letters = unit.chars();
    let (Some(first), Some(second), None) = (letters.next(), letters.next(), letters.next()) else {
        let runs = [(style, text), (small, unit)];
        ui.canvas.runs(right, Align::Right, &runs);
        return;
    };
    let wide = ui.canvas.width(small, "M");
    let middle = right.x - wide / 2.0;
    let apart = style.size * 0.32;
    for (letter, y) in [(first, right.y - apart), (second, right.y + apart)] {
        let letter = if first == '°' {
            letter
        } else {
            letter.to_ascii_lowercase()
        };
        let letter = letter.to_string();
        ui.canvas.text(pt(middle, y), small, &letter);
    }
    ui.canvas
        .text(pt(right.x - wide - 1.0, right.y), style.right(), text);
}

/// What a page or a list says when there is nothing to show.
pub(crate) fn nothing(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    ui.lines(area, words, bold(14.0, Theme::LABEL));
}
