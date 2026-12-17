//! Headless ViewModel & reducer for User Vehicle editing (A-02, A-03, A-06, B-03, D-03, H-04).

use serde::{Deserialize, Serialize};

use crate::error::ValidationIssue;
use crate::icao::{
    CruisingLevel, CruisingSpeed, Field18, FlightRules, normalize_alnum,
    normalize_color_and_markings, normalize_registration_display,
};
use crate::vehicle::{
    Adsb1090Code, AdsbUatCode, AdsbVdl4Code, AircraftTypeDesignator, ComNavCode, Dinghies,
    EquipmentToggle, TransponderCode, UserVehicle, WakeTurbulenceCategory,
};

/// Editable state + derived ICAO previews and validation for the Aircraft Editor UI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleEditorState {
    /// Aircraft profile being edited.
    pub vehicle: UserVehicle,
    /// True when `AircraftTypeDesignator::Zzzz` is selected (thin UI renders `TYP/` field, B-03).
    pub requires_typ_description: bool,
    /// Live encoded Field 10a preview (`SGR`, `N`, etc., A-02).
    pub encoded_10a_preview: String,
    /// Live encoded Field 10b preview (`C`, `SB1`, `CU1`, `N`, etc., A-03).
    pub encoded_10b_preview: String,
    /// Validation diagnostics.
    pub issues: Vec<ValidationIssue>,
    /// True when the aircraft passes filing readiness checks.
    pub can_save: bool,
}

/// Actions dispatched from any UI to mutate [`VehicleEditorState`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum VehicleEditorAction {
    /// Loads a vehicle into the editor.
    Load {
        /// Vehicle to edit.
        vehicle: Box<UserVehicle>,
    },
    /// Sets display name.
    SetDisplayName {
        /// Friendly name.
        value: String,
    },
    /// Sets tail registration (`N172SP`).
    SetRegistration {
        /// Tail number.
        value: String,
    },
    /// Sets optional operational callsign.
    SetDefaultCallsign {
        /// Callsign (empty clears).
        value: String,
    },
    /// Sets ICAO aircraft type (`C172` or `ZZZZ`) and auto-updates wake turbulence (A-06, B-03).
    SetAircraftType {
        /// Type code or `ZZZZ`.
        code: String,
        /// Optional `TYP/` description when `code == "ZZZZ"`.
        typ_description: Option<String>,
        /// When `true`, infers wake turbulence from `code`.
        auto_wake: bool,
    },
    /// Sets explicit wake turbulence (`L`, `M`, `H`).
    SetWakeTurbulence {
        /// Wake category.
        wake: WakeTurbulenceCategory,
    },
    /// Sets optional 6-hex ICAO 24-bit Mode S code.
    SetIcao24Hex {
        /// Hex code (empty clears).
        value: String,
    },
    /// Sets optional vehicle home base override.
    SetHomeBase {
        /// Home base (empty clears).
        value: String,
    },
    /// Toggles installation and MEL serviceability of one Field 10a equipment code (A-02).
    SetComNavCode {
        /// Equipment code.
        code: ComNavCode,
        /// Whether installed on the airframe.
        installed: bool,
        /// Whether currently serviceable (MEL).
        serviceable: bool,
    },
    /// Sets the single Field 10b transponder slot and its MEL state (A-03).
    SetTransponder {
        /// `None` removes transponder; `Some` sets letter + serviceability.
        transponder: Option<EquipmentToggle<TransponderCode>>,
    },
    /// Sets 1090ES ADS-B slot (`B1` or `B2`) and MEL state.
    SetAdsb1090 {
        /// `None` removes 1090 ADS-B.
        adsb: Option<EquipmentToggle<Adsb1090Code>>,
    },
    /// Sets UAT ADS-B slot (`U1` or `U2`) and MEL state.
    SetAdsbUat {
        /// `None` removes UAT ADS-B.
        adsb: Option<EquipmentToggle<AdsbUatCode>>,
    },
    /// Sets VDL Mode 4 ADS-B slot (`V1` or `V2`) and MEL state.
    SetAdsbVdl4 {
        /// `None` removes VDL Mode 4 ADS-B.
        adsb: Option<EquipmentToggle<AdsbVdl4Code>>,
    },
    /// Sets FANS 1/A ADS-C (`D1`) installed/serviceable state (`None` = not installed).
    SetAdscFans {
        /// `None` = absent, `Some(true)` = enabled, `Some(false)` = MEL disabled.
        state: Option<bool>,
    },
    /// Sets ATN ADS-C (`G1`) installed/serviceable state.
    SetAdscAtn {
        /// `None` = absent, `Some(true)` = enabled, `Some(false)` = MEL disabled.
        state: Option<bool>,
    },
    /// Sets exterior color & markings (required per H-04).
    SetColorAndMarkings {
        /// Color scheme (`:` separates colors).
        value: String,
    },
    /// Sets Item 19 emergency radio capabilities.
    SetEmergencyRadios {
        /// VHF carried.
        vhf: bool,
        /// UHF carried.
        uhf: bool,
        /// ELBA/ELT carried.
        elba: bool,
    },
    /// Sets Item 19 survival equipment flags.
    SetSurvivalEquipment {
        /// Polar gear.
        polar: bool,
        /// Desert gear.
        desert: bool,
        /// Maritime gear.
        maritime: bool,
        /// Jungle gear.
        jungle: bool,
    },
    /// Sets Item 19 life jacket flags.
    SetJackets {
        /// Lighted.
        light: bool,
        /// Fluorescein dye.
        fluorescent: bool,
        /// UHF radio.
        uhf: bool,
        /// VHF radio.
        vhf: bool,
    },
    /// Sets or clears Item 19 dinghies specification.
    SetDinghies {
        /// `None` clears dinghies.
        dinghies: Option<Dinghies>,
    },
    /// Sets default cruise performance and rules.
    SetPerformance {
        /// Cruise TAS knots or Mach string (`N0115`, `M084`).
        speed_icao: String,
        /// Default cruising level (`A055`, `F180`).
        level_icao: String,
        /// Default flight rules (`VFR`, `IFR`).
        default_rules: FlightRules,
        /// Fuel flow in litres per hour.
        fuel_flow_lph: f64,
        /// Usable fuel capacity in litres.
        usable_fuel_l: Option<f64>,
    },
}

