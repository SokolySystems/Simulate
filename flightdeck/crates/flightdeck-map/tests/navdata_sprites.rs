//! Integration tests for SDF aeronautical vector sprite rasterization.

use flightdeck_map::{RenderedAeroSprite, render_aero_sprite_rgba};

fn pixel_at(img: &RenderedAeroSprite, x: u32, y: u32) -> [u8; 4] {
    let off = usize::try_from((y * img.width + x) * 4).unwrap_or(0);
    [
        img.rgba.get(off).copied().unwrap_or(0),
        img.rgba.get(off + 1).copied().unwrap_or(0),
        img.rgba.get(off + 2).copied().unwrap_or(0),
        img.rgba.get(off + 3).copied().unwrap_or(0),
    ]
}

fn all_sprite_bases() -> &'static [&'static str] {
    &[
        "apt_xl_b_f_b_r030_x090",
        "apt_xl_b_f_b_r000",
        "apt_h_b_f_r000",
        "apt_h_m_f_b_r060",
        "apt_h_m_r030",
        "apt_s_m_f",
        "apt_s_m",
        "apt_r_m",
        "apt_heli_m",
        "apt_sea_c",
        "apt_mil_b",
        "apt_ov_b_f",
        "apt_ov_b",
        "apt_ov_m_f",
        "apt_ov_m",
        "apt_ov_mil",
        "apt_beacon_b",
        "apt_beacon_m",
        "apt_beacon_c",
        "nav_vor",
        "nav_vordme",
        "nav_vortac",
        "nav_tacan",
        "nav_dme",
        "nav_ndb",
        "nav_ndb_ifr",
        "nav_ndb_dme",
        "nav_ndb_dme_ifr",
        "nav_mag_rose",
        "fix_rp_compulsory",
        "fix_rp_open",
        "fix_wp_compulsory",
        "fix_wp_open",
        "fix_wp_flyover_compulsory",
        "fix_wp_flyover_open",
        "fix_vfr_wp",
        "fix_vfr_flag",
        "fix_cnf",
        "site_planetary",
    ]
}

fn dump_sprites_if_requested(specs: &[&str]) -> Result<(), String> {
    let Ok(dump_dir) = std::env::var("SIM_SPRITE_DUMP_DIR") else {
        return Ok(());
    };
    let root = std::path::Path::new(&dump_dir);
    std::fs::create_dir_all(root).map_err(|e| format!("mkdir failed: {e}"))?;
    for base in specs {
        for suffix in ["", "_lh"] {
            let spec = format!("{base}{suffix}");
            if let Some(img) = render_aero_sprite_rgba(&spec, 3.0) {
                let mut blob = format!("{} {}\n", img.width, img.height).into_bytes();
                blob.extend_from_slice(&img.rgba);
                std::fs::write(root.join(format!("{spec}.rgba3")), blob)
                    .map_err(|e| format!("write failed: {e}"))?;
            }
        }
    }
    Ok(())
}

#[test]
fn aero_sprites_honor_corners_and_halos() -> Result<(), String> {
    let specs = all_sprite_bases();
    for base in specs {
        for suffix in ["", "_lh"] {
            let spec = format!("{base}{suffix}");
            let img = render_aero_sprite_rgba(&spec, 2.0)
                .ok_or_else(|| format!("missing sprite {spec}"))?;
            let (w, h) = (img.width, img.height);
            for (cx, cy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                assert_eq!(
                    pixel_at(&img, cx, cy)[3],
                    0,
                    "corner ({cx},{cy}) must be transparent on {spec}"
                );
            }
            let peak = img
                .rgba
                .iter()
                .skip(3)
                .step_by(4)
                .copied()
                .max()
                .unwrap_or(0);
            assert!(peak >= 200, "low peak alpha for {spec}: {peak}");
        }
    }

    // Zero white halo on light-chart sprites (`_lh`): exterior pixels stay transparent (alpha == 0).
    let vor_lh = render_aero_sprite_rgba("nav_vor_lh", 2.0).ok_or("missing nav_vor_lh")?;
    assert_eq!(
        pixel_at(&vor_lh, vor_lh.width / 2, vor_lh.height / 2 - 20)[3],
        0
    );
    let soft_lh = render_aero_sprite_rgba("apt_s_m_lh", 2.0).ok_or("missing apt_s_m_lh")?;
    assert_eq!(
        pixel_at(&soft_lh, soft_lh.width / 2, soft_lh.height / 2)[3],
        0
    );
    assert_eq!(
        pixel_at(&soft_lh, soft_lh.width / 2 + 23, soft_lh.height / 2)[3],
        0
    );
    let mag_rose = render_aero_sprite_rgba("nav_mag_rose", 2.0).ok_or("missing nav_mag_rose")?;
    assert!(pixel_at(&mag_rose, mag_rose.width / 2, mag_rose.height / 2 - 40)[3] >= 180);

    dump_sprites_if_requested(specs)
}

