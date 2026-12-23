//! The card about the link: which simulator is shown, or how to find one.

use std::time::Duration;

use sim_glass::{
    ButtonLook, CanvasBuffers, FaceId, Faces, Gesture, HitRegion, Point, Rect, SHEETS, SceneSlot,
    Sheet, Text, Theme, TouchPhase, TouchTracker, Ui, UnitFrame, pt,
};
use sim_glass_view::UnitView;
use sim_render::{OverlayQuad, ViewportRect};

use crate::error::DisplayError;
use crate::session::Status;

/// The card's size before it is fitted to the window.
const CARD: [u32; 2] = [720, 400];
/// The size of the tab that opens it.
const TAB: [u32; 2] = [64, 64];
/// The part of the window's height the card takes at most.
const TALLEST: f32 = 0.62;
/// The part of the window's height the tab takes.
const TAB_TALL: f32 = 0.06;
/// The longest address that can be written.
const LONGEST: usize = 21;
/// The keys an address is written with, by rows.
const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", "DEL"];

/// What a button of the card asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Open,
    Close,
    Look,
    Demonstrate,
    Call(String),
    Write(&'static str),
}

/// A picture with a place in the window.
struct Card {
    size: [u32; 2],
    view: UnitView,
    /// Left and top edges, window pixels.
    at_px: [f32; 2],
    /// Window pixels for a pixel of the card.
    scale: f32,
    window_px: [f32; 2],
}

impl Card {
    fn place(
        &mut self,
        device: &wgpu::Device,
        at_px: [f32; 2],
        scale: f32,
        window_px: [f32; 2],
    ) -> Result<(), DisplayError> {
        self.at_px = at_px;
        self.scale = scale;
        self.window_px = window_px;
        let size = self
            .size
            .map(|px| (px as f32 * scale).round().max(1.0) as u32);
        Ok(self.view.resize(device, size)?)
    }

    fn within(&self, [x, y]: [f64; 2]) -> Option<Point> {
        let [left, top] = self.at_px;
        let at = pt(
            (x as f32 - left) / self.scale,
            (y as f32 - top) / self.scale,
        );
        self.whole().contains(at).then_some(at)
    }

    fn whole(&self) -> Rect {
        let [w, h] = self.size.map(|px| px as f32);
        Rect::new(0.0, 0.0, w, h)
    }

    fn quad(&self) -> OverlayQuad<'_> {
        let [w, h] = self.view.size().map(|px| px as f32);
        let [width, height] = self.window_px;
        let [x, y] = self.at_px;
        let rect = ViewportRect {
            x: x / width,
            y: y / height,
            width: w / width,
            height: h / height,
        };
        OverlayQuad::vector_overlay(rect, self.view.screen())
    }
}

/// The card, or the tab that opens it.
pub(crate) struct Notice {
    buffers: CanvasBuffers,
    card: Card,
    tab: Card,
    open: bool,
    written: String,
    hits: Vec<HitRegion<Ask>>,
    fingers: TouchTracker,
}

impl Notice {
    pub(crate) async fn new(device: &wgpu::Device, faces: Faces) -> Result<Self, DisplayError> {
        let card = |view, size| Card {
            size,
            view,
            at_px: [0.0; 2],
            scale: 1.0,
            window_px: [1.0; 2],
        };
        Ok(Self {
            buffers: CanvasBuffers::new(faces),
            card: card(UnitView::new(device, faces, CARD).await?, CARD),
            tab: card(UnitView::new(device, faces, TAB).await?, TAB),
            open: true,
            written: String::new(),
            hits: Vec::new(),
            fingers: TouchTracker::default(),
        })
    }

    pub(crate) const fn show(&mut self, open: bool) {
        self.open = open;
    }

    /// Writes a key's sign at the end of the address, or takes the last one away.
    pub(crate) fn write(&mut self, sign: &str) {
        if sign == "DEL" {
            self.written.pop();
        } else if self.written.len() < LONGEST {
            self.written.push_str(sign);
        }
    }

