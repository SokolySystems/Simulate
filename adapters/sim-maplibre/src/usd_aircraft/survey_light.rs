//! A photo comparison must not borrow the previous installation's lighting.
//! This module is enabled only by the native survey feature. It binds a set
//! of three lighting tables to the surfaces in their actual draw order.

use sha2::{Digest, Sha256};

use super::{UsdAircraftAsset, UsdMeshPart, cabin_light, gloss, occlusion};
use crate::MapAdapterError;

fn signature(parts: &[UsdMeshPart], tail: &str, data: &[u8]) -> [u8; 32] {
    let mut sum = Sha256::new();
    sum.update(b"sim-maplibre/survey-light/1");
    sum.update(tail.len().to_le_bytes());
    sum.update(tail);
    sum.update(parts.len().to_le_bytes());
    for part in parts {
        sum.update(part.prim_path.len().to_le_bytes());
        sum.update(&part.prim_path);
        let desc = format!("{:?} {:?} {:?}", part.role, part.detail, part.material);
        sum.update(desc.len().to_le_bytes());
        sum.update(desc);
        sum.update(bytemuck::bytes_of(&part.rest_to_aircraft.to_cols_array()));
        sum.update(part.vertices.len().to_le_bytes());
        for vertex in &part.vertices {
            sum.update(bytemuck::bytes_of(&vertex.position));
            sum.update(bytemuck::bytes_of(&vertex.normal));
        }
        sum.update(part.indices.len().to_le_bytes());
        sum.update(bytemuck::cast_slice(&part.indices));
    }
    sum.update(data);
    sum.finalize().into()
}

fn section(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (prefix, rest) = bytes.split_first_chunk::<4>()?;
    rest.split_at_checked(usize::try_from(u32::from_le_bytes(*prefix)).ok()?)
}

fn mismatch() -> MapAdapterError {
    MapAdapterError::OpenUsd {
        detail: "survey lighting does not match this aircraft, rebuild from this package".into(),
    }
}

impl UsdAircraftAsset {
    /// Load the measured livery with its own survey bake. An edited cabin,
    /// another tail, an incomplete bake or altered table is an error.
    pub fn from_survey_livery(
        pack: &sim_pack::LoadedSyspack,
        tail: &str,
        bytes: &[u8],
    ) -> Result<Self, MapAdapterError> {
        let mut model = Self::from_syspack_livery(pack, tail)?;
        let (proof, data) = bytes.split_first_chunk::<32>().ok_or_else(mismatch)?;
        if proof != &signature(model.parts(), tail, data) {
            return Err(mismatch());
        }
        let (ao, rest) = section(data).ok_or_else(mismatch)?;
        let (light, atlas) = section(rest).ok_or_else(mismatch)?;
        if !occlusion::apply_baked(&mut model.parts, ao)
            || !cabin_light::apply(&mut model.parts, light)
        {
            return Err(mismatch());
        }
        model.gloss = Some(gloss::Field::surveyed(atlas, model.parts()).ok_or_else(mismatch)?);
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use sim_pack::{DirectoryPackageSource, LoadedSyspack};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    #[ignore = "write SIMULATE_C172_SURVEY_LIGHT for the specified directory package"]
    fn trace_survey_candidate() -> TestResult {
        let pack = LoadedSyspack::load(&DirectoryPackageSource::new(std::env::var(
            "SIMULATE_C172_PACKAGE",
        )?))?;
        let tail = std::env::var("SIMULATE_C172_TAIL")?;
        let target = std::env::var("SIMULATE_C172_SURVEY_LIGHT")?;
        assert_eq!(pack.manifest().id, "c172s");
        assert!(matches!(tail.as_str(), "n642sp" | "n172sp"));
        let mut asset = UsdAircraftAsset::from_syspack_livery(&pack, &tail)?;
        occlusion::bake(&mut asset.parts);
        let ao = occlusion::baked_table_compact(asset.parts());
        let (light, field) = cabin_light::bake::tables(asset.parts());
        let mut data = Vec::new();
        for block in [ao, light] {
            data.extend_from_slice(&u32::try_from(block.len())?.to_le_bytes());
            data.extend_from_slice(&block);
        }
        data.extend_from_slice(&field);
        let mut bytes = signature(asset.parts(), &tail, &data).to_vec();
        bytes.extend_from_slice(&data);
        drop(asset);
        let replay = UsdAircraftAsset::from_survey_livery(&pack, &tail, &bytes)?;
        assert_eq!(
            replay.gloss.as_ref().map(|g| g.atlas().as_slice()),
            Some(field.as_slice())
        );
        std::fs::File::create_new(target)?.write_all(&bytes)?;
        Ok(())
    }

    #[test]
    fn rejects_stale_and_partial_data() -> TestResult {
        let tail = "n642sp";
        let asset = UsdAircraftAsset::embedded_n642sp()?;
        let first = signature(asset.parts(), tail, b"x");
        assert_ne!(first, signature(asset.parts(), "n172sp", b"x"));
        assert_ne!(first, signature(asset.parts(), tail, b"y"));
        let mut parts = asset.parts().to_vec();
        let part = parts
            .iter_mut()
            .find(|p| !p.vertices.is_empty())
            .ok_or("no mesh")?;
        part.vertices.first_mut().ok_or("missing vertex")?.position = [0.25, 1.0, 2.0];
        assert_ne!(first, signature(&parts, tail, b"x"));
        assert_eq!(section(&[4, 0, 0]), None);
        assert_eq!(section(&[4, 0, 0, 0, 1, 2, 3]), None);
        Ok(())
    }
}
