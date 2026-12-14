//! Named planetary surface landmarks for Moon and Mars globes.

use super::{AeroChartStyle, ClassifiedNavFeature};
use crate::navdata::simwpt::NavPointKind;
use flightdeck_link::planet::{PlanetaryBodyId, PlanetaryReference};

/// Named landmarks for Moon and Mars when rendering non-Earth planetary globes.
#[must_use]
pub fn planetary_sites(planet: &PlanetaryReference) -> Vec<ClassifiedNavFeature> {
    let raw: &[(&str, &str, &str, f64, f64)] = match planet.id {
        PlanetaryBodyId::MoonIauSphere => &[
            (
                "APOLLO11",
                "Mare Tranquillitatis Statio",
                "MOON",
                0.6741,
                23.4730,
            ),
            ("TYCHO", "Tycho Central Peak", "MOON", -43.31, -11.36),
            ("SHACKLETON", "Shackleton South Rim", "MOON", -89.54, 0.0),
            (
                "COPERNICUS",
                "Copernicus Crater Floor",
                "MOON",
                9.62,
                -20.08,
            ),
        ],
        PlanetaryBodyId::MarsIauSpheroid => &[
            (
                "JEZERO",
                "Jezero Delta Octavia E. Butler",
                "MARS",
                18.4447,
                77.4508,
            ),
            ("OLYMPUS", "Olympus Mons Caldera", "MARS", 18.65, -133.80),
            ("GALE", "Gale Crater Aeolis Mons", "MARS", -5.40, 137.80),
            (
                "VALLES",
                "Valles Marineris Melas Chasma",
                "MARS",
                -10.30,
                -72.80,
            ),
        ],
        PlanetaryBodyId::EarthWgs84Egm96 | PlanetaryBodyId::EarthWgs84Ellipsoid => &[],
    };
    let _ = AeroChartStyle::Base;
    raw.iter()
        .map(|&(ident, name, region, lat, lon)| ClassifiedNavFeature {
            ident: ident.to_owned(),
            kind: NavPointKind::PlanetarySite,
            name: name.to_owned(),
            region: region.to_owned(),
            lat_deg: lat,
            lon_deg: lon,
            elev_ft: 0,
            symbol_id: "site_planetary".to_owned(),
            tag_label: ident.to_owned(),
            tag_palette: "site_planet",
            lighting_code: "",
            light_halo: false,
            map_aligned: false,
            towered: false,
            hard_surface: false,
            has_fuel: false,
            has_beacon: false,
            beacon_part_time: false,
            mag_var_deg: None,
            is_private: false,
            is_military: false,
            is_cnf: false,
            rwy_hdg_deg: None,
            longest_rwy_ft: 0,
            tier: 1,
            priority: 10,
            runways: Vec::new(),
            use_true_runway_pattern: false,
            beacon_north_lat_deg: None,
            rwy_tier: None,
            detail_symbol_id: None,
        })
        .collect()
}
