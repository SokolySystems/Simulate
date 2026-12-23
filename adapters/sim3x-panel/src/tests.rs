//! The panel's place in windows of every shape, and what is sent to other devices.

mod protocol;

use sim3x::face::FACE_PX;
use sim3x_avionics::demo::Flier;
use sim3x_avionics::earth::LatLon;

use crate::placement::{GlassSize, Placement, standard_margin_px};
use crate::{Published, Received, Survey};

fn place(window_px: [u32; 2], size: GlassSize) -> Placement {
    let mut placement = Placement::default();
    if size == GlassSize::Whole {
        placement.next_size();
    }
    placement.on(window_px, [standard_margin_px(window_px); 4])
}

#[test]
fn it_is_inside_the_window_and_keeps_its_shape() {
    for window_px in [[1_280, 720], [3_456, 2_234], [900, 1_400], [640, 480]] {
        for size in [GlassSize::Below, GlassSize::Whole] {
            let rect = place(window_px, size).face_rect();
            assert!(rect.x >= 0.0 && rect.x + rect.width <= 1.0, "{rect:?}");
            assert!(rect.y >= 0.0 && rect.y + rect.height <= 1.0, "{rect:?}");
            let [width, height] = window_px.map(|px| px as f32);
            let shape = rect.width * width / (rect.height * height);
            let whole = FACE_PX[0] as f32 / FACE_PX[1] as f32;
            assert!((shape - whole).abs() < 0.01, "{shape} of {whole}");
        }
    }
}

#[test]
fn a_pixel_of_the_window_finds_the_screen_below_it() {
    let window_px = [2_560, 1_600];
    let placement = place(window_px, GlassSize::Below);
    let rect = placement.screen_rect();
    let corner = [f64::from(rect.x) * 2_560.0, f64::from(rect.y) * 1_600.0];
    let at = placement.on_face(corner);
    let (x, y) = (sim3x::face::SCREEN.x, sim3x::face::SCREEN.y);
    assert!((at.x - x).abs() < 1.0 && (at.y - y).abs() < 1.0, "{at:?}");
}

/// Ground that rises to the north, and is unknown in the far west.
fn slope_ft(at: LatLon) -> Option<f64> {
    (at.lon_deg > -76.0).then_some((at.lat_deg - 38.0) * 1_000.0)
}

#[test]
fn a_survey_knows_the_ground_nearby_better_than_far_away() {
    let mut survey = Survey::default();
    let here = LatLon::new(39.0, -75.0);
    assert_eq!(survey.ground().height_ft(here), None);
    for _ in 0..3 * 8 {
        survey.go_on(here, slope_ft);
    }
    let error = |at: LatLon| {
        let known = survey.ground().height_ft(at).unwrap();
        (known - slope_ft(at).unwrap()).abs()
    };
    // A cell is an eighth of a mile wide nearby, and three miles far away.
    assert!(error(LatLon::new(39.05, -75.05)) <= 3.0);
    assert!(error(LatLon::new(41.0, -74.0)) <= 55.0);
    let unknown = LatLon::new(39.0, -77.0);
    assert_eq!(survey.ground().height_ft(unknown), None, "not sea level");
    assert_eq!(survey.ground().height_ft(LatLon::new(50.0, -75.0)), None);
}

#[test]
fn a_survey_follows_the_aircraft() {
    let mut survey = Survey::default();
    let (here, there) = (LatLon::new(39.0, -75.0), LatLon::new(39.5, -75.0));
    for at in [here, there] {
        for _ in 0..3 * 8 {
            survey.go_on(at, slope_ft);
        }
    }
    let near = there.moved(0.0, 5.0);
    let known = survey.ground().height_ft(near).unwrap();
    assert!((known - slope_ft(near).unwrap()).abs() <= 3.0);
}

#[test]
fn what_is_published_arrives_as_it_was() {
    let mut survey = Survey::default();
    for _ in 0..8 {
        survey.go_on(LatLon::new(39.0, -75.0), slope_ft);
    }
    let flier = Flier::touring();
    let sent = postcard::to_stdvec(&Published {
        suite: &flier.suite,
        ground: survey.ground(),
    })
    .unwrap();
    let received: Received = postcard::from_bytes(&sent).unwrap();
    assert_eq!(*received.suite, flier.suite);
    assert_eq!(&received.ground, survey.ground());
    assert!(sent.len() < 128 << 10, "{} bytes", sent.len());
}