fn assert_overview_and_beacon_sprites() -> Result<(), String> {
    for ov_spec in ["apt_ov_b", "apt_ov_m_f", "apt_ov_mil"] {
        let ov =
            render_aero_sprite_rgba(ov_spec, 2.0).ok_or_else(|| format!("missing {ov_spec}"))?;
        assert!(pixel_at(&ov, ov.width / 2, ov.height / 2)[3] < 15);
        assert!(pixel_at(&ov, ov.width / 2 + 11, ov.height / 2)[3] >= 180);
    }

    let bcn = render_aero_sprite_rgba("apt_beacon_b", 2.0).ok_or("missing apt_beacon_b")?;
    assert!(pixel_at(&bcn, bcn.width / 2, bcn.height / 2)[3] < 20);
    assert!(pixel_at(&bcn, bcn.width / 2, bcn.height / 2 - 12)[3] >= 180);

    for beacon_spec in ["apt_h_m_f_b_r060", "apt_xl_b_f_b_r030_x090"] {
        let img = render_aero_sprite_rgba(beacon_spec, 2.0).ok_or("missing beacon sprite")?;
        let cx = img.width / 2;
        let star_y = (img.height as f32 * 0.5 - 14.8 * 2.0).round() as u32;
        assert!(pixel_at(&img, cx, star_y)[3] < 40);
        assert!(pixel_at(&img, cx, star_y.saturating_sub(5))[3] >= 180);
        assert_eq!(pixel_at(&img, cx - 16, star_y)[3], 0);
        assert_eq!(pixel_at(&img, cx + 16, star_y)[3], 0);
    }
    Ok(())
}

#[test]
fn aero_sprites_render_hollow_airports_and_beacon_star() -> Result<(), String> {
    let hollow = render_aero_sprite_rgba("apt_s_m_f", 2.0).ok_or("missing apt_s_m_f")?;
    assert_eq!(pixel_at(&hollow, hollow.width / 2, hollow.height / 2)[3], 0);
    let ring_px = pixel_at(&hollow, hollow.width / 2 + 14, hollow.height / 2);
    assert!(
        ring_px[3] >= 200 && ring_px[0] > ring_px[1] && ring_px[2] > ring_px[1],
        "bad soft ring {ring_px:?}"
    );

    let hard_blue =
        render_aero_sprite_rgba("apt_h_b_f_r000", 2.0).ok_or("missing apt_h_b_f_r000")?;
    let rwy_fill = pixel_at(&hard_blue, hard_blue.width / 2, hard_blue.height / 2);
    assert!(rwy_fill[3] >= 240 && rwy_fill[0] >= 235 && rwy_fill[1] >= 235 && rwy_fill[2] >= 235);
    let disc_body = pixel_at(&hard_blue, hard_blue.width / 2 + 9, hard_blue.height / 2);
    assert!(disc_body[3] >= 220 && disc_body[2] > disc_body[0].saturating_add(80));

    let ext_blue = render_aero_sprite_rgba("apt_xl_b_f_b_r030_x090", 2.0)
        .ok_or("missing apt_xl_b_f_b_r030_x090")?;
    let ext_center = pixel_at(&ext_blue, ext_blue.width / 2, ext_blue.height / 2);
    assert!(
        ext_center[3] >= 240
            && ext_center[0] >= 235
            && ext_center[1] >= 235
            && ext_center[2] >= 235
    );

    // Thin dark exterior perimeter stroke on circular airport icons (`r_outer + ~0.4 pt`).
    let ov_b = render_aero_sprite_rgba("apt_ov_b", 2.0).ok_or("missing apt_ov_b")?;
    let ov_edge = pixel_at(&ov_b, ov_b.width / 2 + 13, ov_b.height / 2);
    assert!(ov_edge[3] >= 120 && ov_edge[2] < 40, "expected thin dark outline on apt_ov_b, got {ov_edge:?}");

    assert_overview_and_beacon_sprites()
}

#[test]
fn iac_waypoint_sprites_render_hollow_open_stars_and_flyover_rings() -> Result<(), String> {
    let wp_comp =
        render_aero_sprite_rgba("fix_wp_compulsory", 2.0).ok_or("missing fix_wp_compulsory")?;
    assert!(pixel_at(&wp_comp, wp_comp.width / 2, wp_comp.height / 2)[3] >= 240);
    assert!(pixel_at(&wp_comp, wp_comp.width / 2 + 11, wp_comp.height / 2)[3] >= 200);

    let wp_open = render_aero_sprite_rgba("fix_wp_open", 2.0).ok_or("missing fix_wp_open")?;
    assert_eq!(
        pixel_at(&wp_open, wp_open.width / 2, wp_open.height / 2)[3],
        0
    );
    assert!(pixel_at(&wp_open, wp_open.width / 2 + 11, wp_open.height / 2)[3] >= 200);
    assert!(pixel_at(&wp_open, wp_open.width / 2, wp_open.height / 2 - 11)[3] >= 200);

    let wp_fo =
        render_aero_sprite_rgba("fix_wp_flyover_open", 2.0).ok_or("missing fix_wp_flyover_open")?;
    assert_eq!(pixel_at(&wp_fo, wp_fo.width / 2, wp_fo.height / 2)[3], 0);
    assert!(pixel_at(&wp_fo, wp_fo.width / 2 + 20, wp_fo.height / 2)[3] >= 180);
    Ok(())
}
