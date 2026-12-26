use super::*;

/// An approach with a window, a speed, an arc, a missed approach and a hold given in magnetic.
const APPROACH: &str = "IF,ALPHA:41.7/-0.9,a4000..6000,s210-;\
TF,BRAVO:41.75/-0.8,a3000+;\
RF,CHAR:41.7/-0.7,tR,z41.7/-0.8,a2500;\
TF,RW30:41.66/-1.04,o,a830,v-3.0;\
CA,m,c300M,a1500+;\
DF,DELTA:41.8/-1.2,a4000;\
HM,DELTA:41.8/-1.2,c120M,tL,l4nm";

fn link(route: &str) -> String {
    format!(
        "v=2&r={route}&h=1981.2&hd=msl&start=41.6,-1.0,,75.0&t=20260615T120000Z&veh=c172&seed=1&nav=ins.baro&mb=200"
    )
}

struct Route {
    tokens: Vec<RouteToken>,
    linked: LinkedRoute,
    given: Vec<LinkLeg>,
    next_id: u32,
}

impl Route {
    fn read(route: &str) -> Self {
        let fragment = link(route);
        let mut next_id = 1;
        let catalog = HubCatalog::new([]);
        let (tokens, linked) =
            import_simulation_link_fragment(&fragment, &mut next_id, &catalog).unwrap();
        Self {
            tokens,
            linked,
            given: decode_fragment(&fragment).unwrap().route,
            next_id,
        }
    }

    fn legs(&self) -> Vec<LinkLeg> {
        build_simulation_link_legs(&self.tokens, &self.linked).unwrap()
    }

    fn idents(&self) -> Vec<String> {
        self.tokens.iter().map(RouteToken::ident).collect()
    }
}

#[test]
fn an_unchanged_route_goes_back_as_it_came() {
    let route = Route::read(APPROACH);
    assert_eq!(route.idents(), ["ALPHA", "BRAVO", "CHAR", "RW30", "DELTA"]);
    assert_eq!(route.legs(), route.given);
}

#[test]
fn a_changed_route_keeps_the_rest_of_its_link() {
    let mut route = Route::read(APPROACH);
    route.tokens.pop();
    let fragment = export_simulation_link_fragment(&route.tokens, &route.linked, 750).unwrap();
    let mut wanted = decode_fragment(&link(APPROACH)).unwrap();
    wanted.route.truncate(5);
    assert_eq!(decode_fragment(&fragment).unwrap(), wanted);
}

#[test]
fn another_first_fix_has_another_start() {
    let mut route = Route::read(APPROACH);
    route.tokens.remove(0);
    let fragment = export_simulation_link_fragment(&route.tokens, &route.linked, 750).unwrap();
    let mut wanted = decode_fragment(&link(APPROACH)).unwrap();
    wanted.route = route.legs();
    assert!(wanted.start.take().is_some());
    assert_eq!(decode_fragment(&fragment).unwrap(), wanted);
}

#[test]
fn a_chip_shows_what_the_link_says() {
    let route = Route::read(APPROACH);
    let altitudes: Vec<_> = route.tokens.iter().map(|t| t.altitude_ft).collect();
    assert_eq!(
        altitudes,
        [4_000, 3_000, 2_500, 830, 4_000]
            .map(|feet| Some((f64::from(feet) / 0.3048).round() as i32))
    );
    let hold = route.tokens[4].hold.unwrap();
    assert_eq!(hold.turn, HoldTurn::Left);
    let variation = approx_magnetic_variation_deg(41.8, -1.2);
    assert_ne!(variation, 0.0);
    assert_eq!(
        hold.inbound_course_deg,
        Some(magnetic_to_true_deg(120.0, variation))
    );
}

#[test]
fn a_change_touches_only_what_it_changes() {
    let mut route = Route::read(APPROACH);
    route.tokens[1].altitude_ft = Some(5_000);
    let mut wanted = route.given.clone();
    wanted[1].altitude = Some(Limit::At(Height {
        value: Milli::from_whole(5_000),
        unit: HeightUnit::Foot,
    }));
    assert_eq!(route.legs(), wanted);
}

#[test]
fn a_new_hold_takes_the_place_of_the_old_one() {
    let mut route = Route::read(APPROACH);
    route.tokens[4].hold = Some(HoldSpec {
        turn: HoldTurn::Right,
        leg_seconds: 90.0,
        inbound_course_deg: Some(45.0),
    });
    let legs = route.legs();
    assert_eq!(legs.len(), route.given.len());
    assert_eq!(legs[..6], route.given[..6]);
    let hold = legs.last().unwrap();
    assert_eq!(hold.turn, Some(TurnDirection::Right));
    assert_eq!(hold.course.map(|c| c.north), Some(North::True));
    assert!(matches!(hold.hold_length, Some(HoldLength::Time(t)) if t.seconds() == 90.0));

    route.tokens[4].hold = None;
    assert_eq!(route.legs(), route.given[..6]);
}

#[test]
fn without_its_predecessor_an_arc_becomes_a_straight_leg() {
    let mut route = Route::read(APPROACH);
    route.tokens.remove(1);
    let legs = route.legs();
    assert_eq!(legs[1].path, PathTerminator::Tf);
    assert_eq!(legs[1].centre, None);
    assert_eq!(legs[1].turn, None);
    assert_eq!(legs[1].altitude, route.given[2].altitude);
    assert_eq!(legs[2..], route.given[3..]);
}

#[test]
fn a_route_starts_with_an_initial_fix_and_has_only_one() {
    let mut route = Route::read(APPROACH);
    route.tokens.swap(0, 1);
    let legs = route.legs();
    let paths: Vec<_> = legs.iter().take(3).map(|leg| leg.path).collect();
    assert_eq!(
        paths,
        [PathTerminator::If, PathTerminator::Tf, PathTerminator::Tf]
    );
    assert_eq!(legs[1].altitude, route.given[0].altitude);
    assert_eq!(legs[1].speed, route.given[0].speed);
}

#[test]
fn a_leg_that_starts_at_its_fix_makes_no_second_chip() {
    let route = Route::read(
        "IF,ALPHA:41.7/-0.9;TF,BRAVO:41.75/-0.8;FM,BRAVO:41.75/-0.8,c90T;TF,CHAR:41.7/-0.7",
    );
    assert_eq!(route.idents(), ["ALPHA", "BRAVO", "CHAR"]);
    assert_eq!(route.legs(), route.given);
}

#[test]
fn the_legs_before_the_first_fix_stay_in_front() {
    let mut route = Route::read("VA,h90T,a600+;DF,ALPHA:41.7/-0.9;TF,BRAVO:41.75/-0.8");
    assert_eq!(route.idents(), ["ALPHA", "BRAVO"]);
    assert_eq!(route.legs(), route.given);
    route.tokens[1].fly_over = true;
    let mut wanted = route.given.clone();
    wanted[2].fly_over = true;
    assert_eq!(route.legs(), wanted);
}

#[test]
fn an_undo_after_a_second_link_keeps_the_first_one_whole() {
    let mut first = Route::read(APPROACH);
    let catalog = HubCatalog::new([]);
    let second = link("IF,X:10/10;TF,Y:11/11");
    let (_, linked) =
        import_simulation_link_fragment(&second, &mut first.next_id, &catalog).unwrap();
    first.linked.extend(linked);
    assert_eq!(first.legs(), first.given);
}
