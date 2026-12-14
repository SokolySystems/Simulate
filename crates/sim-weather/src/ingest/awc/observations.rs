//! Decode independent station reports. A malformed or stale station must not
//! suppress a usable observation elsewhere in the same bounding box.

use sim_geo::Geodetic;

use super::AwcMetar;
use crate::assimilation::horizontal_distance_m;
use crate::{WeatherError, WeatherFeedBundle};

const MAX_AGE_S: i64 = 7_200;

/// Simulator-side geographic selection and feed bundle conversions for [`AwcMetar`].
pub trait AwcMetarSimExt: Sized {
    /// Chooses the nearest fresh observation from an AWC METAR response,
    /// preferring the newer report when a station has multiple entries.
    fn nearest_from_json(
        data: &[u8],
        pos: &Geodetic,
        now_utc_s: i64,
    ) -> Result<Option<Self>, WeatherError>;

    /// Horizontal distance to the observation site in metres.
    fn distance_m(&self, pos: &Geodetic) -> f64;

    /// Uses the station cloud assimilation radius and tolerates five minutes of clock skew.
    fn is_current_near(&self, pos: &Geodetic, now_utc_s: i64) -> bool;

    /// Builds a surface-observation-only feed. Unreported products remain empty.
    fn into_feed(self) -> WeatherFeedBundle;
}

impl AwcMetarSimExt for AwcMetar {
    fn nearest_from_json(
        data: &[u8],
        pos: &Geodetic,
        now_utc_s: i64,
    ) -> Result<Option<Self>, WeatherError> {
        let raw_rows: Vec<serde_json::Value> =
            serde_json::from_slice(data).map_err(|e| WeatherError::Json(e.to_string()))?;
        let positioned: Vec<serde_json::Value> = raw_rows
            .into_iter()
            .filter(|row| {
                row.get("lat").and_then(serde_json::Value::as_f64).is_some()
                    && row.get("lon").and_then(serde_json::Value::as_f64).is_some()
            })
            .collect();
        let filtered_json =
            serde_json::to_vec(&positioned).map_err(|e| WeatherError::Json(e.to_string()))?;
        let rows = airmass_awc::parse_metars_json(&filtered_json)
            .map_err(|e| WeatherError::Json(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter(|m| m.is_current_near(pos, now_utc_s))
            .min_by(|a, b| {
                a.distance_m(pos)
                    .total_cmp(&b.distance_m(pos))
                    .then_with(|| b.obs_time.cmp(&a.obs_time))
                    .then_with(|| a.icao_id.cmp(&b.icao_id))
            }))
    }

    fn distance_m(&self, pos: &Geodetic) -> f64 {
        horizontal_distance_m(pos, self.lat, self.lon)
    }

    fn is_current_near(&self, pos: &Geodetic, now_utc_s: i64) -> bool {
        self.obs_time > 0
            && (-300..MAX_AGE_S).contains(&now_utc_s.saturating_sub(self.obs_time))
            && self.distance_m(pos) <= 90_000.0
    }

    fn into_feed(self) -> WeatherFeedBundle {
        WeatherFeedBundle {
            schema_version: 1,
            source_id: "awc-metar".to_owned(),
            issued_utc_s: self.obs_time,
            valid_until_utc_s: self.obs_time.saturating_add(MAX_AGE_S),
            metars: vec![self],
            nwp_cubes: Vec::new(),
            tafs: Vec::new(),
            pireps: Vec::new(),
            sigmets: Vec::new(),
            airmets: Vec::new(),
            wind_temps: Vec::new(),
            radar_mosaics: Vec::new(),
            storm_cells: Vec::new(),
            notams: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metar_radius_includes_nearby_stations_across_a_pole() -> Result<(), WeatherError> {
        let pos = Geodetic::from_degrees(-89.8, 0.0, 0.0);
        let report = AwcMetar::nearest_from_json(
            br#"[{"icaoId":"TEST","lat":-89.8,"lon":180,"obsTime":9700,"rawOb":"Polar"}]"#,
            &pos,
            10_000,
        )?;
        assert!(report.is_some_and(|m| (44_500.0..44_600.0).contains(&m.distance_m(&pos))));
        Ok(())
    }

    #[test]
    fn nearest_metar_ignores_bad_rows_and_wraps_the_dateline() -> Result<(), WeatherError> {
        let pos = Geodetic::from_degrees(10.0, 179.99, 40.0);
        let rows = br#"[
            {"icaoId":"FAIL","obsTime":10000,"rawOb":"No coordinates"},
            {"icaoId":"FAIL","lat":10,"lon":179.99,"obsTime":10000,"rawOb":"Bad","temp":377},
            {"icaoId":"FAR","lat":10,"lon":179.50,"obsTime":10000,"rawOb":"Far"},
            {"icaoId":"NEAR","lat":10,"lon":-179.99,"obsTime":9000,"rawOb":"Older"},
            {"icaoId":"NEAR","lat":10,"lon":-179.99,"obsTime":9600,"rawOb":"Recent",
             "wdir":"VRB","wspd":3,"visib":4.5,"clouds":[{"cover":"SCT","base":1500,"type":"CB"}]}
        ]"#;
        let report = AwcMetar::nearest_from_json(rows, &pos, 10_000)?;
        let Some(m) = report else {
            return Err(WeatherError::Json("no recent station".into()));
        };
        assert_eq!(m.raw_ob, "Recent");
        assert_eq!(m.wdir, None);
        let surface = crate::assimilation::assimilate_metars(core::slice::from_ref(&m), &pos);
        assert!(surface.is_some_and(|s| s.wind_ned_m_s.is_none()));
        assert_eq!(m.visib.as_deref(), Some("4.5"));
        assert_eq!(
            m.clouds.first().and_then(|c| c.cloud_type.as_deref()),
            Some("CB")
        );
        assert!(AwcMetar::nearest_from_json(rows, &pos, 20_000)?.is_none());
        assert!(AwcMetar::nearest_from_json(rows, &pos, 100)?.is_none());
        assert!(
            AwcMetar::nearest_from_json(rows, &Geodetic::from_degrees(0.0, 0.0, 0.0), 10_000)?
                .is_none()
        );
        assert!(AwcMetar::nearest_from_json(b"bad", &pos, 10_000).is_err());
        Ok(())
    }
}
