//! The ages of the broadcast.

use alloc::vec::Vec;

use super::{RadarLoop, Weather, WeatherGrid, WeatherProduct};
use crate::demo::Flier;

/// What the avionics keep of a broadcast in which everything is `minutes` old.
fn aged(minutes: f64) -> Weather {
    let mut flier = Flier::touring();
    let weather = flier.weather.as_mut().unwrap();
    for product in WeatherProduct::ALL {
        assert!(weather.age_min(product).is_some(), "{product:?}");
    }
    weather.each_age(|_, age| {
        *age = minutes;
        true
    });
    flier.fly(0.2);
    flier.suite.sensed.weather.clone().unwrap()
}

#[test]
fn every_product_is_taken_away_when_it_expires() {
    for product in WeatherProduct::ALL {
        let limit = product.expires_min();
        assert_eq!(aged(limit - 1.0).age_min(product), Some(limit - 1.0));
        assert_eq!(aged(limit + 1.0).age_min(product), None, "{product:?}");
    }
}

#[test]
fn the_radar_keeps_an_hour_of_pictures_apart_from_each_other() {
    let mut radar = RadarLoop::default();
    // A picture each five minutes, for two hours.
    for _ in 0..24 {
        radar.each_age(|age| {
            *age += 5.0;
            true
        });
        radar.receive(WeatherGrid::default());
    }
    let ages: Vec<f64> = radar.before.iter().map(|picture| picture.age_min).collect();
    assert_eq!(radar.newest.unwrap().age_min, 0.0);
    assert_eq!(ages.len(), 4);
    let apart = ages.iter().zip(ages.iter().skip(1));
    assert!(apart.clone().all(|(a, b)| b - a >= 15.0), "{ages:?}");
    assert!(ages.last().unwrap() >= &45.0, "{ages:?}");
}

#[test]
fn a_product_is_old_when_more_than_half_of_its_time_is_over() {
    let limits = WeatherProduct::ALL.map(|product| (product, product.expires_min() / 2.0));
    for (product, half) in limits {
        assert!(!product.is_old(half), "{product:?}");
        assert!(product.is_old(half + 0.1), "{product:?}");
    }
    assert_eq!(WeatherProduct::RegionalRadar.expires_min(), 75.0);
    assert_eq!(WeatherProduct::Metar.expires_min(), 8.0 * 60.0);
}

#[test]
fn echoes_are_sorted_into_the_levels_of_the_broadcast() {
    let levels = [4.9, 5.0, 19.9, 20.0, 30.0, 40.0, 45.0, 50.0, 55.0, 70.0];
    let sorted = levels.map(WeatherGrid::radar_level);
    assert_eq!(sorted, [0, 1, 1, 2, 3, 4, 5, 6, 7, 7]);
}