    /// Stands in the middle of a window, with the tab at its left edge clear of `margin`.
    pub(crate) fn stand_in(
        &mut self,
        device: &wgpu::Device,
        window_px: [u32; 2],
        margin: f32,
    ) -> Result<(), DisplayError> {
        let [width, height] = window_px.map(|px| px.max(1) as f32);
        let [w, h] = CARD.map(|px| px as f32);
        let scale = (height * TALLEST / h).min(width * 0.92 / w);
        let at = [(width - w * scale) / 2.0, (height - h * scale) / 2.0];
        self.card
            .place(device, at.map(f32::round), scale, [width, height])?;
        let scale = height * TAB_TALL / TAB[1] as f32;
        let at = [margin, (height - TAB[1] as f32 * scale) / 2.0];
        self.tab
            .place(device, at.map(f32::round), scale, [width, height])
    }

    /// Whether a pixel of the window is on what shows of it.
    pub(crate) fn covers(&self, at_px: [f64; 2]) -> bool {
        self.open || self.tab.within(at_px).is_some()
    }

    /// Takes a finger, and returns what it asks for.
    pub(crate) fn finger(
        &mut self,
        id: u32,
        phase: TouchPhase,
        at_px: [f64; 2],
        now: Duration,
    ) -> Option<Ask> {
        if !self.open {
            let up = phase == TouchPhase::Up && self.tab.within(at_px).is_some();
            return up.then_some(Ask::Open);
        }
        // A finger beside the card is as good as far away from its buttons.
        let at = self.card.within(at_px).unwrap_or(pt(-100.0, -100.0));
        let Some(Gesture::Tap(at)) = self.fingers.touch(id, phase, at, now) else {
            return None;
        };
        let hit = self.hits.iter().rev().find(|hit| hit.rect.contains(at));
        hit.map(|hit| hit.action.clone())
    }

    /// Draws what shows of it.
    pub(crate) fn draw(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        status: &Status,
    ) -> Result<(), DisplayError> {
        let pressed = self.fingers.pressing();
        self.hits.clear();
        let (hits, written) = (&mut self.hits, self.written.as_str());
        let shown = if self.open {
            &mut self.card
        } else {
            &mut self.tab
        };
        let whole = shown.whole();
        let open = self.open;
        let scene = self.buffers.scene(|canvas| {
            if open {
                card(&mut Ui::new(canvas, hits, pressed), whole, status, written);
            } else {
                tab(&mut Ui::new(canvas, hits, pressed), whole, status);
            }
        })?;
        let mut sheets: [Sheet; SHEETS] = Default::default();
        if let Some(lowest) = sheets.first_mut() {
            lowest.scenes.push(SceneSlot { rect: whole, scene });
        }
        let frame = UnitFrame {
            size: shown.size,
            brightness: 1.0,
            sheets,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("link card"),
        });
        shown
            .view
            .encode(device, queue, &mut encoder, &frame, &[])?;
        queue.submit([encoder.finish()]);
        Ok(())
    }

    pub(crate) fn quad(&self) -> OverlayQuad<'_> {
        if self.open {
            self.card.quad()
        } else {
            self.tab.quad()
        }
    }
}

const fn words(size: f32) -> Text {
    Text::new(FaceId::Regular, size, Theme::WHITE).left()
}

/// A light and a word: what is shown is live, a demonstration, or nothing.
fn tab(ui: &mut Ui<'_, '_, Ask>, whole: Rect, status: &Status) {
    let (light, word) = match status {
        Status::Linked { .. } => (Theme::GREEN, "LINK"),
        Status::Demonstration => (Theme::CYAN, "DEMO"),
        _ => (Theme::RED, "LINK"),
    };
    ui.button_body(whole.inset(2.0), ButtonLook::default());
    ui.canvas.disc(pt(whole.centre().x, 23.0), 7.0, light);
    let name = Text::new(FaceId::Bold, 14.0, Theme::WHITE);
    ui.canvas.text(pt(whole.centre().x, 46.0), name, word);
}

