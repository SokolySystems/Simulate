use indicate_instrument_scene::{Cmd, LayerId, SceneCmds, validate_layers};

use super::*;
use crate::{Theme, pt};

fn buffers() -> CanvasBuffers {
    CanvasBuffers::new(Faces::load().expect("the embedded faces read"))
}

#[test]
fn layers_drawn_out_of_order_join_in_paint_order() {
    let scene = buffers()
        .scene(|c| {
            c.layer(LayerId::Failure);
            c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::RED);
            c.layer(LayerId::Attitude);
            c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::SKY_LOW);
            c.layer(LayerId::Failure);
            c.line(pt(0.0, 0.0), pt(1.0, 1.0), 1.0, Theme::RED);
        })
        .expect("the scene fits");
    let report = validate_layers(&scene).expect("the envelope holds");
    assert!(report.contains(LayerId::Attitude) && report.contains(LayerId::Failure));
    assert!(!report.contains(LayerId::Tapes));
}

#[test]
fn a_restored_layer_sets_its_colour_again() {
    let scene = buffers()
        .scene(|c| {
            c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::RED);
            c.clipped(Rect::new(0.0, 0.0, 9.0, 9.0), |c| {
                c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::GREEN);
            });
            c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::GREEN);
        })
        .expect("the scene fits");
    let colours: Vec<Rgba8> = SceneCmds::new(&scene)
        .expect("the scene reads")
        .filter_map(|cmd| match cmd.expect("every command reads") {
            Cmd::FillColor { color } => Some(color),
            _ => None,
        })
        .collect();
    assert_eq!(colours, [Theme::RED, Theme::GREEN, Theme::GREEN]);
}

#[test]
fn a_character_no_face_has_is_lettered_as_a_question() {
    let scene = buffers()
        .scene(|c| {
            c.text(
                pt(0.0, 0.0),
                Text::new(FaceId::Bold, 12.0, Theme::WHITE),
                "A\u{2603}B",
            );
        })
        .expect("the scene fits");
    let lettered = SceneCmds::new(&scene)
        .expect("the scene reads")
        .filter_map(Result::ok)
        .find_map(|cmd| match cmd {
            Cmd::Text { text, .. } => Some(text.to_owned()),
            _ => None,
        });
    assert_eq!(lettered.as_deref(), Some("A?B"));
}

#[test]
fn a_refused_command_fails_the_scene() {
    let refused = buffers().scene(|c| {
        for _ in 0..MAX_SCENE_BYTES {
            c.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Theme::RED);
        }
    });
    assert!(matches!(refused, Err(GlassError::Scene(_))));
}

#[test]
fn every_character_a_page_may_use_is_in_the_page_faces() {
    let faces = Faces::load().expect("the embedded faces read");
    for ch in (' '..='~').chain(['°', '±', '²', '×']) {
        assert!(faces.has(FaceId::Bold, ch), "{ch:?}");
        assert!(faces.has(FaceId::Regular, ch), "{ch:?}");
    }
    for ch in ('0'..='9').chain('A'..='Z').chain('a'..='z') {
        assert!(faces.has(FaceId::Flight, ch), "{ch:?}");
    }
}
