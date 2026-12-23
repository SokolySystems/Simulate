use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};
use sim_glass::{ConformalView, Rect};
use sim_maplibre::RenderBody;

use super::{Picture, ahead, frame_of, gpu, maps, settle, world::World};

const RECT: Rect = Rect::new(0.0, 56.0, 562.0, 684.0);
/// Height of the plain the aircraft flies over, metres.
const PLAIN_M: f64 = 120.0;

/// The aircraft symbol away from the middle of the picture both ways.
fn view(height_msl_m: f64, [heading, pitch, bank]: [f64; 3]) -> ConformalView {
    ConformalView {
        lat_deg: 39.68,
        lon_deg: -75.61,
        height_msl_m,
        heading_true_deg: heading,
        pitch_deg: pitch,
        bank_deg: bank,
        pixels_per_degree: 14.6,
        boresight: [231.0, 243.0],
    }
}

/// Where the panel draws something in the direction `[north, east, down]`: turned into the
/// aircraft's axes one rotation at a time, and laid out about the aircraft symbol so that
/// a degree there is as long as the view says.
fn on_panel(view: &ConformalView, [north, east, down]: [f64; 3]) -> Option<[f64; 2]> {
    let turned = |[a, b]: [f64; 2], degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [a * cos + b * sin, b * cos - a * sin]
    };
    let [ahead, right] = turned([north, east], view.heading_true_deg);
    let [below, ahead] = turned([down, ahead], view.pitch_deg);
    let [right, below] = turned([right, below], view.bank_deg);
    let radian = view.pixels_per_degree * 180.0 / std::f64::consts::PI;
    let [x, y] = view.boresight;
    (ahead > 0.1).then(|| [x + radian * right / ahead, y + radian * below / ahead])
}

/// How green a pixel is over how blue: positive on land, negative in the sky.
fn land(picture: &Picture, [x, y]: [f64; 2]) -> Option<f64> {
    // Between the centres of four pixels.
    let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
    let inside = left >= 0.0
        && top >= 0.0
        && left + 1.0 < picture.width as f64
        && top + 1.0 < picture.height as f64;
    let at = |dx: f64, dy: f64| {
        let [_, g, b] = picture.at((left + dx) as usize, (top + dy) as usize);
        g - b
    };
    let (u, v) = (x - 0.5 - left, y - 0.5 - top);
    inside.then(|| {
        (1.0 - v) * ((1.0 - u) * at(0.0, 0.0) + u * at(1.0, 0.0))
            + v * ((1.0 - u) * at(0.0, 1.0) + u * at(1.0, 1.0))
    })
}

/// How far below `about` the land begins, along the aircraft's own down.
fn horizon_below(picture: &Picture, about: [f64; 2], bank_deg: f64) -> Option<f64> {
    let (sin, cos) = bank_deg.to_radians().sin_cos();
    let step = |n: i32| f64::from(n) / 10.0;
    let at = |down: f64| land(picture, [about[0] + down * sin, about[1] + down * cos]);
    (-250..250).find_map(|n| {
        let (above, below) = (at(step(n))?, at(step(n + 1))?);
        (above < 0.0 && below >= 0.0).then(|| step(n) + 0.05)
    })
}

/// The land ends where the sea's horizon lies for the height flown: below the level line by
/// the dip, at every pitch and bank.
#[test]
fn the_horizon_dips_as_far_as_the_height_says() {
    let gpu = gpu();
    let world = World {
        name: "flat",
        plain_m: PLAIN_M,
        no_vectors: true,
        ..World::default()
    };
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let mut points = 0;
    for (height, attitude) in [
        (457.2, [0.0, 0.0, 0.0]),
        (457.2, [305.0, -3.5, 0.0]),
        (457.2, [90.0, 7.0, 25.0]),
        (2500.0, [200.0, -5.0, -40.0]),
        (2500.0, [12.0, 4.0, 60.0]),
        (12_000.0, [140.0, 2.5, 10.0]),
    ] {
        let view = view(height, attitude);
        settle(&gpu, &mut maps, &frame_of(vec![ahead(RECT, view)]));
        let picture = Picture::of(&maps, "ahead", RECT);
        let radius = RenderBody::EARTH.radius_meters;
        let dip = ((radius + PLAIN_M) / (radius + height)).acos();
        let mut farthest = 0.0_f64;
        for degrees in -20..=20 {
            let bearing = (attitude[0] + f64::from(degrees)).to_radians();
            let edge = on_panel(
                &view,
                [
                    dip.cos() * bearing.cos(),
                    dip.cos() * bearing.sin(),
                    dip.sin(),
                ],
            );
            let Some(below) = edge.and_then(|edge| horizon_below(&picture, edge, attitude[2]))
            else {
                continue;
            };
            points += 1;
            farthest = farthest.max(below.abs());
        }
        tracing::info!(
            "{height} m, {attitude:?}: dip {:.2} deg, {farthest:.2} px",
            dip.to_degrees()
        );
        assert!(
            farthest <= 1.5,
            "{height} m, {attitude:?}: {farthest:.2} px"
        );
    }
    assert!(
        points > 120,
        "only {points} points of the horizon were seen"
    );
}

/// Something on the ground is drawn where the panel would mark it.
#[test]
fn the_ground_lies_where_the_panel_marks_it() {
    let gpu = gpu();
    let eye_m = 600.0;
    let attitudes = [[305.0, -6.0, 0.0], [20.0, -4.0, 15.0], [95.0, -5.0, -30.0]];
    for (index, attitude) in attitudes.into_iter().enumerate() {
        let view = view(eye_m, attitude);
        let eye = Geodetic::from_degrees(view.lat_deg, view.lon_deg, eye_m);
        // Bearings off the nose, degrees, and distances north and east of the aircraft.
        let ponds: Vec<[f64; 2]> = [(-9.0, 3500.0), (0.0, 2600.0), (8.0, 4300.0), (13.0, 3000.0)]
            .into_iter()
            .map(|(off, metres): (f64, f64)| {
                let bearing = (attitude[0] + off).to_radians();
                [
                    view.lat_deg + metres * bearing.cos() / 111_030.0,
                    view.lon_deg + metres * bearing.sin() / 85_800.0,
                ]
            })
            .collect();
        let world = World {
            name: ["p0", "p1", "p2"][index],
            plain_m: PLAIN_M,
            zoom: 14.3,
            ponds: ponds.clone(),
            ..World::default()
        };
        let mut maps = maps(&gpu, world.loader(), world.sources());
        settle(&gpu, &mut maps, &frame_of(vec![ahead(RECT, view)]));
        let picture = Picture::of(&maps, "ahead", RECT);
        let mut seen = 0;
        for pond in ponds {
            let place = geodetic_to_ecef(&Geodetic::from_degrees(pond[0], pond[1], PLAIN_M));
            let toward =
                LocalFrame::at(&eye).ned_to_ecef().transpose() * (place - geodetic_to_ecef(&eye));
            let about = on_panel(&view, toward.to_array()).expect("ahead");
            let Some(found) =
                picture.centre_of(about, 24.0, |[_, g, b]| ((b - g) / 40.0).clamp(0.0, 1.0))
            else {
                continue;
            };
            seen += 1;
            let error = (found[0] - about[0]).hypot(found[1] - about[1]);
            tracing::info!("{attitude:?} {about:.1?}: {error:.2} px");
            assert!(error <= 1.5, "{attitude:?} {about:?}: {error:.2} px");
        }
        assert!(seen >= 3, "{attitude:?}: only {seen} ponds were seen");
    }
}
