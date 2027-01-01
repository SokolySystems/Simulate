use std::path::Path;
use std::sync::Arc;

use super::BuiltinAirframe;
use crate::usd_aircraft::{cabin_light, occlusion};
use crate::usd_pass::AircraftLibrary;
use crate::{OwnshipVisualKind, UsdAircraftAsset, UsdMeshPart};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The airframes that ship an occlusion table, with the table's file name.
const BAKED: [(BuiltinAirframe, &str); 4] = [
    (BuiltinAirframe::C172, "c172.ao"),
    (BuiltinAirframe::N642sp, "n642sp.ao"),
    (BuiltinAirframe::N172sp, "n172sp.ao"),
    (BuiltinAirframe::DEcjb, "d_ecjb.ao"),
];

/// Share of vertices whose shipped occlusion may sit further than [`VALUE_TOLERANCE`]
/// from a bake on the machine running the test: a ray grazing a triangle's edge lands on
/// either side of it as the platform's `sin` and `cos` round.
const GRAZING_SHARE: f64 = 1e-3;
const VALUE_TOLERANCE: f32 = 1e-4;

#[test]
fn ownship_traffic_and_every_other_consumer_share_one_composition() {
    let traffic = UsdAircraftAsset::builtin(BuiltinAirframe::C172).unwrap();
    let mut scene = AircraftLibrary::new(Arc::clone(&traffic));
    scene.select_ownship(OwnshipVisualKind::C172).unwrap();
    let drawn = scene.active_ownship_asset().unwrap();
    // The structural fit, the hangar and a parked NPC ask for the same tail.
    let fitted = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    assert!(Arc::ptr_eq(&drawn, &fitted));

    let mut second_scene =
        AircraftLibrary::new(UsdAircraftAsset::builtin(BuiltinAirframe::C172).unwrap());
    second_scene
        .select_ownship(OwnshipVisualKind::C172)
        .unwrap();
    assert!(Arc::ptr_eq(
        &second_scene.active_ownship_asset().unwrap(),
        &drawn
    ));
    assert!(Arc::ptr_eq(
        &UsdAircraftAsset::builtin(BuiltinAirframe::C172).unwrap(),
        &traffic
    ));

    // Every test of this binary draws from the same process-wide copies, so the counts
    // also cover whatever the other tests asked for.
    assert_eq!(BuiltinAirframe::N642sp.compositions(), 1);
    assert_eq!(BuiltinAirframe::C172.compositions(), 1);
}

#[test]
fn a_copy_is_the_shared_airframe_part_for_part() {
    let shared = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    let copy = UsdAircraftAsset::embedded_n642sp().unwrap();
    assert_eq!(copy.parts().len(), shared.parts().len());
    for (a, b) in copy.parts().iter().zip(shared.parts()) {
        assert_eq!(a.prim_path, b.prim_path);
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.indices, b.indices);
    }
}

#[test]
fn a_shipped_occlusion_table_changes_nothing_but_stands_in_for_the_bake() -> TestResult {
    for (airframe, file) in BAKED {
        let baked_here = airframe.compose(None)?;
        let shipped = UsdAircraftAsset::builtin(airframe)?;
        // A missing or stale table silently triggers a fresh bake at load time.
        let table = airframe.baked_occlusion()?.ok_or("missing shipped table")?;
        assert!(
            occlusion::apply_baked(&mut shipped.parts().to_vec(), &table),
            "{file}"
        );
        assert_occlusion_matches(file, &baked_here, &shipped, true);
    }
    Ok(())
}

