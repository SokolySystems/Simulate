use super::super::{HazardAlert, HazardKind};
use super::{all_heard, heard};
use crate::command::{AlertCommand, Command, Setting};
use crate::demo::{FIELD, FIELD_FT, Flier};
use crate::navdata::{NavDb, Obstacle};
use crate::suite::alerts::{AlertLevel, Sound};
use crate::suite::fms::{PlanCommand, PlanEdit};
use crate::suite::settings::{CautionElevation, HazardSetup, LookAhead, Sensitivity, TerrainSetup};

fn set_up(flier: &mut Flier, terrain: TerrainSetup) {
    flier.send(Command::Set(Setting::Hazards(HazardSetup {
        terrain,
        ..HazardSetup::default()
    })));
    // The way ahead is looked at each second.
    flier.fly(1.1);
}

/// West of the airport and level, with a tower `miles` ahead whose top is `below_ft` under
/// the aircraft.
fn toward_a_tower(miles: f64, below_ft: f64) -> Flier {
    let mut flier = Flier::at(270.0, 30.0, 90.0);
    let tower = Obstacle {
        at: FIELD.moved(270.0, 30.0 - miles),
        top_msl_ft: flier.altitude_ft - below_ft,
        height_ft: 1_200.0,
        lighted: true,
    };
    flier.world.obstacles.push(tower);
    flier
}

fn alert(flier: &Flier) -> Option<HazardAlert> {
    flier.suite.hazards.terrain
}

#[test]
fn the_caution_elevation_is_how_far_below_is_cautioned_of() {
    let cases = [
        (CautionElevation::Below1000, [true, true, true]),
        (CautionElevation::Below750, [true, true, false]),
        (CautionElevation::Below500, [true, false, false]),
    ];
    for (caution, expected) in cases {
        for (below_ft, given) in [400.0, 700.0, 950.0].into_iter().zip(expected) {
            let mut flier = toward_a_tower(1.2, below_ft);
            let setup = TerrainSetup {
                caution,
                ..TerrainSetup::default()
            };
            set_up(&mut flier, setup);
            let found = alert(&flier);
            assert_eq!(found.is_some(), given, "{below_ft} under with {caution:?}");
            assert!(found.is_none_or(|a| a.level == AlertLevel::Caution));
        }
    }
}

#[test]
fn the_look_ahead_time_is_how_early_the_first_alert_comes() {
    // At 105 knots a mile takes 34 seconds.
    for (look_ahead, miles) in [
        (LookAhead::Seconds60, 1.6),
        (LookAhead::Seconds90, 2.5),
        (LookAhead::Seconds120, 3.3),
    ] {
        let setup = TerrainSetup {
            look_ahead,
            ..TerrainSetup::default()
        };
        let mut near = toward_a_tower(miles, 0.0);
        set_up(&mut near, setup);
        assert!(alert(&near).is_some(), "{look_ahead:?}");
        let mut far = toward_a_tower(miles + 0.5, 0.0);
        set_up(&mut far, setup);
        assert!(alert(&far).is_none(), "{look_ahead:?}");
    }
}

#[test]
fn the_sensitivity_chooses_among_the_alerts() {
    // Passed over too low, met in most of a minute, met in a quarter of one.
    let (low, ahead, close) = ((1.2, 600.0), (1.5, 0.0), (0.6, 0.0));
    let cases = [
        (Sensitivity::High, [true, true, true]),
        (Sensitivity::Medium, [false, true, true]),
        (Sensitivity::Low, [false, false, true]),
        (Sensitivity::Off, [false, false, false]),
    ];
    for (obstacles, expected) in cases {
        for ((miles, below), given) in [low, ahead, close].into_iter().zip(expected) {
            let mut flier = toward_a_tower(miles, below);
            let setup = TerrainSetup {
                obstacles,
                ..TerrainSetup::default()
            };
            set_up(&mut flier, setup);
            assert_eq!(
                alert(&flier).is_some(),
                given,
                "{miles} nm at {obstacles:?}"
            );
        }
    }
}

#[test]
fn each_of_the_three_has_a_sensitivity_of_its_own() {
    let mut flier = Flier::at(90.0, 9.0, 90.0);
    flier.world.ridge_ft = 2_950.0;
    let deaf = TerrainSetup {
        ground: Sensitivity::Off,
        ..TerrainSetup::default()
    };
    set_up(&mut flier, deaf);
    assert_eq!(alert(&flier), None);
    set_up(&mut flier, TerrainSetup::default());
    assert_eq!(alert(&flier).unwrap().kind, HazardKind::Terrain);
    flier.world.ridge_ft = 0.0;
    flier.at = FIELD.moved(270.0, 20.0);
    flier.altitude_ft = 700.0;
    flier.vs_fpm = -3_000.0;
    flier.hands = Some([0.0, -20.0]);
    set_up(&mut flier, deaf);
    let found = alert(&flier).unwrap();
    assert_eq!(
        (found.kind, found.word()),
        (HazardKind::DescentRate, "TERRAIN")
    );
}

