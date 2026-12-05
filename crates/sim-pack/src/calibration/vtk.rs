//! Zero-dependency VTK XML `PolyData` (`.vtp`) exporter for [`DesignPerformanceReport`].

use std::io::Write;

use crate::PackError;
use crate::calibration::results::DesignPerformanceReport;

struct EnvelopePoint {
    coords: [f64; 3],
    airspeed_kt: f64,
    altitude_ft: f64,
    roc_fpm: f64,
    fuel_flow_gph: f64,
    specific_range_nm_per_gal: f64,
    lift_to_drag: f64,
    range_nm: f64,
    payload_kg: f64,
    series_id: f64,
}

/// Writes climb, cruise, glide, and payload-range performance envelopes as VTK `PolyData` XML (`.vtp`).
///
/// Each envelope series is tagged by `series_id` (`0` = climb profile, `1` = cruise polar,
/// `2` = idle glide polar, `3` = payload-range corners) with scalar arrays on every vertex.
pub fn write_design_performance_vtp<W: Write>(
    report: &DesignPerformanceReport,
    writer: &mut W,
) -> Result<(), PackError> {
    let (points, polylines) = collect_points_and_polylines(report);
    if points.is_empty() {
        return Err(PackError::VtkExport {
            detail: "design performance report contains no envelope points".to_owned(),
        });
    }
    write_header(points.len(), polylines.len(), writer)?;
    write_coords(&points, writer)?;
    write_verts(points.len(), writer)?;
    write_polylines(&polylines, writer)?;
    write_point_data(&points, writer)?;
    write_footer(writer)?;
    Ok(())
}

fn collect_points_and_polylines(
    report: &DesignPerformanceReport,
) -> (Vec<EnvelopePoint>, Vec<Vec<usize>>) {
    let mut points = Vec::new();
    let mut polylines = Vec::new();
    push_climb_points(&report.climb_profile, &mut points, &mut polylines);
    push_cruise_points(&report.cruise_polar, &mut points, &mut polylines);
    push_glide_points(&report.glide_polar, &mut points, &mut polylines);
    push_payload_range_points(&report.payload_range, &mut points, &mut polylines);
    (points, polylines)
}

fn push_climb_points(
    climb: &[crate::calibration::results::DesignClimbPoint],
    points: &mut Vec<EnvelopePoint>,
    polylines: &mut Vec<Vec<usize>>,
) {
    let start = points.len();
    for pt in climb {
        points.push(EnvelopePoint {
            coords: [pt.ktas, pt.pressure_alt_ft, pt.roc_fpm],
            airspeed_kt: pt.ktas,
            altitude_ft: pt.pressure_alt_ft,
            roc_fpm: pt.roc_fpm,
            fuel_flow_gph: 0.0,
            specific_range_nm_per_gal: 0.0,
            lift_to_drag: 0.0,
            range_nm: 0.0,
            payload_kg: 0.0,
            series_id: 0.0,
        });
    }
    push_polyline_range(start, points.len(), polylines);
}

fn push_cruise_points(
    cruise: &[crate::calibration::results::DesignCruisePoint],
    points: &mut Vec<EnvelopePoint>,
    polylines: &mut Vec<Vec<usize>>,
) {
    let start = points.len();
    for pt in cruise {
        points.push(EnvelopePoint {
            coords: [pt.ktas, pt.pressure_alt_ft, pt.specific_range_nm_per_gal],
            airspeed_kt: pt.ktas,
            altitude_ft: pt.pressure_alt_ft,
            roc_fpm: 0.0,
            fuel_flow_gph: pt.fuel_flow_gph,
            specific_range_nm_per_gal: pt.specific_range_nm_per_gal,
            lift_to_drag: 0.0,
            range_nm: pt.range_45min_res_nm,
            payload_kg: 0.0,
            series_id: 1.0,
        });
    }
    push_polyline_range(start, points.len(), polylines);
}

