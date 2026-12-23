//! Rings round the aircraft with the traffic in them, the nose up.

use sim_glass::{Canvas, Point, Rect, Theme, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::hazards::{Threat, TrafficTrack};

use super::super::super::state::look_ahead_s;
use super::super::super::style::bold;
use super::super::super::symbols::{self, Ground};
use super::super::chart_frame::range_text;
use super::symbol::{self, Mark, Vector};

/// A scope and what is told of the traffic in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scope<'a> {
    pub(crate) centre: Point,
    /// Of the outer ring, pixels.
    pub(crate) radius: f32,
    /// The rings, nautical miles, the outer one last.
    pub(crate) rings_nm: &'a [f64],
    /// Half the size of a symbol, pixels.
    pub(crate) size: f32,
    /// Every aircraft is named.
    pub(crate) idents: bool,
    /// The vectors show how traffic moves seen from the aircraft.
    pub(crate) relative: bool,
    /// Name of the aircraft that is picked out: the others are told less of.
    pub(crate) chosen: Option<&'a str>,
}

/// A ring of dashes of equal length, however large it is.
pub(in super::super) fn dashed_ring(c: &mut Canvas<'_>, centre: Point, radius: f32) {
    let dashes = (radius * 0.4).round().max(8.0);
    let turn = std::f32::consts::TAU / dashes;
    for dash in 0..dashes as u32 {
        let from = dash as f32 * turn;
        c.arc(centre, radius, [from, turn * 0.55], 1.3, Theme::LABEL);
    }
}

/// Where the nose points, true degrees, and whether that is the heading and not the track.
pub(super) fn nose(suite: &Suite) -> Option<(f64, bool)> {
    let fix = suite.sensed.gps?;
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    Some(heading.map_or((fix.track_deg, false), |deg| {
        (deg + suite.flight.variation_deg, true)
    }))
}

impl Scope<'_> {
    fn range_nm(&self) -> f64 {
        self.rings_nm.last().copied().unwrap_or(1.0)
    }

    /// The place on the screen of a place seen `north` and `east` of the aircraft.
    fn place(&self, [north, east]: [f64; 2], nose_deg: f64) -> Point {
        let angle = east.atan2(north) - nose_deg.to_radians();
        let far = (north.hypot(east) / self.range_nm()) as f32 * self.radius;
        polar(self.centre, far, angle as f32)
    }

    /// Draws the rings and the traffic, and gives where each aircraft stands.
    pub(crate) fn draw<'s>(
        &self,
        c: &mut Canvas<'_>,
        suite: &'s Suite,
    ) -> Vec<(&'s TrafficTrack, Point)> {
        for ring in self.rings_nm {
            self.ring(c, *ring);
        }
        symbols::ownship(c, self.centre, 0.0, self.radius.min(200.0) * 0.1);
        let Some((nose_deg, _)) = nose(suite) else {
            return Vec::new();
        };
        let mut placed: Vec<(&TrafficTrack, Point)> = Vec::new();
        for track in &suite.hazards.traffic {
            let outside = track.distance_nm > self.range_nm();
            // Only a threat past the edge is told of, by its direction.
            if outside && track.threat != Threat::Alert {
                continue;
            }
            let at = if outside {
                let angle = (track.bearing_deg - nose_deg).to_radians() as f32;
                polar(self.centre, self.radius, angle)
            } else {
                self.place(track.place_nm(), nose_deg)
            };
            symbol::draw(c, at, &self.mark(track, nose_deg, outside));
            placed.push((track, at));
        }
        if placed
            .iter()
            .any(|(track, _)| track.distance_nm > self.range_nm())
        {
            let at = pt(self.centre.x, self.centre.y + self.radius * 0.75);
            c.text(at, bold(12.0, Theme::YELLOW), "TA OFF SCALE");
        }
        placed
    }

    fn mark<'t>(&self, track: &'t TrafficTrack, nose_deg: f64, off_scale: bool) -> Mark<'t> {
        let chosen = self.chosen == Some(track.traffic.ident.as_str());
        let told = chosen || self.chosen.is_none() || track.threat == Threat::Alert;
        let vector = if self.relative {
            let ends = track.place_in_nm(look_ahead_s(self.range_nm()));
            ends.map(|end| Vector::Relative(self.place(end, nose_deg)))
        } else {
            told.then_some(Vector::Absolute)
        };
        let turned = track.traffic.track_deg;
        Mark {
            track,
            size: if told { self.size } else { self.size * 0.75 },
            turned_rad: turned.map(|deg| (deg - nose_deg).to_radians() as f32),
            vector: vector.filter(|_| !off_scale),
            label: told,
            ident: chosen || (self.idents && told),
            chosen,
            ground: Ground::Coloured,
            off_scale,
        }
    }

    fn ring(&self, c: &mut Canvas<'_>, nm: f64) {
        let ring = self.radius * (nm / self.range_nm()) as f32;
        dashed_ring(c, self.centre, ring);
        for hour in 0..12_u8 {
            let at = polar(
                self.centre,
                ring,
                f32::from(hour) * std::f32::consts::FRAC_PI_6,
            );
            if hour % 3 == 0 {
                c.fill(Rect::centred(at, 5.0, 5.0), Theme::WHITE);
            } else if ring > 40.0 {
                c.disc(at, 1.8, Theme::LABEL);
            }
        }
        // In a small window the rings are a mile apart and need no names.
        if self.radius > 90.0 {
            let at = polar(self.centre, ring, std::f32::consts::FRAC_PI_4);
            let plate = Rect::centred(at, 38.0, 16.0);
            c.fill(plate, Theme::BLACK);
            c.frame(plate, 1.0, Theme::EDGE);
            c.runs(
                plate.centre(),
                sim_glass::Align::Centre,
                &[
                    (bold(10.5, Theme::WHITE), &range_text(nm)),
                    (bold(7.5, Theme::WHITE), "NM"),
                ],
            );
        }
    }
}
