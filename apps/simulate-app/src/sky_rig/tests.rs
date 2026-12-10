use super::*;

#[test]
fn the_sky_draws_the_sun_and_moon_where_the_dynamics_have_them() {
    use sim_orbital::NaifId;

    let flight = Flight::new().expect("flight");
    let observer = flight.vehicle_state().position_ecef;
    let strict = CelestialClock::evaluate_strict_with_ephemeris(
        &flight.celestial_observer_adapter(),
        ReferenceBody::Earth,
        observer,
        1_782_864_000.0,
    )
    .expect("SPK sight evaluation on Earth ITRF93 succeeds without fallback");
    assert!(!strict.used_analytic_fallback);

    let mut rig = SkyRig::new();
    let sky = rig.evaluate(&flight, observer, 1_782_864_000.0);
    let dynamics = |body| {
        flight
            .dynamics_direction_fixed(body, observer)
            .expect("inside the built-in kernels")
    };

    // The sky shows the Sun where its light arrives from, 20 arc-seconds behind where
    // the ephemeris puts it by the aberration of light.
    let sun_apart = dynamics(NaifId::SUN).angle_between(sky.environment.sun.direction_fixed);
    assert!(
        sun_apart.to_degrees() < 0.01,
        "the sky's Sun is {} degrees from the dynamics'",
        sun_apart.to_degrees()
    );
    let moon = sky.bodies.and_then(|bodies| bodies.moon).expect("a Moon");
    let moon_apart = dynamics(NaifId::MOON).angle_between(moon.direction_ecef);
    assert!(
        moon_apart.to_degrees() < 0.001,
        "the sky's Moon is {} degrees from the dynamics'",
        moon_apart.to_degrees()
    );
}

#[test]
fn srgb_encoding_matches_the_transfer_function_and_clamps() {
    assert_eq!(srgb_encode(0.0), 0.0);
    assert!((srgb_encode(0.002) - 0.025_84).abs() < 1e-5);
    assert!((srgb_encode(0.214_041) - 0.5).abs() < 1e-4);
    assert!((srgb_encode(1.0) - 1.0).abs() < 1e-6);
    assert_eq!(srgb_encode(4.0), 1.0);
    assert_eq!(srgb_encode(-1.0), 0.0);
    assert_eq!(srgb_encode(f32::NAN), 0.0);
}

#[test]
fn sky_follows_the_flight_and_refreshes_stars_on_the_first_frame() {
    let flight = Flight::new().expect("free flight");
    let mut rig = SkyRig::new();
    assert_eq!(rig.cycle(Step::Next), SkyTimeMode::LiveUtc);
    assert_eq!(rig.cycle(Step::Prev), SkyTimeMode::Auto);
    let observer = flight.vehicle_state().position_ecef;
    let first = rig.evaluate(&flight, observer, 1_782_864_000.0);
    assert!((first.environment.sun.direction_fixed.length() - 1.0).abs() < 1e-6);
    let stars = first.bodies.and_then(|c| c.stars).map_or(0, <[_]>::len);
    assert!(stars > 1_000, "naked-eye starfield, got {stars}");
    let second = rig.evaluate(&flight, observer, 1_782_864_000.5);
    assert!(second.bodies.is_some_and(|c| c.stars.is_none()));
}

#[test]
fn apollo_1969_loads_a_kernel_pack_for_1969_lunar_and_reentry_epochs() {
    use sim_orbital::NaifId;

    let mut flight = Flight::new().expect("flight");
    flight
        .select(Some(ScenarioProfile::Apollo11LunarLanding))
        .expect("apollo 11 landing");
    let observer = flight.vehicle_state().position_ecef;
    let sun_from_moon = flight
        .dynamics_direction_fixed(NaifId::SUN, observer)
        .expect("1969 kernel pack covers Apollo 11 landing");
    let earth_from_moon = flight
        .dynamics_direction_fixed(NaifId::EARTH, observer)
        .expect("1969 kernel pack covers Earth from Tranquility Base");
    assert!((sun_from_moon.length() - 1.0).abs() < 1e-12);
    assert!((earth_from_moon.length() - 1.0).abs() < 1e-12);

    let mut rig = SkyRig::new();
    let sky = rig.evaluate(&flight, observer, 0.0);
    let sun_apart = sun_from_moon.angle_between(sky.environment.sun.direction_fixed);
    assert!(
        sun_apart.to_degrees() < 0.01,
        "the 1969 lunar Sun is {} degrees from the sky's",
        sun_apart.to_degrees()
    );

    flight
        .select(Some(ScenarioProfile::Apollo11CapsuleReentry))
        .expect("apollo 11 reentry");
    let reentry_obs = flight.vehicle_state().position_ecef;
    assert!(
        flight
            .dynamics_direction_fixed(NaifId::SUN, reentry_obs)
            .is_some()
    );
}

#[test]
fn out_of_coverage_epoch_returns_explicit_error_and_triggers_analytic_fallback() {
    let flight = Flight::new().expect("flight");
    let observer = flight.vehicle_state().position_ecef;
    let out_of_coverage_utc_s = 500_000_000.0; // 1985-11-05 UTC (outside 1969 & 2026-2027 kernels)

    let strict_err = CelestialClock::evaluate_strict_with_ephemeris(
        &flight.celestial_observer_adapter(),
        ReferenceBody::Earth,
        observer,
        out_of_coverage_utc_s,
    )
    .expect_err("1985 epoch must be rejected by strict SPK sight evaluation");
    assert!(
        format!("{strict_err:?}").contains("OutOfCoverage"),
        "expected OutOfCoverage, got {strict_err:?}"
    );

    let mut clock = CelestialClock::new();
    let fallback_frame = clock.evaluate_with_ephemeris(
        &flight.celestial_observer_adapter(),
        SkyTimeMode::LiveUtc,
        ReferenceBody::Earth,
        observer,
        0.0,
        None,
        out_of_coverage_utc_s,
    );
    assert!(
        fallback_frame.used_analytic_fallback,
        "out-of-coverage epoch must explicitly record analytic fallback"
    );
    assert!((fallback_frame.sun_direction_fixed.length() - 1.0).abs() < 1e-6);
}
