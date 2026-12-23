//! The navigation source, the course deviation, the vertical deviation and the bearing
//! pointers.

use alloc::borrow::ToOwned;
use alloc::string::String;
use libm::sin;
use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::navdata::{ApproachGuidance, FixRole, NavPoint};
use crate::sensed::{NavGuidance, NavSignal, Sensed};

use super::fms::Fms;
use super::selections::Selections;

/// Full-scale deviation of an omnidirectional range, degrees.
const VOR_FULL_DEG: f64 = 10.0;
/// Full-scale deviation of a localizer, degrees.
const LOCALIZER_FULL_DEG: f64 = 2.5;
/// Full-scale deviation of a glide slope, degrees.
const GLIDESLOPE_FULL_DEG: f64 = 0.7;
/// Distance assumed to a station without distance measuring, nautical miles.
const ASSUMED_DISTANCE_NM: f64 = 10.0;

/// What the course needle follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NavSource {
    /// The satellite navigator's plan.
    #[default]
    Gps,
    /// The navigation receiver at the index.
    Vloc(u8),
}

/// What kind of signal the course needle shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SourceKind {
    /// Satellite navigation.
    #[default]
    Gps,
    /// An omnidirectional range.
    Vor,
    /// A localizer.
    Localizer,
}

/// The sense of the to/from flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToFrom {
    /// The course leads to the station or point.
    To,
    /// The course leads away from it.
    From,
}

/// The course deviation indicator.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Cdi {
    /// The signal's kind.
    pub kind: SourceKind,
    /// The course, degrees magnetic.
    pub course_deg: f64,
    /// Where the course lies, as a fraction of full scale, right positive and not
    /// limited; none while the signal is not received.
    pub right: Option<f64>,
    /// The to/from flag.
    pub flag: Option<ToFrom>,
    /// Distance off the course, nautical miles, right positive.
    pub across_nm: Option<f64>,
}

impl Cdi {
    /// The course there is to show, degrees magnetic: a receiver's is the pilot's own, that
    /// of a plan is known only while the plan is being followed.
    #[must_use]
    pub fn course(&self) -> Option<f64> {
        (self.kind != SourceKind::Gps || self.right.is_some()).then_some(self.course_deg)
    }
}

/// Which signal the vertical deviation shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerticalKind {
    /// An instrument landing system's glide slope.
    Glideslope,
    /// A satellite approach's glidepath.
    Glidepath,
}

/// The vertical deviation indicator.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vdi {
    /// The signal.
    pub kind: VerticalKind,
    /// Where the path lies as a fraction of full scale, up positive; none while the
    /// signal should be there and is not.
    pub up: Option<f64>,
    /// The signal is not the selected source yet.
    pub preview: bool,
}

/// What a bearing pointer points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BearingSource {
    /// Nothing.
    #[default]
    Off,
    /// The active waypoint.
    Gps,
    /// The station of the navigation receiver at the index.
    Vloc(u8),
    /// The nearest airport.
    NearestAirport,
    /// The best airport within gliding distance.
    BestAirport,
}

/// The airports a bearing pointer can point at.
#[derive(Debug, Clone, Copy)]
pub(super) struct Airports<'a> {
    pub(super) nearest: Option<&'a NavPoint>,
    pub(super) best: Option<&'a NavPoint>,
}

/// A bearing pointer's reading.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Bearing {
    /// Magnetic bearing, degrees, when there is one to show.
    pub bearing_deg: Option<f64>,
    /// Identifier or frequency of what it points at.
    pub ident: String,
    /// Distance, nautical miles.
    pub distance_nm: Option<f64>,
}

/// The navigation source and what it shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Nav {
    /// The selected source.
    pub source: NavSource,
    /// What the two bearing pointers point at.
    pub bearing_sources: [BearingSource; 2],
    /// The course deviation.
    pub cdi: Cdi,
    /// The course the first receiver receives while the plan is still followed.
    pub ahead: Option<Cdi>,
    /// The vertical deviation.
    pub vdi: Option<Vdi>,
    /// The bearing pointers.
    pub bearings: [Bearing; 2],
    /// The source switched itself to the localizer of the approach being flown.
    pub switched_itself: bool,
}