fn push_glide_points(
    glide: &[crate::calibration::results::GlideSample],
    points: &mut Vec<EnvelopePoint>,
    polylines: &mut Vec<Vec<usize>>,
) {
    let start = points.len();
    for pt in glide {
        points.push(EnvelopePoint {
            coords: [pt.kcas, 0.0, pt.lift_to_drag],
            airspeed_kt: pt.kcas,
            altitude_ft: 0.0,
            roc_fpm: 0.0,
            fuel_flow_gph: 0.0,
            specific_range_nm_per_gal: 0.0,
            lift_to_drag: pt.lift_to_drag,
            range_nm: 0.0,
            payload_kg: 0.0,
            series_id: 2.0,
        });
    }
    push_polyline_range(start, points.len(), polylines);
}

fn push_payload_range_points(
    payload_range: &[crate::calibration::results::PayloadRangePoint],
    points: &mut Vec<EnvelopePoint>,
    polylines: &mut Vec<Vec<usize>>,
) {
    let start = points.len();
    for pt in payload_range {
        points.push(EnvelopePoint {
            coords: [pt.cruise_ktas, pt.range_45min_res_nm, pt.payload_kg],
            airspeed_kt: pt.cruise_ktas,
            altitude_ft: 0.0,
            roc_fpm: 0.0,
            fuel_flow_gph: 0.0,
            specific_range_nm_per_gal: 0.0,
            lift_to_drag: 0.0,
            range_nm: pt.range_45min_res_nm,
            payload_kg: pt.payload_kg,
            series_id: 3.0,
        });
    }
    push_polyline_range(start, points.len(), polylines);
}

fn push_polyline_range(start: usize, end: usize, polylines: &mut Vec<Vec<usize>>) {
    if end.saturating_sub(start) >= 2 {
        polylines.push((start..end).collect());
    }
}

fn map_io(err: std::io::Error) -> PackError {
    PackError::VtkExport {
        detail: err.to_string(),
    }
}

fn write_header<W: Write>(
    point_count: usize,
    line_count: usize,
    writer: &mut W,
) -> Result<(), PackError> {
    writeln!(writer, "<?xml version=\"1.0\"?>").map_err(map_io)?;
    writeln!(
        writer,
        "<VTKFile type=\"PolyData\" version=\"0.1\" byte_order=\"LittleEndian\">"
    )
    .map_err(map_io)?;
    writeln!(writer, "  <PolyData>").map_err(map_io)?;
    writeln!(
        writer,
        "    <Piece NumberOfPoints=\"{point_count}\" NumberOfVerts=\"{point_count}\" NumberOfLines=\"{line_count}\" NumberOfStrips=\"0\" NumberOfPolys=\"0\">"
    )
    .map_err(map_io)
}

fn write_footer<W: Write>(writer: &mut W) -> Result<(), PackError> {
    writeln!(writer, "    </Piece>").map_err(map_io)?;
    writeln!(writer, "  </PolyData>").map_err(map_io)?;
    writeln!(writer, "</VTKFile>").map_err(map_io)
}

fn write_coords<W: Write>(points: &[EnvelopePoint], writer: &mut W) -> Result<(), PackError> {
    writeln!(writer, "      <Points>").map_err(map_io)?;
    writeln!(
        writer,
        "        <DataArray type=\"Float64\" Name=\"Points\" NumberOfComponents=\"3\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    for pt in points {
        let [x, y, z] = pt.coords;
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Err(PackError::VtkExport {
                detail: "non-finite coordinate in design performance report".to_owned(),
            });
        }
        writeln!(writer, "          {x:.12e} {y:.12e} {z:.12e}").map_err(map_io)?;
    }
    writeln!(writer, "        </DataArray>").map_err(map_io)?;
    writeln!(writer, "      </Points>").map_err(map_io)
}

