use sim_geo::{Geodetic, UtcTime};

/// Broad cloud genus, which selects the raymarcher's density profile and noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloudKind {
    /// Flat layered cloud (stratus, altostratus).
    Stratiform,
    /// Heaped convective cloud (cumulus, towering cumulus).
    Cumuliform,
    /// Deep convection (cumulonimbus).
    Convective,
    /// High ice cloud (cirrus).
    Cirriform,
}

/// The weather-map value a volumetric cloud renderer reads for one column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudSample {
    /// Fraction of the column covered, 0 (clear) to 1 (overcast).
    pub coverage: f32,
    /// Cloud base above the ellipsoid / MSL, metres.
    pub base_m: f32,
    /// Cloud top above the ellipsoid / MSL, metres.
    pub top_m: f32,
    /// Cloud genus.
    pub kind: CloudKind,
}

/// Rich multi-layer cloud sample for volumetric raymarching, microphysics, and
/// optical attenuation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudLayerSample {
    /// Core layer bounds, coverage, and genus.
    pub layer: CloudSample,
    /// Peak cloud water / ice density inside the layer, `kg/m³`.
    pub density_kg_m3: f32,
    /// Frozen fraction (`0.0` pure liquid, `1.0` pure ice).
    pub ice_fraction: f32,
    /// Active precipitation shaft intensity beneath this layer (`0.0..=1.0`).
    pub precipitation_shaft: f32,
    /// Storm-base optical darkness factor (`0.0..=1.0`).
    pub darkness: f32,
}

impl CloudLayerSample {
    /// Wraps a simple [`CloudSample`] with representative physical defaults.
    #[must_use]
    pub const fn from_sample(layer: CloudSample) -> Self {
        let (density_kg_m3, ice_fraction) = match layer.kind {
            CloudKind::Stratiform => (0.000_25, 0.1),
            CloudKind::Cumuliform => (0.000_55, 0.2),
            CloudKind::Convective => (0.001_40, 0.45),
            CloudKind::Cirriform => (0.000_08, 1.0),
        };
        Self {
            layer,
            density_kg_m3,
            ice_fraction,
            precipitation_shaft: 0.0,
            darkness: 0.0,
        }
    }
}

/// Cloud coverage over the globe. Decoded weather (METAR/TAF layers, GRIB /
/// NWP cloud fields, convective cells) implements this so rendering and
/// weather never diverge.
pub trait CloudField {
    /// The dominant cloud layer over `position` at `utc`, or `None` for clear sky.
    fn sample(&self, position: &Geodetic, utc: UtcTime) -> Option<CloudSample>;

    /// All active cloud layers over `position` at `utc` from lowest to highest.
    fn sample_layers(&self, position: &Geodetic, utc: UtcTime) -> Vec<CloudLayerSample> {
        self.sample(position, utc)
            .into_iter()
            .map(CloudLayerSample::from_sample)
            .collect()
    }
}

/// No cloud anywhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClearSky;

impl CloudField for ClearSky {
    fn sample(&self, _position: &Geodetic, _utc: UtcTime) -> Option<CloudSample> {
        None
    }

    fn sample_layers(&self, _position: &Geodetic, _utc: UtcTime) -> Vec<CloudLayerSample> {
        Vec::new()
    }
}
