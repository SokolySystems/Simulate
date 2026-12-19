use glam::{Vec2, Vec3};

use super::anchors::{Anchors, M_PER_IN};
use super::markings::{Art, Colour, Marking, Place};
use super::panel_lines;
use crate::mesh::{Inside, MeshBuilder};

#[test]
fn a_closed_loft_repeats_its_seam_column_with_metric_coordinates() {
    let ring = |y: f32| -> Vec<Vec3> {
        (0..12)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 12.0;
                Vec3::new(a.cos(), y, a.sin())
            })
            .collect()
    };
    let mut mesh = MeshBuilder::new();
    mesh.loft(&[ring(0.0), ring(-3.0)], false, Inside::Axis);
    let (vertices, indices) = mesh.into_buffers();
    assert_eq!(vertices.len(), 2 * 13);
    let first = vertices[0];
    let seam = vertices[12];
    assert_eq!(first.position, seam.position);
    assert_eq!(first.normal, seam.normal);
    // Girth of the twelve-sided ring and the loft's length, in metres.
    let girth = 12.0 * 2.0 * (std::f32::consts::PI / 12.0).sin();
    assert!((seam.uv[1] - girth).abs() < 1e-4, "{:?}", seam.uv);
    assert!((vertices[13].uv[0] - 3.0).abs() < 1e-4);
    // No triangle wraps from the last column back to the first.
    for t in indices.as_chunks::<3>().0 {
        let v: Vec<f32> = t.iter().map(|&i| vertices[i as usize].uv[1]).collect();
        let span =
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        assert!(span < girth * 0.5, "{v:?}");
    }
}

#[test]
fn traced_wing_joints_land_on_the_drawings_wing_stations() {
    // AN 01-75F-2 p.2: the outer-wing joint at WS 115 and the 36 in chord
    // callout at WS 289, where the rounded tip begins.
    let spanwise: Vec<f32> = panel_lines::WING
        .iter()
        .filter(|l| l.iter().all(|p| (p[0] - l[0][0]).abs() < 0.5) && l.len() == 2)
        .filter(|l| (l[0][1] - l[1][1]).abs() > 0.9)
        .map(|l| l[0][0].abs())
        .collect();
    for ws in [115.0, 289.0] {
        assert!(
            spanwise.iter().any(|w| (w - ws).abs() < 5.0),
            "{ws} in {spanwise:?}"
        );
    }
}

#[test]
fn articulated_aileron_and_tab_joints_are_not_also_painted() {
    let anchors = Anchors::measure(&crate::p38g_mesh_prims()).unwrap();
    let seams = super::seams::Seams::new(&anchors);
    let sample = |side: f32, ws: f32, chord: f32| {
        let x = side * ws * M_PER_IN;
        let (lead, trail) = anchors.wing_chord(x).unwrap();
        seams.relief(
            &anchors,
            "/P38g/Wing/AileronLeft",
            Vec3::new(x, lead + chord * (trail - lead), 0.0),
            Vec3::Z,
            0.004 / M_PER_IN,
        )
    };
    for side in [-1.0, 1.0] {
        // Samples on the original Watts outlines, measured in its registered
        // plan view rather than at a point on the actual model's mesh cuts.
        for (ws, chord) in [(182.3, 0.85), (218.25, 0.91685)] {
            let old_trace = sample(side, ws, chord);
            assert_eq!(old_trace.seam, 0.0);
            assert_eq!(old_trace.rivet, 0.0);
        }
        // The same correction must leave the genuine spanwise panel break.
        assert!(sample(side, 119.2, 0.16).seam > 0.0);
    }
}

#[test]
fn the_nose_number_reads_forward_from_starboard_and_aft_from_port() {
    let anchors = Anchors::measure(&crate::p38g_mesh_prims()).unwrap();
    let number = |side: f32| Marking {
        art: Art::Numerals {
            text: "147",
            height_in: 11.0,
            stroke: 0.15,
            colour: Colour::White,
        },
        place: Place::Nose {
            side,
            fs_in: 48.0,
            wl_in: 9.5,
        },
    };
    let centre_y = anchors.nose_y - 48.0 * M_PER_IN;
    let z = anchors.frl_z + 12.5 * M_PER_IN;
    let cover = |side: f32, dy_in: f32| {
        let p = Vec3::new(side * 0.5, centre_y + dy_in * M_PER_IN, z);
        number(side)
            .paint(
                &anchors,
                "/P38g/Gondola/UpperOlive",
                p,
                Vec3::X * side,
                0.05,
            )
            .map_or(0.0, |paint| paint.cover)
    };
    let offsets: Vec<f32> = (-120..=120).map(|i| i as f32 * 0.1).collect();
    let port: Vec<f32> = offsets.iter().map(|&d| cover(-1.0, d)).collect();
    let starboard: Vec<f32> = offsets.iter().map(|&d| cover(1.0, d)).collect();
    assert!(port.iter().sum::<f32>() > 5.0, "the number is painted");
    // Each side is the other seen in a mirror: the same glyph order read
    // from the other side runs the other way along the nose.
    let mirrored: Vec<f32> = starboard.iter().rev().copied().collect();
    let differ = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
    assert!(
        differ(&port, &mirrored) < 0.5,
        "{}",
        differ(&port, &mirrored)
    );
    assert!(
        differ(&port, &starboard) > 5.0,
        "starboard must not be port's copy"
    );
}