impl VehicleEditorState {
    /// Creates an editor view state for `vehicle`.
    #[must_use]
    pub fn new(vehicle: UserVehicle) -> Self {
        let mut state = Self {
            vehicle,
            requires_typ_description: false,
            encoded_10a_preview: String::new(),
            encoded_10b_preview: String::new(),
            issues: Vec::new(),
            can_save: false,
        };
        state.recompute();
        state
    }

    /// Applies `action` deterministically and recomputes encoded 10a/10b previews & validation.
    #[must_use]
    pub fn reduce(mut self, action: VehicleEditorAction) -> Self {
        match action {
            VehicleEditorAction::Load { vehicle } => self.vehicle = *vehicle,
            VehicleEditorAction::SetDisplayName { .. }
            | VehicleEditorAction::SetRegistration { .. }
            | VehicleEditorAction::SetDefaultCallsign { .. }
            | VehicleEditorAction::SetAircraftType { .. }
            | VehicleEditorAction::SetWakeTurbulence { .. }
            | VehicleEditorAction::SetIcao24Hex { .. }
            | VehicleEditorAction::SetHomeBase { .. } => {
                apply_identity_action(&mut self.vehicle, action);
            }
            _ => apply_equipment_or_sar_action(&mut self.vehicle, action),
        }
        self.recompute();
        self
    }

    fn recompute(&mut self) {
        self.requires_typ_description = matches!(
            self.vehicle.identity.aircraft_type,
            AircraftTypeDesignator::Zzzz { .. }
        );
        let f18 = self
            .vehicle
            .field18_defaults
            .to_field18(&self.vehicle.identity);
        self.encoded_10a_preview = self.vehicle.avionics.com_nav.encode(&f18);
        self.encoded_10b_preview = self.vehicle.avionics.surveillance.encode();
        self.issues = self.vehicle.validate(true);
        self.can_save = self.issues.is_empty();
    }
}

fn apply_identity_action(vehicle: &mut UserVehicle, action: VehicleEditorAction) {
    match action {
        VehicleEditorAction::SetDisplayName { value } => vehicle.display_name = value,
        VehicleEditorAction::SetRegistration { value } => {
            vehicle.identity.registration = normalize_registration_display(&value, 10);
        }
        VehicleEditorAction::SetDefaultCallsign { value } => {
            let norm = normalize_alnum(&value, 7);
            vehicle.identity.default_callsign = (!norm.is_empty()).then_some(norm);
        }
        VehicleEditorAction::SetAircraftType {
            code,
            typ_description,
            auto_wake,
        } => {
            let desig = AircraftTypeDesignator::parse(&code, typ_description.as_deref());
            if auto_wake && let AircraftTypeDesignator::Icao(ref ic) = desig {
                vehicle.identity.wake_turbulence = WakeTurbulenceCategory::infer_from_icao_type(ic);
            }
            vehicle.identity.aircraft_type = desig;
        }
        VehicleEditorAction::SetWakeTurbulence { wake } => vehicle.identity.wake_turbulence = wake,
        VehicleEditorAction::SetIcao24Hex { value } => {
            let clean: String = value
                .trim()
                .chars()
                .filter(char::is_ascii_hexdigit)
                .map(|c| c.to_ascii_uppercase())
                .take(6)
                .collect();
            vehicle.identity.icao24_hex = (!clean.is_empty()).then_some(clean);
        }
        VehicleEditorAction::SetHomeBase { value } => {
            let clean = value.trim().to_ascii_uppercase();
            vehicle.identity.home_base = (!clean.is_empty()).then_some(clean);
        }
        _ => {}
    }
}