fn assert_occlusion_matches(
    file: &str,
    baked_here: &UsdAircraftAsset,
    shipped: &UsdAircraftAsset,
    check_tangents: bool,
) {
    assert_eq!(baked_here.parts().len(), shipped.parts().len(), "{file}");
    let (mut vertices, mut apart, mut worst) = (0_usize, 0_usize, 0.0_f32);
    for (here, ship) in baked_here.parts().iter().zip(shipped.parts()) {
        assert_eq!(here.prim_path, ship.prim_path);
        assert_eq!(here.role, ship.role);
        assert_eq!(here.material, ship.material);
        assert_eq!(here.double_sided, ship.double_sided);
        assert_eq!(here.rest_to_aircraft, ship.rest_to_aircraft);
        assert_eq!(here.indices, ship.indices);
        assert_eq!(here.vertices.len(), ship.vertices.len());
        for (a, b) in here.vertices.iter().zip(&ship.vertices) {
            assert_eq!((a.position, a.normal, a.uv), (b.position, b.normal, b.uv));
            if check_tangents {
                assert_eq!(a.tangent, b.tangent);
            }
            let gap = (a.occlusion - b.occlusion).abs();
            vertices += 1;
            apart += usize::from(gap > VALUE_TOLERANCE);
            worst = worst.max(gap);
        }
    }
    assert!(vertices > 1_000, "{file}: {vertices} vertices");
    assert!(
        (apart as f64) <= (vertices as f64) * GRAZING_SHARE,
        "{file}: {apart} of {vertices} vertices differ from a bake, worst {worst}; \
         regenerate the table if the airframe or the bake changed"
    );
    assert_eq!(baked_here.bounding_radius_m(), shipped.bounding_radius_m());
    assert_eq!(baked_here.lowest_point_z_m(), shipped.lowest_point_z_m());
}

#[test]
fn a_shipped_p38g_occlusion_table_matches_a_fresh_bake() {
    let baked_here = crate::usd_aircraft::procedural::p38g_unskinned(false).unwrap();
    let shipped = crate::usd_aircraft::procedural::p38g_unskinned(true).unwrap();
    assert_occlusion_matches("p38g.ao", &baked_here, &shipped, true);
}

#[test]
fn a_shipped_wp3d_occlusion_table_matches_a_fresh_bake() {
    let mut parts = crate::usd_aircraft::procedural::wp3d::faced_parts()
        .unwrap()
        .0;
    let advice = "run regenerate_wp3d_light_tables if the mesh or the bake changed";
    let table = include_bytes!("data/wp3d.ao");
    assert!(occlusion::apply_baked(&mut parts, table), "{advice}");
    // The parts of the other tail are not there to cast a shadow on this one.
    parts.retain(|part| sim_wp3d::Wp3dLivery::default().carries(&part.prim_path));
    // A whole bake of this airframe takes minutes on a build server.
    let checked = occlusion::spot_check(&parts, 97);
    assert!(checked.len() > 10_000, "{}", checked.len());
    let apart = checked
        .iter()
        .filter(|(shipped, fresh)| (shipped - fresh).abs() > VALUE_TOLERANCE)
        .count();
    assert!(
        (apart as f64) <= (checked.len() as f64) * GRAZING_SHARE,
        "{apart} of {} vertices differ; {advice}",
        checked.len()
    );
}

#[test]
fn the_shipped_wp3d_cabin_light_matches_a_fresh_trace() {
    let mut parts = crate::usd_aircraft::procedural::wp3d::faced_parts()
        .unwrap()
        .0;
    let table = include_bytes!("data/wp3d.light");
    assert!(cabin_light::apply(&mut parts, table));
    assert_cabin_light_matches("wp3d.light", &parts, 997);
}

#[test]
fn the_shipped_light_of_the_smaller_cabins_matches_a_fresh_trace() {
    for (airframe, file) in [
        (BuiltinAirframe::N642sp, "n642sp.light"),
        (BuiltinAirframe::N172sp, "n172sp.light"),
        (BuiltinAirframe::DEcjb, "d_ecjb.light"),
    ] {
        let shipped = UsdAircraftAsset::builtin(airframe).unwrap();
        assert_cabin_light_matches(file, shipped.parts(), 97);
    }
    let trainer = UsdAircraftAsset::embedded_c172s_n172sp().unwrap();
    assert_cabin_light_matches("n172sp.light", trainer.parts(), 97);
    let p38 = UsdAircraftAsset::p38g().unwrap();
    assert_cabin_light_matches("p38g.light", p38.parts(), 997);
}

