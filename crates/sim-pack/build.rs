//! Compile-time zlib compression for embedded vehicle assets.

use std::error::Error;
use std::fs;
use std::io::{Write, stdout};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::ZlibEncoder;

fn compress_file(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
    writeln!(stdout(), "cargo:rerun-if-changed={}", src.display())?;
    let raw = fs::read(src)?;
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(raw.len() / 2), Compression::best());
    encoder.write_all(&raw)?;
    let compressed = encoder.finish()?;
    fs::write(dst, compressed)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").ok_or("no manifest")?);
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("no OUT_DIR")?);
    let lazy_hangar = std::env::var_os("CARGO_FEATURE_WEB_LAZY_HANGAR").is_some();
    let vehicles = manifest_dir.join("../../vehicles");

    let always_assets = [
        ("c172s/usd/c172.usdc", "c172.usdc.zlib"),
        ("c172s/usd/c172s_airframe.usda", "c172s_airframe.usda.zlib"),
        ("c172s/usd/c172s_detail.usdc", "c172s_detail.usdc.zlib"),
        ("c172s/usd/c172s_skin.usdc", "c172s_skin.usdc.zlib"),
        ("c172s/usd/n642sp.usda", "n642sp.usda.zlib"),
        ("c172s/usd/n642sp_livery.usda", "n642sp_livery.usda.zlib"),
        ("c172s/usd/n642sp_panel.usdc", "n642sp_panel.usdc.zlib"),
        ("c172s/usd/n172sp.usda", "n172sp.usda.zlib"),
        ("c172s/usd/n172sp_livery.usda", "n172sp_livery.usda.zlib"),
        ("c172s/usd/n172sp_panel.usdc", "n172sp_panel.usdc.zlib"),
        ("c172s/fdm/c172s.xml", "c172s.xml.zlib"),
        ("p38g/fdm/p38g.xml", "p38g.xml.zlib"),
    ];
    for (rel, out_name) in always_assets {
        compress_file(&vehicles.join(rel), &out_dir.join(out_name))?;
    }

    if !lazy_hangar {
        let offloaded_assets = [
            ("c172p/usd/c172p_airframe.usda", "c172p_airframe.usda.zlib"),
            ("c172p/usd/c172p_detail.usdc", "c172p_detail.usdc.zlib"),
            ("c172p/usd/d_ecjb.usda", "d_ecjb.usda.zlib"),
            ("c172p/usd/d_ecjb_livery.usda", "d_ecjb_livery.usda.zlib"),
            ("c172p/usd/n53295.usda", "n53295.usda.zlib"),
            ("c172p/usd/n53295_livery.usda", "n53295_livery.usda.zlib"),
            ("c172p/fdm/c172p.xml", "c172p.xml.zlib"),
            ("x500/assets/x500.usda", "x500.usda.zlib"),
            (
                "longitude/usd/longitude_airframe.usda",
                "longitude_airframe.usda.zlib",
            ),
            ("longitude/fdm/longitude.xml", "longitude.xml.zlib"),
        ];
        for (rel, out_name) in offloaded_assets {
            compress_file(&vehicles.join(rel), &out_dir.join(out_name))?;
        }
    }
    Ok(())
}
