//! The hub's hand-flown C172, on its own control chain, through the plant block the
//! session steps: it rewinds with the whole chain and runs from a parked start.

use sim_core::{Block, ControlInputs, SystemControls, TICKS_PER_SECOND, TickSpan, VehicleState};
use sim_flight_chain::C172_RATE_HZ;
use sim_geo::{Geodetic, UtcTime};
use sim_scenario::ScenarioProfile;

use super::{PlantBlock, PlantBlockSnapshot, X500Command};
use crate::vehicles::{AutopilotC172, FreeFlightPlant, FreeFlightVehicle};
use crate::world_surface::WorldSurfaceHandle;

const HEADING_RAD: f64 = 0.6;
const FIELD_M: f64 = 8.5;

fn test_utc() -> UtcTime {
    UtcTime::from_unix_seconds(ScenarioProfile::CorridorNominalCruise.start_utc_unix_s())
}

fn aloft() -> Geodetic {
    Geodetic::from_degrees(39.1582, -75.5244, 600.0)
}

fn cycle() -> TickSpan {
    TickSpan::from_ticks(TICKS_PER_SECOND / C172_RATE_HZ)
}

/// What a pilot does with the controls: a different input every cycle.
fn pilot_at(cycle: usize) -> ControlInputs {
    let t_s = cycle as f64 / C172_RATE_HZ as f64;
    ControlInputs {
        roll: 0.3 * (0.7 * t_s).sin(),
        pitch: 0.05 + 0.08 * (0.4 * t_s).sin(),
        yaw: 0.1 * (0.3 * t_s).cos(),
        throttle: 0.7 + 0.2 * (0.1 * t_s).sin(),
    }
}

fn autopilot(plant: &FreeFlightPlant) -> &AutopilotC172 {
    match plant {
        FreeFlightPlant::C172Autopilot(c172) => c172,
        _ => panic!("the C172 flies on its control chain"),
    }
}

fn fly(block: &mut PlantBlock, from_cycle: usize, cycles: usize) -> Vec<VehicleState> {
    (from_cycle..from_cycle + cycles)
        .map(|cycle| {
            block.step(&pilot_at(cycle)).unwrap();
            block.output()
        })
        .collect()
}

/// The hub's plant block returns the whole chain to a snapshot: the flight after it
/// repeats bit for bit, as often as the snapshot is returned to.
#[test]
fn the_hand_flown_c172_rewinds_through_the_plant_block() {
    let plant = FreeFlightPlant::new_at(
        FreeFlightVehicle::JsbsimC172,
        aloft(),
        HEADING_RAD,
        FIELD_M,
        test_utc(),
    )
    .unwrap();
    let mut block = PlantBlock::new(plant, WorldSurfaceHandle::new());
    fly(&mut block, 0, 1000);
    let at = block.output();
    let snapshot = block.snapshot();
    let first = fly(&mut block, 1000, 1500);
    assert_ne!(first.last(), Some(&at));

    for _ in 0..2 {
        block.restore(&snapshot);
        assert!(block.take_fault().is_none());
        assert_eq!(block.output(), at);
        assert_eq!(fly(&mut block, 1000, 1500), first);
        let c172 = autopilot(block.plant());
        assert!(!c172.chain().board().airframe().servos().connected());
    }

    // A snapshot of the chain is not one of a bare JSBSim plant, and the other way.
    let p38g = FreeFlightPlant::new_at(
        FreeFlightVehicle::JsbsimP38g,
        aloft(),
        HEADING_RAD,
        FIELD_M,
        test_utc(),
    )
    .unwrap();
    block.restore(&PlantBlockSnapshot::from_plant(p38g.snapshot()));
    assert!(block.take_fault().is_some());
}

fn distance_m(a: &VehicleState, b: &VehicleState) -> f64 {
    (a.position_ecef - b.position_ecef).length()
}