#[test]
fn victory_row_reads_two_rising_suns_then_the_ship() {
    use super::victories::{Ink, paint};
    // Row of two 1.5-wide flags and a 2.8-long ship, 0.4 apart, 3 in tall:
    // 6.6 heights wide, so it starts 3.3 heights left of centre.
    let h = 3.0;
    let at =
        |x_heights: f32, y_heights: f32| Vec2::new((x_heights - 3.3) * h, (y_heights - 0.5) * h);
    let ink = |x, y| paint(2, 1, h, at(x, y), 0.01).map(|(ink, _)| ink);
    for flag_centre in [0.75, 2.65] {
        assert_eq!(
            ink(flag_centre, 0.5),
            Some(Ink::Red),
            "disc at {flag_centre}"
        );
        assert_eq!(
            ink(flag_centre - 0.6, 0.15),
            Some(Ink::White),
            "field at {flag_centre}"
        );
    }
    assert_eq!(ink(5.0, 0.15), Some(Ink::White), "hull");
    assert_eq!(ink(5.0, 0.9), None, "sky above the hull");
}

#[test]
fn a_panel_is_bounded_by_the_breaks_round_it() {
    use super::panels::LineSet;
    // A 10 in square panel with a break dividing its right half.
    let square: &[&[[f32; 2]]] = &[
        &[[0.0, 0.0], [10.0, 0.0]],
        &[[10.0, 0.0], [10.0, 10.0]],
        &[[10.0, 10.0], [0.0, 10.0]],
        &[[0.0, 10.0], [0.0, 0.0]],
        &[[5.0, 0.0], [5.0, 10.0]],
    ];
    let set = LineSet::new(square, Vec2::splat(6.0));
    let bounds = |p: Vec2| [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|d| set.bound(p, d, 4));
    assert_eq!(
        bounds(Vec2::new(2.0, 3.0)),
        [Some(4), Some(3), Some(2), Some(0)]
    );
    assert_eq!(
        bounds(Vec2::new(7.0, 3.0)),
        [Some(1), Some(4), Some(2), Some(0)]
    );
    // Outside the panel the region is open on one side.
    assert_eq!(bounds(Vec2::new(12.0, 3.0))[0], None);
}

#[test]
fn a_missing_anchor_prim_is_an_error_not_a_guess() {
    let prims: Vec<_> = crate::p38g_mesh_prims()
        .into_iter()
        .filter(|p| !p.prim_path.contains("TurboBucketWheels"))
        .collect();
    let err = super::P38Skin::new(&prims).unwrap_err();
    assert!(err.to_string().contains("TurboBucketWheels"), "{err}");
    assert!(super::P38Skin::new(&crate::p38g_mesh_prims()).is_ok());
}

#[test]
fn marking_sites_follow_the_measured_airframe() {
    use crate::{MarkingKind, P38Skin};
    let prims = crate::p38g_mesh_prims();
    let anchors = Anchors::measure(&prims).unwrap();
    let sites = P38Skin::new(&prims).unwrap().marking_sites();
    assert_eq!(sites.len(), super::livery::MARKINGS.len());
    let find = |kind: MarkingKind, side: f32| {
        sites
            .iter()
            .find(|s| s.kind == kind && s.on_axis.x * side > 0.0)
            .unwrap_or_else(|| panic!("no {kind:?} on side {side}"))
    };
    // Upper port and lower starboard wing only.
    assert_eq!(find(MarkingKind::WingInsignia, -1.0).facing, Vec3::Z);
    assert_eq!(find(MarkingKind::WingInsignia, 1.0).facing, Vec3::NEG_Z);
    // The call number sits on each fin's outboard face at FS 425.
    for side in [-1.0_f32, 1.0] {
        let call = find(MarkingKind::CallNumber, side);
        assert_eq!(call.facing, Vec3::X * side);
        assert!((anchors.fs_in(call.on_axis.y) - 425.0).abs() < 0.01);
        let star = find(MarkingKind::BoomInsignia, side);
        let (_, trail) = anchors.wing_chord(anchors.boom_x + 0.6).unwrap();
        assert!(((trail - star.on_axis.y) / M_PER_IN - 24.0).abs() < 0.01);
    }
}

#[test]
fn measured_chord_follows_the_taper_between_loft_rows() {
    let anchors = Anchors::measure(&crate::p38g_mesh_prims()).unwrap();
    for side in [-1.0, 1.0] {
        for mm in [3510, 3799, 3801, 4502, 6756, 7900] {
            let x = side * mm as f32 * 0.001;
            let (lead, trail) = anchors.wing_chord(x).unwrap();
            let (expected_lead, expected_trail, ..) = crate::stations::wing_station(x);
            assert!((lead - expected_lead).abs() < 1e-5, "leading edge at {x}");
            assert!(
                (trail - expected_trail).abs() < 1e-5,
                "trailing edge at {x}"
            );
        }
    }
}

