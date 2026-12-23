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

/// The coordinates of every shape of `scene`.
fn corners(scene: &[u8]) -> Vec<[f32; 2]> {
    let mut corners = Vec::new();
    for cmd in SceneCmds::new(scene).expect("the scene reads") {
        match cmd.expect("every command reads") {
            Cmd::Line { x1, y1, x2, y2 } => corners.extend([[x1, y1], [x2, y2]]),
            Cmd::Polyline { points } | Cmd::Polygon { points, .. } => corners.extend(points.iter()),
            _ => {}
        }
    }
    corners
}

#[test]
fn what_lies_far_outside_the_picture_is_cut_off_and_not_refused() {
    let far = 4.0e6;
    let scene = buffers()
        .scene(|c| {
            c.line(pt(-far, 100.0), pt(far, 100.0), 1.0, Theme::RED);
            c.path(
                &[pt(10.0, 0.0), pt(10.0, far), pt(20.0, far), pt(20.0, 0.0)],
                1.0,
                Theme::RED,
            );
            c.polygon(&[pt(-far, -far), pt(far, -far), pt(0.0, far)], Theme::RED);
            c.ring(pt(far, 0.0), far, 1.0, Theme::RED);
            c.disc(pt(0.0, 0.0), far, Theme::RED);
            c.line(pt(f32::NAN, 0.0), pt(1.0, 1.0), 1.0, Theme::RED);
            c.line(pt(far, far), pt(far, 2.0 * far), 1.0, Theme::RED);
        })
        .expect("nothing is refused");
    let corners = corners(&scene);
    let reach = reach::REACH + 1.0;
    assert!(
        corners.iter().flatten().all(|c| c.abs() <= reach),
        "{corners:?}"
    );
    assert!(corners.contains(&[-reach::REACH, 100.0]) && corners.contains(&[reach::REACH, 100.0]));
    assert!(corners.contains(&[10.0, 0.0]) && corners.contains(&[20.0, 0.0]));
}

#[test]
fn a_polygon_around_the_picture_still_covers_it() {
    let far = 4.0e6;
    let around = [pt(-far, -far), pt(far, -far), pt(far, far), pt(-far, far)];
    let cut = reach::polygon(&around);
    let area: f32 = cut
        .iter()
        .zip(cut.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f32>()
        / 2.0;
    assert!((area / (4.0 * reach::REACH * reach::REACH) - 1.0).abs() < 1e-3);
}