/// A parked hub C172, engine running or cold, stands on its gear on the terrain with
/// its flight controller running, and the switches queued through the plant block take
/// effect. The brakes hold it against power. The electric flaps wait for bus power.
#[test]
fn a_parked_hand_flown_c172_stands_and_answers_its_switches() {
    let world = WorldSurfaceHandle::new();
    let mut ground = Geodetic::from_degrees(40.524, -74.598, 25.0);
    if let Some(height_m) = world.ellipsoidal_ground_m(&ground) {
        ground.height_m = height_m;
    }
    let idle = ControlInputs::default();
    let power = ControlInputs {
        throttle: 0.6,
        ..idle
    };
    for (vehicle, cold) in [
        (FreeFlightVehicle::JsbsimC172, false),
        (FreeFlightVehicle::JsbsimC172, true),
        (FreeFlightVehicle::JsbsimC172p, false),
    ] {
        let plant = FreeFlightPlant::new_on_ground(vehicle, ground, 1.2, cold, test_utc()).unwrap();
        assert_eq!(plant.period(), cycle());
        let mut block = PlantBlock::new(plant, world.clone());
        let switches = block.system_controls().unwrap();
        let stand = |block: &mut PlantBlock, seconds: usize, controls| {
            let from = block.output();
            for _ in 0..seconds * C172_RATE_HZ as usize {
                block.step(&controls).unwrap();
            }
            distance_m(&block.output(), &from)
        };

        let mut parked = SystemControls {
            wheel_brake_norm: 1.0,
            flaps_norm: 1.0,
            ..switches
        };
        block.queue_system_controls(parked);
        let settled = stand(&mut block, 12, idle);
        assert!(settled < 0.5, "{vehicle:?} cold={cold}: moved {settled} m");
        assert!(block.output().velocity_ecef.length() < 0.05);
        let art = block.plant().articulation(0.0);
        assert!(art.gear_wow.iter().all(|w| *w), "{vehicle:?}: {art:?}");
        assert_eq!(art.engine_running, !cold, "{vehicle:?}");
        let chain = autopilot(block.plant()).chain();
        assert!(chain.counters().datagrams_from_fc > 0, "the controller ran");
        assert!(!chain.status().armed);
        if cold {
            assert!(!parked.auxiliary.battery);
            assert!(
                art.flap_deg.abs() < 0.1,
                "unpowered flaps at {} deg",
                art.flap_deg
            );
            parked.auxiliary.throw_master(true, false);
            block.queue_system_controls(parked);
            stand(&mut block, 12, idle);
            let powered = block.plant().articulation(0.0);
            assert!(!powered.engine_running);
            assert!(powered.flap_deg > 20.0, "battery only: {powered:?}");
            continue;
        }
        assert!(art.flap_deg > 20.0, "{vehicle:?}: {art:?}");

        let held = stand(&mut block, 6, power);
        block.queue_system_controls(SystemControls {
            wheel_brake_norm: 0.0,
            flaps_norm: 0.0,
            ..switches
        });
        let rolled = stand(&mut block, 6, power);
        assert!(held < 1.0, "{vehicle:?}: the brakes held, {held} m");
        assert!(rolled > 10.0, "{vehicle:?}: it rolled {rolled} m");
        assert!(block.plant().articulation(0.0).flap_deg < 1.0);
    }
}

/// An X500 in the air whose operator stands at `operator`, after a second and a half in which
/// neither end hears the other if they are too far apart.
fn drone_operated_from(operator: Geodetic) -> PlantBlock {
    let mut plant = FreeFlightPlant::new_at(
        FreeFlightVehicle::AviateX500Direct,
        aloft(),
        HEADING_RAD,
        FIELD_M,
        test_utc(),
    )
    .unwrap();
    plant.x500_mut().unwrap().operate_from(operator);
    let mut block = PlantBlock::new(plant, WorldSurfaceHandle::new());
    run_for(&mut block, 1.5, neutral());
    block
}

fn neutral() -> ControlInputs {
    ControlInputs {
        throttle: 0.5,
        ..ControlInputs::default()
    }
}

fn run_for(block: &mut PlantBlock, seconds: f64, controls: ControlInputs) {
    let steps = (seconds / block.period().as_seconds()).round() as usize;
    for _ in 0..steps {
        block.step(&controls).unwrap();
    }
}

fn armed(block: &PlantBlock) -> bool {
    block.plant().x500().unwrap().is_armed()
}

/// Speed over the ground after two seconds of full forward stick, m/s.
fn dash_m_s(block: &mut PlantBlock) -> f64 {
    let forward = ControlInputs {
        pitch: -1.0,
        ..neutral()
    };
    run_for(block, 2.0, forward);
    let down = sim_geo::LocalFrame::at(&aloft()).ecef_to_ned_vector(block.output().velocity_ecef);
    down.truncate().length()
}