#[test]
fn wing_joint_rivets_repeat_in_inches_along_the_chord() {
    let anchors = Anchors::measure(&crate::p38g_mesh_prims()).unwrap();
    let seams = super::Seams::new(&anchors);
    for side in [-1.0, 1.0] {
        let x = side * 119.2 * M_PER_IN;
        let (lead, trail) = anchors.wing_chord(x).unwrap();
        let start = lead + 0.0013 * (lead - trail);
        let rivet = |inches: f32| {
            let p = Vec3::new(x + side * 0.4 * M_PER_IN, start - inches * M_PER_IN, 0.0);
            seams
                .relief(&anchors, "/P38g/Wing/UpperOlive", p, Vec3::Z, 0.05)
                .rivet
        };
        for i in 3..12 {
            assert!(rivet(i as f32 + 0.5) > 0.95);
            assert!(rivet(i as f32) < 0.01);
        }
    }
}

#[test]
fn sunlit_wing_star_keeps_detail_below_clipping() {
    use super::{MarkingKind, P38Skin, SkinQuery};
    let skin = P38Skin::new(&crate::p38g_mesh_prims()).unwrap();
    let star = skin
        .marking_sites()
        .into_iter()
        .find(|s| s.kind == MarkingKind::WingInsignia && s.facing == Vec3::Z)
        .unwrap();
    let sample = |offset: f32| {
        let x = star.on_axis.x + offset;
        let (lead, trail) = skin.anchors.wing_chord(x).unwrap();
        let fraction = (lead - star.on_axis.y) / (lead - trail);
        skin.sample(&SkinQuery {
            part: "/P38g/Wing/UpperOlive",
            position: crate::stations::wing_surface_point(x, fraction, true),
            normal: Vec3::Z,
            tangent: Vec3::X,
            bitangent: Vec3::Y,
            sky: 1.0,
            footprint_m: 0.004,
        })
    };
    for offset in [-0.08, 0.0, 0.08] {
        let white = sample(offset);
        assert!(white.albedo.min_element() > 0.65, "{white:?}");
        assert!(white.albedo.max_element() < 1.0, "{white:?}");
        assert_eq!(white.metallic, 0.0);
    }
    let blue = sample(0.35);
    assert!(blue.albedo.z > blue.albedo.x && blue.albedo.max_element() < 0.2);
}

#[test]
fn fin_digits_have_unpainted_gaps_on_both_sides() {
    use super::{MarkingKind, P38Skin, SkinQuery};
    let skin = P38Skin::new(&crate::p38g_mesh_prims()).unwrap();
    for site in skin
        .marking_sites()
        .into_iter()
        .filter(|s| s.kind == MarkingKind::CallNumber)
    {
        let mut runs = 0_u32;
        let mut painted = false;
        // Project the entire numeral onto its baseline. A single horizontal
        // scan can count two strokes of one digit as separate digits.
        for i in -150..=150 {
            let offset = i as f32 * 0.004;
            let p = site.on_axis + Vec3::Y * offset * site.facing.x;
            let yellow = (-42..=42).any(|row| {
                let sample = skin.sample(&SkinQuery {
                    part: "/P38g/Empennage/VerticalFins",
                    position: p + Vec3::Z * (row as f32 * 0.004),
                    normal: site.facing,
                    tangent: Vec3::Y,
                    bitangent: Vec3::Z,
                    sky: 1.0,
                    footprint_m: 0.004,
                });
                sample.albedo.x > 0.35
            });
            if yellow && !painted {
                runs = runs.wrapping_add(1_u32);
            }
            painted = yellow;
        }
        assert_eq!(runs, 5, "five separate digits on the fin");
    }
}

#[test]
fn flush_rivet_shoulders_catch_light_on_opposite_sides_of_the_head() {
    let anchors = Anchors::measure(&crate::p38g_mesh_prims()).unwrap();
    let seams = super::Seams::new(&anchors);
    for side in [-1.0, 1.0] {
        let x = side * 119.2 * M_PER_IN;
        let (lead, trail) = anchors.wing_chord(x).unwrap();
        let y = lead + 0.0013 * (lead - trail) - 5.5 * M_PER_IN;
        let slope = |dx: f32, dy: f32, footprint: f32| {
            let p = Vec3::new(x + (side * 0.4 + dx) * M_PER_IN, y + dy * M_PER_IN, 0.0);
            seams
                .relief(&anchors, "/P38g/Wing/UpperOlive", p, Vec3::Z, footprint)
                .gradient
        };
        for sign in [-1.0, 1.0] {
            assert!(slope(sign * 0.1, 0.0, 0.16).x * sign > 0.03);
            assert!(slope(0.0, sign * 0.1, 0.16).y * sign > 0.03);
        }
        assert!(slope(0.0, 0.0, 0.16).length() < 1e-4);
        assert!(slope(0.0, 0.1, 1.0).length() < 0.005);
    }
}
