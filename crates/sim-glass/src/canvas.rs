//! Drawing into an Indicate scene.
//!
//! A scene paints its six layers in a fixed order, each once. A panel draws one
//! instrument at a time, and an instrument reaches into several layers, so the canvas
//! keeps a buffer per layer and joins them when the panel is done. The first command a
//! layer refuses is kept and reported by [`Canvas::finish`]; drawing code has no error to
//! thread through, and a scene with a refused command is never returned.

mod reach;
mod shapes;
#[cfg(test)]
mod tests;
mod text;

pub use text::{Align, Text};

use indicate_instrument_scene::{
    LayerId, MAX_SCENE_BYTES, Rgba8, SCENE_FORMAT_VERSION, SceneError, SceneWriter,
};

use crate::{FaceId, Faces, GlassError, Point, Rect};

/// Layers of a scene.
const LAYERS: usize = 6;
/// The paint order.
const ORDER: [LayerId; LAYERS] = [
    LayerId::Background,
    LayerId::Attitude,
    LayerId::Tapes,
    LayerId::Guidance,
    LayerId::Annunciation,
    LayerId::Failure,
];
/// Bytes of a layer's opening or closing commands, with room to spare.
const ENVELOPE_BYTES: usize = 64;

/// The memory scenes are drawn in, kept between frames, with the faces they letter in.
#[derive(Debug, Clone)]
pub struct CanvasBuffers {
    faces: Faces,
    layers: [Vec<u8>; LAYERS],
}

impl CanvasBuffers {
    /// Memory for one scene at a time, lettered in `faces`.
    #[must_use]
    pub fn new(faces: Faces) -> Self {
        Self {
            faces,
            layers: std::array::from_fn(|_| vec![0; MAX_SCENE_BYTES]),
        }
    }

    /// The faces the scenes are lettered in.
    #[must_use]
    pub const fn faces(&self) -> &Faces {
        &self.faces
    }

    /// The scene `draw` paints. Drawing starts in the annunciation layer, where a page's
    /// controls belong. A command a layer refused fails the whole scene, so a panel is
    /// never shown with a part silently missing.
    pub fn scene(&mut self, draw: impl FnOnce(&mut Canvas<'_>)) -> Result<Vec<u8>, GlassError> {
        let mut canvas = Canvas {
            layers: self.layers.each_mut().map(|buffer| Layer {
                writer: SceneWriter::new(buffer),
                paint: Paint::default(),
                saved: Vec::new(),
            }),
            active: LayerId::Annunciation as usize,
            frames: Vec::new(),
            faces: &self.faces,
            refused: None,
        };
        draw(&mut canvas);
        let lengths = canvas.close()?;
        self.join(lengths)
    }

    fn join(&self, lengths: [usize; LAYERS]) -> Result<Vec<u8>, GlassError> {
        let mut scene = vec![SCENE_FORMAT_VERSION];
        for ((content, len), id) in self.layers.iter().zip(lengths).zip(ORDER) {
            // The first byte of each layer's buffer is the format version again.
            if len <= 1 {
                continue;
            }
            envelope(&mut scene, |w| w.begin_layer(id))?;
            scene.extend(content.iter().take(len).skip(1));
            envelope(&mut scene, |w| w.end_layer(id))?;
        }
        if scene.len() > MAX_SCENE_BYTES {
            return Err(GlassError::SceneTooLarge {
                bytes: scene.len(),
                limit: MAX_SCENE_BYTES,
            });
        }
        Ok(scene)
    }
}

/// The paint a layer's writer last set, so an unchanged one is not written again.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Paint {
    fill: Option<Rgba8>,
    stroke: Option<(Rgba8, f32)>,
    face: Option<FaceId>,
}

/// A change of the coordinates or of what can be drawn on, until it is left again.
#[derive(Debug, Clone, Copy)]
enum Frame {
    Clip(Rect),
    Place(Point, f32),
}

struct Layer<'b> {
    writer: Result<SceneWriter<'b>, SceneError>,
    paint: Paint,
    /// The paint each entered frame began with, outermost first.
    saved: Vec<Paint>,
}

impl Layer<'_> {
    fn enter(&mut self, frame: Frame) -> Result<(), SceneError> {
        self.saved.push(self.paint);
        let writer = self.writer.as_mut().map_err(|refused| *refused)?;
        writer.save()?;
        match frame {
            Frame::Clip(window) => writer.clip_rect(window.x, window.y, window.w, window.h),
            Frame::Place(at, 0.0) => writer.translate(at.x, at.y),
            Frame::Place(at, clockwise_rad) => {
                writer.translate(at.x, at.y)?;
                writer.rotate(clockwise_rad)
            }
        }
    }

    fn leave(&mut self) -> Result<(), SceneError> {
        self.paint = self.saved.pop().unwrap_or_default();
        self.writer
            .as_mut()
            .map_err(|refused| *refused)
            .and_then(SceneWriter::restore)
    }
}