#[test]
fn every_cessna_tail_carries_the_light_of_its_cabin() {
    for asset in [
        UsdAircraftAsset::embedded_n642sp().unwrap(),
        UsdAircraftAsset::embedded_c172s_n172sp().unwrap(),
        UsdAircraftAsset::embedded_c172p_d_ecjb().unwrap(),
        UsdAircraftAsset::embedded_c172p_n53295().unwrap(),
    ] {
        let cabin = asset
            .parts()
            .iter()
            .filter(|part| cabin_light::receives(part));
        let (mut traced, mut all) = (0_usize, 0_usize);
        for vertex in cabin.flat_map(|part| &part.vertices) {
            all += 1;
            traced += usize::from(vertex.window.to_bytes()[3] == 255);
        }
        // A tail's own placards have no counterpart to take their light from.
        assert!(all > 10_000 && traced * 50 >= all * 49, "{traced} of {all}");
    }
}

/// Compares the light `parts` carry with a fresh trace at one cabin vertex in `every`.
fn assert_cabin_light_matches(file: &str, parts: &[UsdMeshPart], every: usize) {
    let checked = cabin_light::bake::spot_check(parts, every);
    assert!(checked.len() > 500, "{file}: {}", checked.len());
    // The table is smoothed along each surface, so single vertices differ a little: judge
    // that by how far apart the light at unrelated places of the cabin is.
    let mean = |pairs: &mut dyn Iterator<Item = (f32, f32)>| {
        pairs.map(|(a, b)| (a - b).abs()).sum::<f32>() / checked.len() as f32
    };
    let apart = mean(&mut checked.iter().copied());
    let elsewhere = checked.iter().cycle().skip(checked.len() / 2);
    let unrelated = mean(&mut checked.iter().zip(elsewhere).map(|(a, b)| (a.0, b.1)));
    assert!(
        apart < 0.2 * unrelated,
        "{file}: mean difference {apart} against {unrelated} between unrelated places; \
         regenerate the light tables if the mesh or the trace changed"
    );
}