#[test]
fn inhibited_alerts_are_not_given_at_all() {
    let mut flier = toward_a_tower(0.8, 0.0);
    let inhibited = TerrainSetup {
        alerts: false,
        ..TerrainSetup::default()
    };
    set_up(&mut flier, inhibited);
    flier.fly(3.0);
    assert_eq!(alert(&flier), None);
    assert!(all_heard(&flier).is_empty());
}

#[test]
fn the_phrases_grow_more_pressing_on_the_way() {
    let mut flier = toward_a_tower(2.5, 0.0);
    flier.fly(80.0);
    let mut said = all_heard(&flier);
    said.dedup();
    assert_eq!(
        said,
        [
            Sound::CautionObstacleAhead,
            Sound::ObstaclePullUp,
            Sound::ObstacleTwicePullUp,
        ]
    );
    let mut low = toward_a_tower(1.5, 600.0);
    low.fly(3.0);
    assert_eq!(all_heard(&low), [Sound::CautionObstacle]);
}

#[test]
fn a_silenced_alert_speaks_again_when_it_grows_worse() {
    let mut flier = toward_a_tower(1.6, 0.0);
    flier.fly(9.0);
    assert_eq!(
        heard(&flier, Sound::CautionObstacleAhead),
        2,
        "it repeats itself"
    );
    flier.send(Command::Alert(AlertCommand::SilenceTerrain));
    flier.fly(9.0);
    assert!(alert(&flier).is_some() && flier.suite.hazards.terrain_silenced);
    assert_eq!(heard(&flier, Sound::CautionObstacleAhead), 2);
    let warned = |f: &Flier| alert(f).is_some_and(|a| a.level == AlertLevel::Warning);
    assert!(flier.fly_until(20.0, warned));
    assert_eq!(heard(&flier, Sound::ObstaclePullUp), 1);
    assert!(!flier.suite.hazards.terrain_silenced);
}

#[test]
fn an_approach_flown_well_is_not_cautioned_against() {
    let mut flier = Flier::at(270.0, 9.0, 90.0);
    flier.altitude_ft = FIELD_FT + 2_900.0;
    flier.hands = Some([0.0, -1.2]);
    let above = |f: &Flier| f.altitude_ft - FIELD_FT;
    let mut lowest = f64::INFINITY;
    while flier.at.distance_nm(FIELD) > 0.8 {
        let path = flier.at.distance_nm(FIELD) * 318.0 + 50.0;
        let off = (above(&flier) - path) / 60.0;
        flier.hands = Some([0.0, -1.0 - off.clamp(-3.0, 4.0)]);
        flier.fly(1.0);
        lowest = lowest.min(above(&flier));
        assert_eq!(alert(&flier), None, "{} ft up", above(&flier));
    }
    assert!(lowest < 500.0, "{lowest}");
}

#[test]
fn five_hundred_is_called_above_the_destination_and_no_other_airport() {
    let descend = |plan: &[&str]| {
        let mut flier = Flier::at(270.0, 4.5, 90.0);
        for (index, ident) in plan.iter().enumerate() {
            let point = crate::navdata::NavDb::named(&flier.world, ident, FIELD).remove(0);
            let insert = PlanCommand::Edit(PlanEdit::Insert(index, alloc::boxed::Box::new(point)));
            flier.send(Command::Plan(insert));
        }
        flier.altitude_ft = FIELD_FT + 800.0;
        flier.fly(0.1);
        flier.hands = Some([0.0, -3.0]);
        flier.fly(60.0);
        assert!(flier.altitude_ft < FIELD_FT + 400.0);
        heard(&flier, Sound::FiveHundred)
    };
    assert_eq!(descend(&["KFAR", "KTST"]), 1);
    assert_eq!(descend(&["KTST", "KFAR"]), 0);
    assert_eq!(descend(&[]), 0);
}

#[test]
fn the_place_of_a_warning_is_where_the_ground_is_met() {
    let mut flier = Flier::touring();
    // Before a hill, lower than its top.
    flier.at = FIELD.moved(270.0, 28.5);
    flier.altitude_ft = 700.0;
    flier.fly(3.0);
    let at = flier.suite.hazards.terrain.unwrap().at.unwrap();
    let ground = flier.world.terrain_ft(at).unwrap();
    assert!(ground > flier.altitude_ft, "{ground} {}", flier.altitude_ft);
    assert!(at.distance_nm(flier.at) > 0.3, "not beneath the aircraft");
}