impl Nav {
    /// Changes the source to the next the panel has: satellite, then each receiver.
    pub fn next_source(&mut self) {
        self.source = match self.source {
            NavSource::Gps => NavSource::Vloc(0),
            NavSource::Vloc(0) => NavSource::Vloc(1),
            NavSource::Vloc(_) => NavSource::Gps,
        };
        self.switched_itself = false;
    }

    pub(super) fn step(
        &mut self,
        sensed: &Sensed,
        fms: &Fms,
        selections: &mut Selections,
        variation: f64,
        airports: Airports<'_>,
    ) {
        self.switch_to_localizer(sensed, fms);
        let mut received = |receiver: usize| {
            let signal = sensed.nav.get(receiver).and_then(Option::as_ref);
            // A localizer has one course; its needle is slewed to it.
            if let Some(NavGuidance::Localizer { course_deg, .. }) = signal.map(|s| s.guidance) {
                selections.set_course(receiver, course_deg);
            }
            let course = selections.course_deg.get(receiver).copied();
            receiver_cdi(signal, course.unwrap_or(360.0))
        };
        (self.cdi, self.ahead) = match self.source {
            NavSource::Gps => {
                let ahead = received(0);
                let ahead = ahead.right.is_some().then_some(ahead);
                (gps_cdi(fms, variation), ahead)
            }
            NavSource::Vloc(receiver) => (received(usize::from(receiver)), None),
        };
        self.vdi = self.vertical(sensed, fms);
        let here = sensed.gps.map(|fix| fix.at);
        self.bearings = self.bearing_sources.map(|source| match source {
            BearingSource::Off => Bearing::default(),
            BearingSource::Gps => toward_waypoint(fms, variation),
            BearingSource::Vloc(receiver) => toward_station(
                sensed
                    .nav
                    .get(usize::from(receiver))
                    .and_then(Option::as_ref),
            ),
            BearingSource::NearestAirport => toward_airport(airports.nearest, here, variation),
            BearingSource::BestAirport => toward_airport(airports.best, here, variation),
        });
    }

    /// On an approach with a localizer the needle changes to it once the final course is
    /// being flown and the localizer is received.
    fn switch_to_localizer(&mut self, sensed: &Sensed, fms: &Fms) {
        let flown = matches!(
            fms.approach_guidance(),
            Some(ApproachGuidance::Ils | ApproachGuidance::Localizer)
        );
        if !flown {
            self.switched_itself = false;
            return;
        }
        if self.source != NavSource::Gps || self.switched_itself {
            return;
        }
        let final_leg = fms.leg.as_ref().is_some_and(|leg| {
            matches!(leg.to.role, FixRole::Final | FixRole::MissedApproachPoint)
        });
        let received =
            sensed
                .nav
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|signal| match signal.guidance {
                    NavGuidance::Localizer { right_deg, .. } => {
                        right_deg.abs() < LOCALIZER_FULL_DEG
                    }
                    NavGuidance::Vor { .. } => false,
                });
        if final_leg && received {
            self.source = NavSource::Vloc(0);
            self.switched_itself = true;
        }
    }

    fn vertical(&self, sensed: &Sensed, fms: &Fms) -> Option<Vdi> {
        let slope = |receiver: usize| match sensed.nav.get(receiver)?.as_ref()?.guidance {
            NavGuidance::Localizer { up_deg, .. } => Some(up_deg),
            NavGuidance::Vor { .. } => None,
        };
        match self.source {
            NavSource::Gps => {
                if fms.glidepath.is_some() || fms.glidepath_lost() {
                    return Some(Vdi {
                        kind: VerticalKind::Glidepath,
                        up: fms.glidepath.map(|path| path.up),
                        preview: false,
                    });
                }
                // The path not yet flown is shown ahead of time: that of the plan's
                // approach, or the glide slope waiting on the tuned localizer.
                if let Some(path) = sensed.gps.and_then(|fix| fms.vertical_ahead(&fix)) {
                    return Some(Vdi {
                        kind: VerticalKind::Glidepath,
                        up: Some(path.up),
                        preview: true,
                    });
                }
                slope(0)?.map(|up| Vdi {
                    kind: VerticalKind::Glideslope,
                    up: Some(up / GLIDESLOPE_FULL_DEG),
                    preview: true,
                })
            }
            NavSource::Vloc(receiver) => slope(usize::from(receiver)).map(|up| Vdi {
                kind: VerticalKind::Glideslope,
                up: up.map(|deg| deg / GLIDESLOPE_FULL_DEG),
                preview: false,
            }),
        }
    }
}

