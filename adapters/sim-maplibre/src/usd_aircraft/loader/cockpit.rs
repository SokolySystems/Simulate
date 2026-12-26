//! The same part-local control contract used by the procedural aircraft's USD export.

use glam::DVec3;
use openusd::{gf, sdf, tf::Token, usd::Prim};

use super::PartRole;
use crate::MapAdapterError;
use crate::usd_aircraft::{
    ControlChannel, ControlJoint, UsdMeshPart,
    dials::{Inscription, Mount},
};
use sim_indicate::analog::auxiliary::Window;

/// A control has an ordered chain of slide or hinge axes. Read contiguous
/// numbered attributes only on parts that actually support these joints.
pub(super) fn joints(prim: &Prim, role: PartRole) -> Result<Vec<ControlJoint>, MapAdapterError> {
    if !matches!(
        role,
        PartRole::CockpitControl
            | PartRole::CabinGlass
            | PartRole::CabinExterior
            | PartRole::DisplaySurface
            | PartRole::Elevator
    ) {
        return Ok(Vec::new());
    }
    let mut joints = Vec::new();
    for index in 0_usize.. {
        let attr = |name| prim.attribute(format!("sim:control{index}:{name}"));
        let invalid = || MapAdapterError::OpenUsd {
            detail: format!(
                "invalid or incomplete sim:control{index} on {}",
                prim.path()
            ),
        };
        let Some(token) = attr("channel").get::<Token>().map_err(|_| invalid())? else {
            break;
        };
        let vector = |name| {
            let v = attr(name).get::<gf::Vec3d>().ok().flatten()?;
            let v = DVec3::new(v.x, v.y, v.z);
            v.is_finite().then_some(v)
        };
        let scalar = |name| {
            attr(name)
                .get::<f64>()
                .ok()
                .flatten()
                .filter(|v| v.is_finite())
        };
        joints.push(ControlJoint {
            channel: ControlChannel::from_token(token.as_str()).ok_or_else(invalid)?,
            origin: vector("origin").ok_or_else(invalid)?,
            axis: vector("axis")
                .and_then(DVec3::try_normalize)
                .ok_or_else(invalid)?,
            per_unit: scalar("perUnit").ok_or_else(invalid)?,
            rest: scalar("rest").ok_or_else(invalid)?,
            slides: attr("slides")
                .get::<bool>()
                .ok()
                .flatten()
                .ok_or_else(invalid)?,
        });
    }
    Ok(joints)
}

/// Whether the composed stage carries the clock and thermometer inserts that
/// only the conventional 172S panel has.
pub(super) fn has_early_panel(paths: &[sdf::Path]) -> bool {
    ["Environment", "Time"].into_iter().all(|insert| {
        paths
            .iter()
            .any(|path| path.as_str().strip_prefix("/C172/Cabin/InstrumentPanel/") == Some(insert))
    })
}

/// Bind the seven existing rectangular inserts on the early 172S. The two
/// LCD panels and oil-clock panel have vertices but no texture coordinates.
/// The four caution plates already have full UVs and replace fixed lettering.
pub(super) fn bind_existing_window(part: &mut UsdMeshPart) {
    let Some(name) = part.prim_path.strip_prefix("/C172/Cabin/InstrumentPanel/") else {
        return;
    };
    let window = match (part.role, name) {
        (PartRole::CabinInterior, "Environment") => Window::Environment,
        (PartRole::CabinInterior, "Time") => Window::Time,
        (PartRole::CabinInterior, "Hours") => Window::Hours,
        (PartRole::DisplaySurface, "Placards/CautionFuel") => Window::Fuel,
        (PartRole::DisplaySurface, "Placards/CautionOil") => Window::Oil,
        (PartRole::DisplaySurface, "Placards/CautionVac") => Window::Vacuum,
        (PartRole::DisplaySurface, "Placards/CautionVolts") => Window::Volts,
        _ => return,
    };
    if part.role == PartRole::CabinInterior {
        // The plate order in surfaces.py starts at the pilot's lower left.
        if part.vertices.len() != 4 {
            return;
        }
        let uv = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];
        for (v, st) in part.vertices.iter_mut().zip(uv) {
            v.uv = st;
        }
    }
    part.role = PartRole::EngineWindow(window);
}

