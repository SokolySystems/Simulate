//! The products of the weather, as the pages offer them.

use sim_glass::{Canvas, Point, Rgba8, Theme, pt};

use sim3x_avionics::sensed::{Intensity, Reported, WeatherProduct};
use sim3x_avionics::suite::settings::{Shown, WeatherOnMap};

use super::super::super::View;
use super::super::layers;
use super::choice::{self, RadarChoice};

/// A product the pages show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Product {
    Radar,
    CloudTops,
    Winds,
    Temperatures,
    Lightning,
    Metars,
    Airmets,
    CentreAdvisories,
    Sigmets,
    Restrictions,
    PilotReports,
    Turbulence,
    Icing,
}

impl Product {
    /// All of them, as the column of the weather page has them.
    pub(crate) const ALL: [Self; 13] = [
        Self::Radar,
        Self::CloudTops,
        Self::Winds,
        Self::Temperatures,
        Self::Lightning,
        Self::Metars,
        Self::Airmets,
        Self::CentreAdvisories,
        Self::Sigmets,
        Self::Restrictions,
        Self::PilotReports,
        Self::Turbulence,
        Self::Icing,
    ];

    /// Its name on the button of the column.
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Radar => "NEXRAD\nRadar",
            Self::CloudTops => "Cloud Tops\nForecast",
            Self::Winds => "Winds\nAloft",
            Self::Temperatures => "Temps\nAloft",
            Self::Lightning => "Lightning",
            Self::Metars => "METAR",
            Self::Airmets => "G-AIRMET",
            Self::CentreAdvisories => "Center WX\nAdvisory",
            Self::Sigmets => "SIGMET",
            Self::Restrictions => "TFR",
            Self::PilotReports => "Pilot\nReports",
            Self::Turbulence => "Turbulence\nForecast",
            Self::Icing => "Icing\nForecast",
        }
    }

    /// Its name beside its age.
    pub(super) const fn short(self) -> &'static str {
        match self {
            Self::Radar => "Radar",
            Self::CloudTops => "Cloud Tops",
            Self::Winds => "Winds",
            Self::Temperatures => "Temps",
            Self::CentreAdvisories => "CWA",
            Self::PilotReports => "PIREP",
            Self::Turbulence => "Turbulence",
            Self::Icing => "Icing",
            Self::Lightning | Self::Metars | Self::Airmets | Self::Sigmets | Self::Restrictions => {
                self.label()
            }
        }
    }

    /// The product of the broadcast whose age it has. With both radar pictures shown, that is
    /// the regional one's.
    pub(super) fn sent_as(self, view: &View<'_>) -> WeatherProduct {
        match self {
            Self::Radar if choice::radar(view) == RadarChoice::National => {
                WeatherProduct::NationalRadar
            }
            Self::Radar => WeatherProduct::RegionalRadar,
            Self::CloudTops => WeatherProduct::CloudTops,
            Self::Winds | Self::Temperatures => WeatherProduct::Aloft,
            Self::Lightning => WeatherProduct::Lightning,
            Self::Metars => WeatherProduct::Metar,
            Self::Airmets => WeatherProduct::Airmet,
            Self::CentreAdvisories => WeatherProduct::CentreAdvisory,
            Self::Sigmets => WeatherProduct::Sigmet,
            Self::Restrictions => WeatherProduct::FlightRestriction,
            Self::PilotReports => WeatherProduct::PilotReport,
            Self::Turbulence => WeatherProduct::Turbulence,
            Self::Icing => WeatherProduct::Icing,
        }
    }

    /// It is an area with a warning for a part of the country, which a pilot can remove from
    /// a crowded map.
    pub(super) const fn is_warning(self) -> bool {
        matches!(self, Self::Airmets | Self::CentreAdvisories | Self::Sigmets)
    }

    /// The map page shows it at a range, as `setup` has it.
    pub(super) fn is_on_map(self, setup: &WeatherOnMap, range_nm: f64) -> bool {
        /// Clouds are of interest when a large part of the country is in sight.
        const CLOUDS_FROM_NM: f64 = 30.0;
        match self {
            Self::Radar => setup.radar.at(range_nm, 120.0),
            // This one is shown from the range it is set to on.
            Self::CloudTops => match setup.cloud_tops {
                Shown::Off => false,
                Shown::On => true,
                Shown::Auto => range_nm >= CLOUDS_FROM_NM,
                Shown::UpTo(from_nm) => range_nm >= f64::from(from_nm),
            },
            Self::Lightning => setup.lightning.at(range_nm, 30.0),
            Self::Metars => setup.metars.at(range_nm, 20.0),
            Self::Airmets => setup.airmets.at(range_nm, 80.0),
            Self::CentreAdvisories => setup.centre_advisories.at(range_nm, 80.0),
            Self::Sigmets => setup.sigmets.at(range_nm, 120.0),
            Self::Restrictions => setup.restrictions.at(range_nm, 30.0),
            Self::PilotReports => setup.pilot_reports.at(range_nm, 30.0),
            Self::Winds | Self::Temperatures | Self::Turbulence | Self::Icing => false,
        }
    }

    /// A small picture of it about `at`.
    pub(super) fn icon(self, c: &mut Canvas<'_>, at: Point) {
        let place = |x: f32, y: f32| pt(at.x + x, at.y + y);
        match self {
            Self::Radar => {
                for (x, y, r, level) in [
                    (-3.0, 1.0, 9.0, 2),
                    (0.0, -1.0, 6.0, 3),
                    (2.0, -2.0, 3.0, 6),
                ] {
                    let colour = layers::rain_colour(level).unwrap_or(Theme::GREEN);
                    c.disc(place(x, y), r, Theme::with_alpha(colour, 255));
                }
            }
            Self::CloudTops => {
                for (x, y, r) in [(-6.0, 2.0, 5.0), (0.0, -2.0, 7.0), (7.0, 2.0, 5.0)] {
                    c.disc(place(x, y), r, Theme::WHITE);
                }
            }
            Self::Winds => layers::barb(c, place(-13.0, 5.0), 1.35, 20.0),
            Self::Temperatures => {
                c.line(place(0.0, -9.0), place(0.0, 5.0), 4.0, Theme::WHITE);
                c.line(place(0.0, -2.0), place(0.0, 5.0), 2.0, Theme::RED);
                c.disc(place(0.0, 6.0), 4.0, Theme::RED);
            }
            Self::Lightning => layers::bolt(c, at, 12.0),
            Self::Metars => {
                let green = Rgba8::rgb(70, 200, 60);
                for (x, colour) in [(-3.0, Theme::RED), (7.0, Theme::YELLOW), (17.0, green)] {
                    layers::flag(c, place(x, -5.0), colour);
                }
            }
            Self::Airmets => area(c, at, Rgba8::rgb(222, 40, 84)),
            Self::CentreAdvisories => area(c, at, Rgba8::rgb(206, 124, 60)),
            Self::Sigmets => area(c, at, Theme::YELLOW),
            Self::Restrictions => {
                c.ring(at, 10.0, 2.0, Theme::RED);
                c.ring(at, 5.0, 2.0, Theme::RED);
            }
            Self::PilotReports => {
                layers::pilot_report(c, at, Reported::Icing(Intensity::Moderate));
            }
            Self::Turbulence => {
                layers::pilot_report(c, at, Reported::Turbulence(Intensity::Light));
            }
            Self::Icing => {
                for turn in 0..3_u8 {
                    let angle = f32::from(turn) * std::f32::consts::FRAC_PI_3;
                    let end = |r: f32| sim_glass::polar(at, r, angle);
                    c.line(end(-9.0), end(9.0), 2.0, Rgba8::rgb(140, 214, 226));
                }
            }
        }
    }
}

/// A dashed area.
fn area(c: &mut Canvas<'_>, at: Point, colour: Rgba8) {
    let corners = [
        pt(at.x - 13.0, at.y - 6.0),
        pt(at.x + 12.0, at.y - 9.0),
        pt(at.x + 10.0, at.y + 8.0),
        pt(at.x - 9.0, at.y + 9.0),
        pt(at.x - 13.0, at.y - 6.0),
    ];
    for (from, to) in corners.iter().zip(corners.iter().skip(1)) {
        for part in [0.05_f32, 0.4, 0.75] {
            let on = |share: f32| {
                pt(
                    from.x + (to.x - from.x) * share,
                    from.y + (to.y - from.y) * share,
                )
            };
            c.line(on(part), on(part + 0.2), 2.0, colour);
        }
    }
}
