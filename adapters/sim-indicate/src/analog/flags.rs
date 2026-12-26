//! Raised warning shutters on the conventional engine-bank installation.
//! Keep the original profile artwork on aircraft with other installations.

use std::sync::OnceLock;

use indicate_instrument_scene::{
    LayerId, PaintMode::Fill, Rgba8, SceneError, SceneWriter, validate_layers,
};

use super::{Drive, Plate};

const RED: Rgba8 = Rgba8::rgb(220, 29, 14);

impl Plate {
    /// Relief artwork for the early paired-gauge installation. Both shutters
    /// use the same signal and mounting as the corresponding shared plate.
    pub fn conventional_relief(&self) -> Option<&'static [u8]> {
        static TURN: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        static HDG: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        match self.drive {
            Drive::TurnFlag => TURN.get_or_init(|| draw(turn)).as_deref(),
            Drive::HeadingFlag => HDG.get_or_init(|| draw(heading)).as_deref(),
            _ => Some(self.scene()),
        }
    }
}

fn draw(paint: fn(&mut SceneWriter<'_>) -> Result<(), SceneError>) -> Option<Vec<u8>> {
    let mut bytes = vec![0; 2048];
    let mut writer = SceneWriter::new(&mut bytes).ok()?;
    writer.begin_layer(LayerId::Tapes).ok()?;
    paint(&mut writer).ok()?;
    writer.end_layer(LayerId::Tapes).ok()?;
    let used = writer.finish();
    bytes.truncate(used);
    validate_layers(&bytes).ok()?;
    Some(bytes)
}

fn turn(w: &mut SceneWriter<'_>) -> Result<(), SceneError> {
    // Supplement 15 p 4. Centre the square on the existing shutter.
    w.fill_color(RED)?;
    w.rect(Fill, 583.68, 284.16, 42.24, 42.24)
}

fn heading(w: &mut SceneWriter<'_>) -> Result<(), SceneError> {
    // Supplement 13 Fig 1, item 4. Raised strokes stay with the flag.
    w.fill_color(RED)?;
    w.rect(Fill, 222., 253., 102., 46.)?;
    w.stroke(Rgba8::rgb(244, 242, 221), 4.5)?;
    for [x, y, u, v] in [
        [233., 263., 233., 289.],
        [233., 276., 250., 276.],
        [250., 263., 250., 289.],
        [263., 263., 263., 289.],
        [263., 263., 275., 263.],
        [275., 263., 282., 270.],
        [282., 270., 282., 282.],
        [282., 282., 275., 289.],
        [275., 289., 263., 289.],
        [313., 263., 295., 263.],
        [295., 263., 295., 289.],
        [295., 289., 313., 289.],
        [313., 289., 313., 277.],
        [313., 277., 304., 277.],
    ] {
        w.line(x, y, u, v)?;
    }
    Ok(())
}