fn card(ui: &mut Ui<'_, '_, Ask>, whole: Rect, status: &Status, written: &str) {
    let inside = ui.window(whole.inset(3.0), "Simulator", None);
    let (left, right) = inside.split_left(350.0);
    for (line, text) in (0_u8..).zip(told(status)) {
        let size = if line == 0 { 16.0 } else { 12.0 };
        let y = left.y + 26.0 + f32::from(line) * 26.0;
        ui.canvas
            .text_within(pt(left.x + 14.0, y), words(size), left.w - 28.0, &text);
    }
    let live = matches!(status, Status::Linked { .. } | Status::Demonstration);
    let look = ButtonLook::default().sized(15.0);
    let button = |row: f32| Rect::new(left.x + 14.0, left.y + 150.0 + row * 62.0, 306.0, 52.0);
    ui.button(button(0.0), "Look for a Simulator", look, Ask::Look);
    ui.button(button(1.0), "Fly the Demonstration", look, Ask::Demonstrate);
    ui.button(
        button(2.0),
        "Back to the Display",
        look.enabled(live),
        Ask::Close,
    );
    address(ui, right.inset(10.0), written);
}

fn address(ui: &mut Ui<'_, '_, Ask>, area: Rect, written: &str) {
    let look = ButtonLook::default().sized(18.0);
    let (entry, below) = area.split_top(46.0);
    ui.canvas
        .rounded(entry, 5.0, Some(Theme::BLACK), Some((1.5, Theme::EDGE)));
    let (text, colour) = if written.is_empty() {
        ("Address of the simulator", Theme::DISABLED)
    } else {
        (written, Theme::CYAN)
    };
    let style = words(16.0).coloured(colour);
    let at = pt(entry.x + 12.0, entry.centre().y);
    ui.canvas.text_within(at, style, entry.w - 24.0, text);
    let (keys, call) = below.split_bottom(58.0);
    let keys = Rect::new(keys.x, keys.y + 10.0, keys.w, keys.h - 18.0);
    for (index, sign) in KEYS.into_iter().enumerate() {
        let cell = keys.cell([3, 4], [index % 3, index / 3], 8.0);
        ui.button(cell, sign, look, Ask::Write(sign));
    }
    let ready = look.enabled(!written.is_empty());
    ui.button(call, "Connect", ready, Ask::Call(written.to_owned()));
}

/// The lines about `status`, the first the most important.
fn told(status: &Status) -> Vec<String> {
    match status {
        Status::Looking => vec![
            "Looking for a simulator...".to_owned(),
            "It must be on the same network, flying an".to_owned(),
            "aircraft that has this panel.".to_owned(),
        ],
        Status::Calling(address) => vec![format!("Calling {address}...")],
        Status::Lost(address) => vec![
            "The simulator does not answer".to_owned(),
            format!("Calling {address} again."),
            "It may have changed to an aircraft without".to_owned(),
            "this panel.".to_owned(),
        ],
        Status::Linked { host, fetched } => {
            let mut lines = vec![format!("Showing {host}")];
            if fetched.complete {
                lines.push("Its navigation data is here.".to_owned());
            } else if fetched.of > 0 {
                let megabytes = |bytes: u64| bytes as f64 / 1e6;
                let (have, of) = (megabytes(fetched.bytes), megabytes(fetched.of));
                lines.push(format!("Navigation data: {have:.0} of {of:.0} MB"));
            }
            lines
        }
        Status::Demonstration => vec![
            "Flying the demonstration".to_owned(),
            "The country, its airports and its weather".to_owned(),
            "are made up.".to_owned(),
        ],
        Status::Idle(why) => vec![why.clone()],
    }
}