/// One scene being drawn.
pub struct Canvas<'b> {
    layers: [Layer<'b>; LAYERS],
    active: usize,
    /// The frames being drawn in, outermost first. A layer enters them when something is
    /// first drawn on it there.
    frames: Vec<Frame>,
    faces: &'b Faces,
    refused: Option<GlassError>,
}

impl<'b> Canvas<'b> {
    /// The faces the scene is lettered in.
    #[must_use]
    pub const fn faces(&self) -> &'b Faces {
        self.faces
    }

    /// Sends what follows to `layer`.
    pub const fn layer(&mut self, layer: LayerId) {
        self.active = layer as usize;
    }

    /// The bytes each layer holds, or the first command one refused.
    fn close(self) -> Result<[usize; LAYERS], GlassError> {
        if let Some(refused) = self.refused {
            return Err(refused);
        }
        let mut lengths = [0; LAYERS];
        for (length, layer) in lengths.iter_mut().zip(self.layers) {
            *length = layer.writer?.finish();
        }
        Ok(lengths)
    }

    /// Keeps the first refusal.
    fn note(&mut self, outcome: Result<(), GlassError>) {
        if let Err(refused) = outcome
            && self.refused.is_none()
        {
            self.refused = Some(refused);
        }
    }

    /// Brings the active layer into the frames being drawn in.
    fn enter_frames(&mut self) {
        let Some(layer) = self.layers.get_mut(self.active) else {
            return;
        };
        let missing = self.frames.iter().skip(layer.saved.len());
        let outcome = missing.copied().try_for_each(|frame| layer.enter(frame));
        self.note(outcome.map_err(GlassError::from));
    }

    /// Runs `write` on the active layer.
    fn write(&mut self, write: impl FnOnce(&mut SceneWriter<'b>) -> Result<(), SceneError>) {
        self.enter_frames();
        let outcome = match self.layers.get_mut(self.active) {
            Some(Layer {
                writer: Ok(writer), ..
            }) => write(writer),
            Some(Layer {
                writer: Err(refused),
                ..
            }) => Err(*refused),
            None => Ok(()),
        };
        self.note(outcome.map_err(GlassError::from));
    }

    /// The active layer's paint, in the frame being drawn in.
    fn paint(&mut self) -> Option<&mut Paint> {
        self.enter_frames();
        self.layers
            .get_mut(self.active)
            .map(|layer| &mut layer.paint)
    }

    fn set_fill(&mut self, colour: Rgba8) {
        let changed = self
            .paint()
            .is_some_and(|paint| paint.fill.replace(colour) != Some(colour));
        if changed {
            self.write(|w| w.fill_color(colour));
        }
    }

    fn set_stroke(&mut self, colour: Rgba8, width: f32) {
        let changed = self
            .paint()
            .is_some_and(|paint| paint.stroke.replace((colour, width)) != Some((colour, width)));
        if changed {
            self.write(|w| w.stroke(colour, width));
        }
    }

    fn set_face(&mut self, face: FaceId) {
        let changed = self
            .paint()
            .is_some_and(|paint| paint.face.replace(face) != Some(face));
        if changed {
            self.write(|w| w.font(face.slot()));
        }
    }

    fn within(&mut self, frame: Frame, inside: impl FnOnce(&mut Self)) {
        let layer = self.active;
        self.frames.push(frame);
        inside(self);
        self.frames.pop();
        self.active = layer;
        let depth = self.frames.len();
        for index in 0..LAYERS {
            let Some(layer) = self.layers.get_mut(index) else {
                continue;
            };
            if layer.saved.len() > depth {
                let outcome = layer.leave();
                self.note(outcome.map_err(GlassError::from));
            }
        }
    }

    /// Draws `inside` clipped to `window`, on whatever layers it draws.
    pub fn clipped(&mut self, window: Rect, inside: impl FnOnce(&mut Self)) {
        self.within(Frame::Clip(window), inside);
    }

    /// Draws `inside` with its origin at `at` and turned `clockwise_rad`.
    pub fn placed(&mut self, at: Point, clockwise_rad: f32, inside: impl FnOnce(&mut Self)) {
        self.within(Frame::Place(at, clockwise_rad), inside);
    }
}

/// Appends the commands `write` makes to `scene`.
fn envelope(
    scene: &mut Vec<u8>,
    write: impl FnOnce(&mut SceneWriter<'_>) -> Result<(), SceneError>,
) -> Result<(), GlassError> {
    let mut buffer = [0_u8; ENVELOPE_BYTES];
    let mut writer = SceneWriter::new(&mut buffer)?;
    write(&mut writer)?;
    let len = writer.finish();
    scene.extend(buffer.iter().take(len).skip(1));
    Ok(())
}