#[test]
fn a_drone_in_reach_obeys_its_operator() {
    let mut block = drone_operated_from(aloft());
    assert!(armed(&block));
    assert!(dash_m_s(&mut block) > 3.0);
    block.queue_x500_command(X500Command::SetArmed(false));
    run_for(&mut block, 0.1, neutral());
    assert!(!armed(&block));
}

#[test]
fn a_drone_out_of_reach_hears_neither_sticks_nor_commands() {
    let far = Geodetic::from_degrees(41.5, -75.5244, 0.0);
    let mut block = drone_operated_from(far);
    assert!(!block.plant().x500().unwrap().hears_operator());
    block.queue_x500_command(X500Command::SetArmed(false));
    run_for(&mut block, 0.1, neutral());
    assert!(armed(&block), "an order it never heard");
    let snapshot = block.snapshot();
    let deaf_m_s = dash_m_s(&mut block);
    assert!(
        deaf_m_s < 1.0,
        "{deaf_m_s:.1} m/s on a stick it does not feel"
    );
    block.restore(&snapshot);
    assert!(block.take_fault().is_none());
    assert!(
        !block.plant().x500().unwrap().hears_operator(),
        "the link rewinds too"
    );
}

#[test]
fn conventional_counters_and_clock_rewind_with_the_plant() -> Result<(), crate::error::AppSimError>
{
    let plant = FreeFlightPlant::new_at(
        FreeFlightVehicle::JsbsimC172,
        aloft(),
        HEADING_RAD,
        FIELD_M,
        test_utc(),
    )?;
    let mut block = PlantBlock::new(plant, WorldSurfaceHandle::new());
    assert!(block.engine_bank().is_none());
    block.fit_bank(true);
    fly(&mut block, 0, 100);
    let before = block.engine_bank().cloned();
    let snapshot = block.snapshot();
    fly(&mut block, 100, 250);
    let after = block.engine_bank().cloned();
    assert_ne!(before, after);
    block.restore(&snapshot);
    assert_eq!(block.engine_bank(), before.as_ref());
    fly(&mut block, 100, 250);
    assert_eq!(block.engine_bank(), after.as_ref());
    block.fit_bank(false);
    assert!(block.engine_bank().is_none());
    Ok(())
}

#[test]
fn panel_snapshot_restores_rotors_card_and_mid_travel_hands()
-> Result<(), Box<dyn std::error::Error>> {
    let plant = FreeFlightPlant::new_at(
        FreeFlightVehicle::JsbsimC172,
        aloft(),
        HEADING_RAD,
        FIELD_M,
        test_utc(),
    )?;
    let mut block = PlantBlock::new(plant, WorldSurfaceHandle::new());
    block.fit_bank(true);
    block.follow_heading(Some(1.1));
    let mut controls = block.system_controls().ok_or("missing switches")?;
    controls.auxiliary.battery = false;
    controls.auxiliary.failed_pumps = [true; 2];
    block.queue_system_controls(controls);
    block.step(&pilot_at(0))?;
    block.follow_heading(Some(2.));
    let read = |b: &PlantBlock| b.engine_bank().map(|bank| bank.read(None, None).gyros);
    let middle = read(&block).ok_or("missing gyro")?;
    assert!(!middle.heading_ready && middle.held_heading_rad.is_some());
    assert!(middle.horizon_speed > 0.);
    let checkpoint = block.snapshot();
    let advance = |b: &mut PlantBlock| -> Result<(), sim_core::BlockError> {
        for i in 1..51 {
            b.step(&pilot_at(i))?;
        }
        b.follow_heading(Some(2.5));
        Ok(())
    };
    advance(&mut block)?;
    let later = read(&block).ok_or("missing gyro")?;
    assert!(later.horizon_speed < middle.horizon_speed);
    let hands = block.bank_hands().cloned().ok_or("missing hands")?;
    block.restore(&checkpoint);
    assert!(block.take_fault().is_none());
    assert_eq!(read(&block), Some(middle));
    advance(&mut block)?;
    assert_eq!(read(&block), Some(later));
    assert_eq!(block.bank_hands(), Some(&hands));
    Ok(())
}