fn apply_equipment_or_sar_action(vehicle: &mut UserVehicle, action: VehicleEditorAction) {
    match action {
        VehicleEditorAction::SetComNavCode {
            code,
            installed,
            serviceable,
        } => {
            apply_com_nav(vehicle, code, installed, serviceable);
        }
        VehicleEditorAction::SetTransponder { transponder } => {
            vehicle.avionics.surveillance.transponder = transponder;
        }
        VehicleEditorAction::SetAdsb1090 { adsb } => vehicle.avionics.surveillance.adsb_1090 = adsb,
        VehicleEditorAction::SetAdsbUat { adsb } => vehicle.avionics.surveillance.adsb_uat = adsb,
        VehicleEditorAction::SetAdsbVdl4 { adsb } => vehicle.avionics.surveillance.adsb_vdl4 = adsb,
        VehicleEditorAction::SetAdscFans { state } => {
            vehicle.avionics.surveillance.adsc_fans_d1 = state
        }
        VehicleEditorAction::SetAdscAtn { state } => {
            vehicle.avionics.surveillance.adsc_atn_g1 = state
        }
        VehicleEditorAction::SetColorAndMarkings { value } => {
            vehicle.sar.color_and_markings = normalize_color_and_markings(&value, 40);
        }
        VehicleEditorAction::SetEmergencyRadios { vhf, uhf, elba } => {
            vehicle.sar.emergency_radios.vhf = vhf;
            vehicle.sar.emergency_radios.uhf = uhf;
            vehicle.sar.emergency_radios.elba = elba;
        }
        VehicleEditorAction::SetSurvivalEquipment {
            polar,
            desert,
            maritime,
            jungle,
        } => {
            vehicle.sar.survival_equipment.polar = polar;
            vehicle.sar.survival_equipment.desert = desert;
            vehicle.sar.survival_equipment.maritime = maritime;
            vehicle.sar.survival_equipment.jungle = jungle;
        }
        VehicleEditorAction::SetJackets {
            light,
            fluorescent,
            uhf,
            vhf,
        } => {
            vehicle.sar.jackets.light = light;
            vehicle.sar.jackets.fluorescent = fluorescent;
            vehicle.sar.jackets.uhf = uhf;
            vehicle.sar.jackets.vhf = vhf;
        }
        VehicleEditorAction::SetDinghies { dinghies } => vehicle.sar.dinghies = dinghies,
        VehicleEditorAction::SetPerformance {
            speed_icao,
            level_icao,
            default_rules,
            fuel_flow_lph,
            usable_fuel_l,
        } => {
            if let Ok(sp) = CruisingSpeed::parse(&speed_icao) {
                vehicle.performance.cruise_speed = sp;
            }
            if let Ok(lvl) = CruisingLevel::parse(&level_icao) {
                vehicle.performance.default_level = lvl;
            }
            vehicle.performance.default_flight_rules = default_rules;
            if fuel_flow_lph.is_finite() && fuel_flow_lph > 0.0 {
                vehicle.performance.fuel_flow_lph = fuel_flow_lph;
            }
            vehicle.performance.usable_fuel_l = usable_fuel_l.filter(|v| v.is_finite() && *v > 0.0);
        }
        _ => {}
    }
}

fn apply_com_nav(vehicle: &mut UserVehicle, code: ComNavCode, installed: bool, serviceable: bool) {
    let entries = &mut vehicle.avionics.com_nav.entries;
    if !installed {
        entries.retain(|e| e.code != code);
        return;
    }
    if code == ComNavCode::N && serviceable {
        entries.clear();
        entries.push(EquipmentToggle::serviceable(ComNavCode::N));
        return;
    }
    if serviceable {
        entries.retain(|e| e.code != ComNavCode::N);
    }
    if let Some(existing) = entries.iter_mut().find(|e| e.code == code) {
        existing.serviceable = serviceable;
    } else {
        entries.push(EquipmentToggle { code, serviceable });
    }
}

/// Helper to build a default Field 18 preview from `UserVehicle`.
#[must_use]
pub fn preview_vehicle_field18(vehicle: &UserVehicle) -> Field18 {
    vehicle.field18_defaults.to_field18(&vehicle.identity)
}