#[test]
#[ignore = "rewrites builtin/data/wp3d.{ao,light} after a change to the WP-3D's mesh"]
fn regenerate_wp3d_light_tables() {
    let mut parts = crate::usd_aircraft::procedural::wp3d::faced_parts()
        .unwrap()
        .0;
    // Each tail is baked without the other's parts. The shared ones keep the default tail's shade.
    for livery in [sim_wp3d::Wp3dLivery::N42rf, sim_wp3d::Wp3dLivery::N43rf] {
        let carried = |part: &UsdMeshPart| livery.carries(&part.prim_path);
        let mut own: Vec<_> = parts.iter().filter(|p| carried(p)).cloned().collect();
        occlusion::bake(&mut own);
        for (part, baked) in parts.iter_mut().filter(|p| carried(p)).zip(own) {
            *part = baked;
        }
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/usd_aircraft/builtin/data");
    let table = occlusion::baked_table_compact(&parts);
    std::fs::write(dir.join("wp3d.ao"), table).unwrap();
    let table = cabin_light::bake::table(&parts);
    std::fs::write(dir.join("wp3d.light"), table).unwrap();
}

#[test]
fn a_table_of_another_size_is_refused_and_the_airframe_baked() {
    let short = [0_u8; 8];
    let asset = BuiltinAirframe::C172.compose(Some(&short)).unwrap();
    let shipped = UsdAircraftAsset::builtin(BuiltinAirframe::C172).unwrap();
    let darkened = |asset: &UsdAircraftAsset| {
        asset
            .parts()
            .iter()
            .flat_map(|part| &part.vertices)
            .filter(|vertex| vertex.occlusion < 0.9)
            .count()
    };
    assert!(darkened(&asset) > 100);
    assert!(darkened(&asset).abs_diff(darkened(&shipped)) <= darkened(&shipped) / 100);
}

// A malformed nested USDA layer can leave a valid generic 172 and paint in the
// stage. Check both sides of the skin/detail boundary before shipping a bake.
fn check_skyhawk_layers(asset: &UsdAircraftAsset) {
    let (leaders, vertices) = cabin_light::receiver_counts(asset.parts());
    assert!(leaders <= 250_000, "{leaders} cabin light leaders");
    // The loader builds some 50,000 vertices of round dials into the N172SP's panel.
    assert!(vertices <= 340_000, "{vertices} raw cabin receivers");
    let samples = occlusion::sample_count(asset.parts());
    let triangles: usize = asset.parts().iter().map(|p| p.indices.len() / 3).sum();
    // The whole airframe with its photographed cabin; the four-engined models carry
    // well over a million. This only catches a mesh that grew by accident.
    assert!(samples <= 360_000, "{samples} baked positions");
    assert!(triangles <= 1_500_000, "{triangles} loaded triangles");
    for suffix in [
        "/Airframe/Rivets/Cone",
        "/Airframe/CabinGlass",
        "/Airframe/Doors/Oil/OilDoor",
        "/Airframe/TailCone",
        "/AileronLeft/Pressings",
        "/PropellerHub/Spinner",
        "/WheelLeft/Tire",
    ] {
        assert!(
            asset.parts().iter().any(|p| p.prim_path.ends_with(suffix)),
            "missing {suffix}"
        );
    }
    assert!(
        !asset
            .parts()
            .iter()
            .any(|p| p.prim_path.ends_with("/HighWingWhite"))
    );
}

#[test]
fn both_skyhawks_compose_the_generated_exterior() -> Result<(), Box<dyn std::error::Error>> {
    check_skyhawk_layers(&UsdAircraftAsset::embedded_n642sp()?);
    check_skyhawk_layers(&UsdAircraftAsset::embedded_c172s_n172sp()?);
    Ok(())
}

fn write_cabin_tables(airframe: BuiltinAirframe, stem: &str) -> TestResult {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/usd_aircraft/builtin/data");
    let asset = airframe.compose(None)?;
    if !matches!(airframe, BuiltinAirframe::DEcjb) {
        check_skyhawk_layers(&asset);
    }
    let table = occlusion::baked_table_compact(asset.parts());
    std::fs::write(dir.join(format!("{stem}.ao")), table)?;
    let table = if matches!(airframe, BuiltinAirframe::N642sp | BuiltinAirframe::N172sp) {
        let (table, gloss) = cabin_light::bake::tables(asset.parts());
        std::fs::write(dir.join(format!("{stem}.gloss")), gloss)?;
        table
    } else {
        cabin_light::bake::table(asset.parts())
    };
    std::fs::write(dir.join(format!("{stem}.light")), table)?;
    Ok(())
}

#[test]
#[ignore = "rewrites only the two 172S tails after a change to the panel or shared cabin"]
fn regenerate_172s_tables() -> TestResult {
    write_cabin_tables(BuiltinAirframe::N642sp, "n642sp")?;
    write_cabin_tables(BuiltinAirframe::N172sp, "n172sp")
}

#[test]
#[ignore = "rewrites builtin/data/*.{ao,light} of the C172S, C172P and P-38G"]
fn regenerate_light_tables() -> TestResult {
    regenerate_172s_tables()?;
    write_cabin_tables(BuiltinAirframe::DEcjb, "d_ecjb")?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/usd_aircraft/builtin/data");
    let p38 = crate::usd_aircraft::procedural::p38g_unskinned(false)?;
    let table = occlusion::baked_table_compact(p38.parts());
    std::fs::write(dir.join("p38g.ao"), table)?;
    let table = cabin_light::bake::table(p38.parts());
    std::fs::write(dir.join("p38g.light"), table)?;
    Ok(())
}