fn gps_cdi(fms: &Fms, variation: f64) -> Cdi {
    let Some(guidance) = fms.guidance else {
        return Cdi::default();
    };
    let scale = guidance.full_scale_nm;
    Cdi {
        kind: SourceKind::Gps,
        course_deg: wrap_360(guidance.course_deg - variation),
        right: Some(-guidance.across_nm / scale),
        flag: Some(if guidance.to {
            ToFrom::To
        } else {
            ToFrom::From
        }),
        across_nm: Some(guidance.across_nm),
    }
}

fn receiver_cdi(signal: Option<&NavSignal>, course_deg: f64) -> Cdi {
    let Some(signal) = signal else {
        return Cdi {
            kind: SourceKind::Vor,
            course_deg,
            ..Cdi::default()
        };
    };
    let distance = signal.dme_nm.unwrap_or(ASSUMED_DISTANCE_NM);
    let across = |right_deg: f64| Some(-sin(right_deg.to_radians()) * distance);
    match signal.guidance {
        NavGuidance::Vor { radial_deg } => {
            let outbound = wrap_180(radial_deg - course_deg);
            let (flag, right_deg) = if outbound.abs() > 90.0 {
                (ToFrom::To, wrap_180(outbound + 180.0))
            } else {
                (ToFrom::From, -outbound)
            };
            Cdi {
                kind: SourceKind::Vor,
                course_deg,
                right: Some(right_deg / VOR_FULL_DEG),
                flag: Some(flag),
                across_nm: across(right_deg),
            }
        }
        NavGuidance::Localizer { right_deg, .. } => Cdi {
            kind: SourceKind::Localizer,
            course_deg,
            right: Some(right_deg / LOCALIZER_FULL_DEG),
            flag: Some(ToFrom::To),
            across_nm: across(right_deg),
        },
    }
}

fn toward_waypoint(fms: &Fms, variation: f64) -> Bearing {
    let (Some(leg), Some(guidance)) = (&fms.leg, fms.guidance) else {
        return Bearing::default();
    };
    Bearing {
        bearing_deg: Some(wrap_360(guidance.bearing_deg - variation)),
        ident: leg.to.point.ident.clone(),
        distance_nm: Some(guidance.distance_nm),
    }
}

fn toward_station(signal: Option<&NavSignal>) -> Bearing {
    match signal.map(|signal| (signal, signal.guidance)) {
        Some((signal, NavGuidance::Vor { radial_deg })) => Bearing {
            bearing_deg: Some(wrap_360(radial_deg + 180.0)),
            ident: signal.ident.clone(),
            distance_nm: signal.dme_nm,
        },
        Some((_, NavGuidance::Localizer { .. })) => Bearing {
            ident: "ILS".to_owned(),
            ..Bearing::default()
        },
        None => Bearing::default(),
    }
}

fn toward_airport(airport: Option<&NavPoint>, here: Option<LatLon>, variation: f64) -> Bearing {
    let (Some(airport), Some(here)) = (airport, here) else {
        return Bearing::default();
    };
    Bearing {
        bearing_deg: Some(wrap_360(here.course_deg(airport.at) - variation)),
        ident: airport.ident.clone(),
        distance_nm: Some(here.distance_nm(airport.at)),
    }
}
