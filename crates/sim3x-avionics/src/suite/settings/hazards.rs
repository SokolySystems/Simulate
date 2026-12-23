//! How the terrain and traffic alerts are set up.

use serde::{Deserialize, Serialize};

/// Which alerts of a kind are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sensitivity {
    /// None.
    Off,
    /// Warnings only.
    Low,
    /// Warnings, and the most pressing cautions.
    Medium,
    /// All of them.
    #[default]
    High,
}

/// How far under the aircraft terrain and obstacles are cautioned of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CautionElevation {
    /// 500 feet.
    Below500,
    /// 750 feet.
    Below750,
    /// 1000 feet.
    #[default]
    Below1000,
}

impl CautionElevation {
    /// The height, feet.
    #[must_use]
    pub const fn ft(self) -> f64 {
        match self {
            Self::Below500 => 500.0,
            Self::Below750 => 750.0,
            Self::Below1000 => 1_000.0,
        }
    }
}

/// How long before the aircraft reaches terrain the first alert may come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LookAhead {
    /// One minute.
    #[default]
    Seconds60,
    /// A minute and a half.
    Seconds90,
    /// Two minutes.
    Seconds120,
}

impl LookAhead {
    /// The time, seconds.
    #[must_use]
    pub const fn seconds(self) -> f64 {
        match self {
            Self::Seconds60 => 60.0,
            Self::Seconds90 => 90.0,
            Self::Seconds120 => 120.0,
        }
    }
}

/// The terrain alerts and the page that shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainSetup {
    /// Alerts are given at all.
    pub alerts: bool,
    /// How far under the aircraft they reach.
    pub caution: CautionElevation,
    /// How far ahead they look.
    pub look_ahead: LookAhead,
    /// Which alerts of the ground are given.
    pub ground: Sensitivity,
    /// Which alerts of obstacles are given.
    pub obstacles: Sensitivity,
    /// Which alerts of a high rate of descent are given.
    pub descent_rate: Sensitivity,
    /// The page shows the ground along the track from the side too.
    pub profile: bool,
}

impl Default for TerrainSetup {
    fn default() -> Self {
        Self {
            alerts: true,
            caution: CautionElevation::default(),
            look_ahead: LookAhead::default(),
            ground: Sensitivity::High,
            obstacles: Sensitivity::High,
            descent_rate: Sensitivity::High,
            profile: true,
        }
    }
}

/// The heights the traffic that is no threat yet is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AltitudeMode {
    /// All of it.
    Unrestricted,
    /// As far above as below, for flying level.
    #[default]
    Normal,
    /// More above, for climbing.
    Above,
    /// More below, for descending.
    Below,
}

impl AltitudeMode {
    /// Traffic `above_ft` higher than the aircraft is shown. A height that is not known is
    /// not held against it.
    #[must_use]
    pub fn shows(self, above_ft: Option<f64>) -> bool {
        const NEAR_FT: f64 = 2_700.0;
        const FAR_FT: f64 = 9_000.0;
        let heights = match self {
            Self::Unrestricted => return true,
            Self::Normal => -NEAR_FT..=NEAR_FT,
            Self::Above => -NEAR_FT..=FAR_FT,
            Self::Below => -FAR_FT..=NEAR_FT,
        };
        above_ft.is_none_or(|above| heights.contains(&above))
    }
}

/// The traffic alerts and the page that shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficSetup {
    /// Alerts are given.
    pub alerts: bool,
    /// The traffic page is among the pages.
    pub page: bool,
    /// The heights shown.
    pub altitude: AltitudeMode,
    /// The page names the aircraft.
    pub idents: bool,
    /// The page shows how the aircraft move seen from this one, not over the ground.
    pub relative_vectors: bool,
}

impl Default for TrafficSetup {
    fn default() -> Self {
        Self {
            alerts: true,
            page: true,
            altitude: AltitudeMode::Normal,
            idents: true,
            relative_vectors: false,
        }
    }
}

impl TrafficSetup {
    /// The setup in force. Without the page, nothing would say that the alerts are off or
    /// which heights are left out, so both are as they are at power-up.
    #[must_use]
    pub fn in_force(self) -> Self {
        if self.page {
            return self;
        }
        Self {
            alerts: true,
            altitude: AltitudeMode::Normal,
            ..self
        }
    }
}

/// Terrain and traffic alerts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HazardSetup {
    /// Of terrain, obstacles and the rate of descent.
    pub terrain: TerrainSetup,
    /// Of traffic.
    pub traffic: TrafficSetup,
}