/// Classify a display exactly once before baking the panel atlas.
pub(super) fn display(
    prim: &Prim,
    part: &mut UsdMeshPart,
    plates: &mut Vec<Inscription>,
    mounts: &mut Vec<Mount>,
    index: usize,
    fitted: bool,
) -> Result<(), MapAdapterError> {
    if let Ok(Some(label)) = prim.attribute("sim:placard").get::<String>() {
        plates.push(Inscription {
            path: part.prim_path.clone(),
            text: label,
            ink_edges: prim
                .attribute("sim:inkEdges")
                .get::<Vec<gf::Vec2f>>()
                .ok()
                .flatten()
                .into_iter()
                .flatten()
                .map(|p| [p.x, p.y])
                .collect(),
            stencil_srgb: None,
        });
    } else if fitted
        && let Ok(Some(profile)) = prim.attribute("sim:instrumentProfile").get::<Token>()
    {
        let source = prim.attribute("sim:receiver").get::<Token>().ok().flatten();
        let input = source.as_ref().map(Token::as_str);
        match profile.as_str() {
            "engine-window" => part.role = engine_window(input)?,
            "nav-radio" => part.role = PartRole::NavReadout(Mount::window(input)?),
            name => mounts.push(Mount::new(index, name, input)?),
        }
    }
    Ok(())
}

const HANDS: [&str; 9] = [
    "FuelLeft",
    "FuelRight",
    "OilTemp",
    "OilPressure",
    "Egt",
    "Flow",
    "Suction",
    "Amps",
    "Peak",
];

/// Reject a mixed revision before attaching any plates. Select shutters only
/// on this installation, since other panels use the same instrument profiles.
pub(super) fn finish_early_panel(
    parts: &[UsdMeshPart],
    mounts: &mut [Mount],
) -> Result<(), MapAdapterError> {
    let count = parts
        .iter()
        .filter(|p| {
            p.role == PartRole::InstrumentNeedle
                && p.prim_path
                    .starts_with("/C172/Cabin/InstrumentPanel/Auxiliary/")
        })
        .count();
    // Composed paths are unique and each hand passed check_hand during decode.
    if count != HANDS.len() {
        return Err(MapAdapterError::OpenUsd {
            detail: format!("incomplete engine bank ({count} hands)"),
        });
    }
    for mount in mounts {
        mount.conventional = true;
    }
    Ok(())
}

/// A disconnected needle would otherwise point at twelve. Validate the
/// journal and channel together before accepting an auxiliary hand.
pub(super) fn check_hand(path: &str, channel: Option<usize>) -> Result<(), MapAdapterError> {
    let Some(hand) = path.strip_prefix("/C172/Cabin/InstrumentPanel/Auxiliary/") else {
        return Ok(());
    };
    let known = HANDS.into_iter().position(|name| name == hand);
    if known.is_some_and(|n| channel == Some(n + 116)) {
        return Ok(());
    }
    Err(MapAdapterError::OpenUsd {
        detail: format!("invalid sim:needleChannel {channel:?} on {path}"),
    })
}

#[test]
fn auxiliary_hands_require_their_own_channel() {
    for (index, hand) in ["FuelLeft", "FuelRight", "OilTemp", "OilPressure"]
        .into_iter()
        .enumerate()
    {
        let path = format!("/C172/Cabin/InstrumentPanel/Auxiliary/{hand}");
        for channel in 115..=124 {
            assert_eq!(
                check_hand(&path, Some(channel)).is_ok(),
                channel == 116 + index
            );
        }
    }
    assert!(finish_early_panel(&[], &mut []).is_err());
    let path = "/C172/Cabin/InstrumentPanel/Auxiliary/Suction";
    assert!(check_hand(path, None).is_err());
    assert!(check_hand(path, Some(121)).is_err());
    assert!(check_hand(path, Some(122)).is_ok());
    assert!(check_hand("/Unrelated/Needle", Some(121)).is_ok());
}

/// Reject missing or unknown window sources during composition.
pub(super) fn engine_window(receiver: Option<&str>) -> Result<PartRole, MapAdapterError> {
    receiver
        .and_then(sim_indicate::analog::auxiliary::Window::from_token)
        .map(PartRole::EngineWindow)
        .ok_or_else(|| MapAdapterError::OpenUsd {
            detail: format!("invalid engine window {receiver:?}"),
        })
}

#[test]
fn engine_windows_require_a_known_source() {
    assert!(engine_window(None).is_err());
    assert!(engine_window(Some("NAV1")).is_err());
    assert!(matches!(
        engine_window(Some("hours")),
        Ok(PartRole::EngineWindow(_))
    ));
}