fn write_verts<W: Write>(count: usize, writer: &mut W) -> Result<(), PackError> {
    writeln!(writer, "      <Verts>").map_err(map_io)?;
    writeln!(
        writer,
        "        <DataArray type=\"Int32\" Name=\"connectivity\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    write!(writer, "         ").map_err(map_io)?;
    for idx in 0..count {
        write!(writer, " {idx}").map_err(map_io)?;
    }
    writeln!(writer).map_err(map_io)?;
    writeln!(writer, "        </DataArray>").map_err(map_io)?;
    writeln!(
        writer,
        "        <DataArray type=\"Int32\" Name=\"offsets\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    write!(writer, "         ").map_err(map_io)?;
    for idx in 1..=count {
        write!(writer, " {idx}").map_err(map_io)?;
    }
    writeln!(writer).map_err(map_io)?;
    writeln!(writer, "        </DataArray>").map_err(map_io)?;
    writeln!(writer, "      </Verts>").map_err(map_io)
}

fn write_polylines<W: Write>(polylines: &[Vec<usize>], writer: &mut W) -> Result<(), PackError> {
    writeln!(writer, "      <Lines>").map_err(map_io)?;
    writeln!(
        writer,
        "        <DataArray type=\"Int32\" Name=\"connectivity\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    for line in polylines {
        write!(writer, "         ").map_err(map_io)?;
        for idx in line {
            write!(writer, " {idx}").map_err(map_io)?;
        }
        writeln!(writer).map_err(map_io)?;
    }
    writeln!(writer, "        </DataArray>").map_err(map_io)?;
    writeln!(
        writer,
        "        <DataArray type=\"Int32\" Name=\"offsets\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    write!(writer, "         ").map_err(map_io)?;
    let mut offset = 0usize;
    for line in polylines {
        offset = offset.saturating_add(line.len());
        write!(writer, " {offset}").map_err(map_io)?;
    }
    writeln!(writer).map_err(map_io)?;
    writeln!(writer, "        </DataArray>").map_err(map_io)?;
    writeln!(writer, "      </Lines>").map_err(map_io)
}

fn write_point_data<W: Write>(points: &[EnvelopePoint], writer: &mut W) -> Result<(), PackError> {
    writeln!(writer, "      <PointData Scalars=\"series_id\">").map_err(map_io)?;
    write_scalar_field(writer, "airspeed_kt", points.iter().map(|p| p.airspeed_kt))?;
    write_scalar_field(writer, "altitude_ft", points.iter().map(|p| p.altitude_ft))?;
    write_scalar_field(writer, "roc_fpm", points.iter().map(|p| p.roc_fpm))?;
    write_scalar_field(
        writer,
        "fuel_flow_gph",
        points.iter().map(|p| p.fuel_flow_gph),
    )?;
    write_scalar_field(
        writer,
        "specific_range_nm_per_gal",
        points.iter().map(|p| p.specific_range_nm_per_gal),
    )?;
    write_scalar_field(
        writer,
        "lift_to_drag",
        points.iter().map(|p| p.lift_to_drag),
    )?;
    write_scalar_field(writer, "range_nm", points.iter().map(|p| p.range_nm))?;
    write_scalar_field(writer, "payload_kg", points.iter().map(|p| p.payload_kg))?;
    write_scalar_field(writer, "series_id", points.iter().map(|p| p.series_id))?;
    writeln!(writer, "      </PointData>").map_err(map_io)
}

fn write_scalar_field<W: Write>(
    writer: &mut W,
    name: &str,
    values: impl Iterator<Item = f64>,
) -> Result<(), PackError> {
    writeln!(
        writer,
        "        <DataArray type=\"Float64\" Name=\"{name}\" NumberOfComponents=\"1\" format=\"ascii\">"
    )
    .map_err(map_io)?;
    write!(writer, "         ").map_err(map_io)?;
    for value in values {
        if !value.is_finite() {
            return Err(PackError::VtkExport {
                detail: format!("non-finite scalar in {name}"),
            });
        }
        write!(writer, " {value:.12e}").map_err(map_io)?;
    }
    writeln!(writer).map_err(map_io)?;
    writeln!(writer, "        </DataArray>").map_err(map_io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AirspeedEnvelope;
    use crate::calibration::results::{
        DesignClimbPoint, DesignCruisePoint, GlideSample, PayloadRangePoint, ReferenceGeometry,
    };

    fn sample_airspeed_envelope() -> AirspeedEnvelope {
        AirspeedEnvelope {
            type_designator: "C172".to_owned(),
            reference_document: "Test".to_owned(),
            reference_mass_kg: 1111.0,
            positive_limit_g: 3.8,
            negative_limit_g: -1.52,
            vs0_kt: 40.0,
            vs1_kt: 48.0,
            vfe_kt: 85.0,
            vfe_takeoff_kt: None,
            vr_kt: None,
            vx_kt: Some(62.0),
            vy_kt: Some(74.0),
            vg_kt: Some(68.0),
            va_ref_kt: Some(99.0),
            vref_kt: None,
            vno_kt: 129.0,
            vne_kt: 163.0,
        }
    }

    fn sample_design_report() -> DesignPerformanceReport {
        DesignPerformanceReport {
            package_id: "test-c172".to_owned(),
            package_name: "Test C172".to_owned(),
            empty_mass_kg: 760.0,
            usable_fuel_kg: 140.0,
            usable_fuel_gal: 51.0,
            nominal_payload_kg: 211.0,
            reference_gross_mass_kg: 1111.0,
            vs0_kcas: 40.0,
            vs1_kcas: 48.0,
            vx_kcas: 62.0,
            max_climb_angle_deg: 7.5,
            vy_kcas: 74.0,
            sea_level_roc_fpm: 730.0,
            vg_kcas: 68.0,
            max_lift_to_drag: 9.1,
            glide_nm_per_1000ft: 1.5,
            va_kcas: 99.0,
            max_level_speed_sl_ktas: 122.0,
            service_ceiling_ft: 14500.0,
            absolute_ceiling_ft: 15800.0,
            climb_profile: vec![DesignClimbPoint {
                pressure_alt_ft: 0.0,
                kcas: 74.0,
                ktas: 74.0,
                roc_fpm: 730.0,
                climb_angle_deg: 5.5,
                gradient_ft_per_nm: 590.0,
            }],
            cruise_polar: vec![DesignCruisePoint {
                label: "Cruise".to_owned(),
                pressure_alt_ft: 4000.0,
                throttle_cmd: 0.75,
                rpm: 2450.0,
                ktas: 108.0,
                fuel_flow_gph: 7.2,
                fuel_flow_kg_h: 19.6,
                direct_engine_fuel_flow: true,
                specific_range_nm_per_gal: 15.0,
                specific_range_nm_per_kg: 5.5,
                endurance_45min_res_hr: 5.0,
                range_45min_res_nm: 540.0,
                range_no_res_nm: 620.0,
                shaft_power_kw: Some(85.0),
                thrust_n: 1200.0,
            }],
            payload_range: vec![PayloadRangePoint {
                label: "Point B".to_owned(),
                payload_kg: 220.0,
                fuel_kg: 140.0,
                takeoff_mass_kg: 1111.0,
                cruise_ktas: 108.0,
                range_45min_res_nm: 540.0,
            }],
            mission_profiles: Vec::new(),
            synthesized_envelope: sample_airspeed_envelope(),
            glide_polar: vec![GlideSample {
                kcas: 68.0,
                lift_to_drag: 9.1,
            }],
            reference: ReferenceGeometry::default(),
        }
    }

    #[test]
    fn writes_polydata_with_all_envelope_series() {
        let report = sample_design_report();
        let mut buf = Vec::new();
        write_design_performance_vtp(&report, &mut buf).unwrap();
        let xml = String::from_utf8(buf).unwrap();
        assert!(xml.contains("<VTKFile type=\"PolyData\""));
        assert!(xml.contains("NumberOfPoints=\"4\" NumberOfVerts=\"4\" NumberOfLines=\"0\""));
        assert!(xml.contains("Name=\"series_id\""));
        assert!(xml.contains("Name=\"specific_range_nm_per_gal\""));
        assert!(xml.contains("Name=\"lift_to_drag\""));
    }
}
