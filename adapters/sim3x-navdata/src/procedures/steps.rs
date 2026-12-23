//! Turns the coded legs of a procedure into the fixes a pilot flies.

use flightdeck_map::cifp::{CifpAltitudeConstraint, CifpLegSummary};
use flightdeck_map::flight_plan::WaypointKind;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{AltitudeLimit, FixRole, PointKind};

/// Two legs end at one fix when they end no farther apart than this, nautical miles.
const SAME_FIX_NM: f64 = 0.1;

/// A fix of a procedure, before the rest of the database describes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    pub(crate) ident: String,
    pub(crate) kind: PointKind,
    pub(crate) at: LatLon,
    pub(crate) limit: Option<AltitudeLimit>,
    pub(crate) role: FixRole,
}

impl Step {
    /// The step a leg ends in. A leg flown on a heading or to an altitude ends at no
    /// place, and gives none.
    fn of(leg: &CifpLegSummary, role: FixRole) -> Option<Self> {
        leg.has_coordinates.then(|| Self {
            ident: leg.fix_ident.clone(),
            kind: kind(leg),
            at: LatLon::new(leg.latitude_deg, leg.longitude_deg),
            limit: limit(leg.altitude_constraint),
            role,
        })
    }

    fn is_at(&self, other: &Self) -> bool {
        self.ident == other.ident && self.at.distance_nm(other.at) <= SAME_FIX_NM
    }

    /// Takes in a later leg to the same fix: a hold there, or the start of the next part.
    fn absorb(&mut self, later: Self) {
        self.limit = later.limit.or(self.limit);
        if rank(later.role) > rank(self.role) {
            self.role = later.role;
        }
    }
}

/// The fixes of a departure or an arrival, its parts in the order they are flown.
pub(super) fn route(parts: [&[CifpLegSummary]; 3]) -> Vec<Step> {
    let mut steps = Vec::new();
    for step in parts
        .into_iter()
        .flatten()
        .filter_map(|leg| Step::of(leg, FixRole::Enroute))
    {
        push(&mut steps, step);
    }
    steps
}

/// The fixes of an approach: its `transition`, if one is flown, then its final segment and
/// its missed approach.
pub(super) fn approach(core: &[CifpLegSummary], transition: &[CifpLegSummary]) -> Vec<Step> {
    let mut core = core_steps(core);
    let mut steps = Vec::new();
    for leg in transition {
        let role = if leg.is_iaf {
            FixRole::Initial
        } else {
            FixRole::Enroute
        };
        if let Some(step) = Step::of(leg, role) {
            push(&mut steps, step);
        }
    }
    let Some(last) = steps.last() else {
        return core;
    };
    // A transition can end beyond the start of the final segment, at its final fix. What
    // the segment has before that fix is for aircraft that come another way.
    let inbound = core
        .iter()
        .take_while(|step| !is_past_final(step.role))
        .position(|step| step.is_at(last));
    core.drain(..inbound.unwrap_or_default());
    for step in core {
        push(&mut steps, step);
    }
    let has_initial = steps.iter().any(|step| step.role == FixRole::Initial);
    if let Some(first) = steps.first_mut()
        && !has_initial
        && first.role == FixRole::Enroute
    {
        first.role = FixRole::Initial;
    }
    steps
}

fn core_steps(legs: &[CifpLegSummary]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let (mut on_final, mut going_around) = (false, false);
    for leg in legs {
        let role = if going_around || leg.is_missed_approach {
            FixRole::Missed
        } else if leg.is_mapt {
            FixRole::MissedApproachPoint
        } else if leg.is_faf && !on_final {
            FixRole::Final
        } else if leg.is_iaf {
            FixRole::Initial
        } else {
            FixRole::Enroute
        };
        if let Some(mut step) = Step::of(leg, role) {
            // Where the published code also gives a glide path height, the pack keeps the
            // altitude but not that it is a minimum. Before the missed approach point next
            // to every such altitude is one.
            if !going_around
                && !is_past_final(role)
                && let Some(AltitudeLimit::At(feet)) = step.limit
            {
                step.limit = Some(AltitudeLimit::AtOrAbove(feet));
            }
            push(&mut steps, step);
        }
        on_final |= role == FixRole::Final;
        going_around |= is_past_final(role);
    }
    steps
}

/// Adds a step, or joins it to the last one when both are at one fix. The missed approach
/// can begin at the fix it is flown from, and stays apart from it.
fn push(steps: &mut Vec<Step>, step: Step) {
    let is_missed = |step: &Step| step.role == FixRole::Missed;
    match steps.last_mut() {
        Some(last) if last.is_at(&step) && is_missed(last) == is_missed(&step) => {
            last.absorb(step);
        }
        _ => steps.push(step),
    }
}

const fn is_past_final(role: FixRole) -> bool {
    matches!(role, FixRole::MissedApproachPoint | FixRole::Missed)
}

/// Which role a fix keeps when it has two: the one the avionics must not miss.
const fn rank(role: FixRole) -> u8 {
    match role {
        FixRole::Enroute => 0,
        FixRole::Initial => 1,
        FixRole::Final => 2,
        FixRole::MissedApproachPoint => 3,
        FixRole::Missed => 4,
    }
}

fn kind(leg: &CifpLegSummary) -> PointKind {
    let runway = leg.fix_ident.strip_prefix("RW");
    if runway.is_some_and(|number| number.starts_with(|c: char| c.is_ascii_digit())) {
        return PointKind::Runway;
    }
    match leg.waypoint_kind {
        WaypointKind::Airport => PointKind::Airport,
        WaypointKind::Vortac => PointKind::Vor,
        WaypointKind::Ndb => PointKind::Ndb,
        _ => PointKind::Fix,
    }
}

fn limit(constraint: CifpAltitudeConstraint) -> Option<AltitudeLimit> {
    Some(match constraint {
        CifpAltitudeConstraint::None => return None,
        CifpAltitudeConstraint::At { feet } => AltitudeLimit::At(f64::from(feet)),
        CifpAltitudeConstraint::AtOrAbove { feet } => AltitudeLimit::AtOrAbove(f64::from(feet)),
        CifpAltitudeConstraint::AtOrBelow { feet } => AltitudeLimit::AtOrBelow(f64::from(feet)),
        CifpAltitudeConstraint::Between {
            upper_feet,
            lower_feet,
        } => AltitudeLimit::Between(f64::from(lower_feet), f64::from(upper_feet)),
    })
}
