//! `6 WEATHER`: curated weather presets, live atmosphere tuning, METAR / dead-reckoning
//! briefing, runway GRF condition codes, and airframe anti-ice switches.

use indicate_instrument_scene::HAlign;
use sim_weather::WeatherPreset;

use super::{
    HubView, MenuStatus, Palette, WeatherParamId, WeatherStatus, WidgetIcon, WidgetId, WidgetStyle,
};
use crate::esc_menu::Step;

const LEFT_W: f32 = 540.0;
const GAP: f32 = 8.0;

const PRESETS: [(WeatherPreset, &str); 10] = [
    (WeatherPreset::ClearIsa, "CLEAR ISA"),
    (WeatherPreset::FairWeatherCumulus, "FAIR CUMULUS"),
    (WeatherPreset::HighPressureHaze, "HOT HUMID HAZE"),
    (WeatherPreset::CrosswindGusts, "GUSTY CROSSWIND"),
    (WeatherPreset::OvercastRain, "OVERCAST RAIN"),
    (WeatherPreset::LowIfrFog, "LOW IFR FOG"),
    (WeatherPreset::WinterIcing, "WINTER ICING"),
    (WeatherPreset::ThunderstormSquall, "THUNDER SQUALL"),
    (WeatherPreset::HurricaneEyewall, "HURRICANE EYE"),
    (WeatherPreset::LiveSyntheticFeed, "SYNTH AWC/NWP"),
];

pub(super) fn build(view: &mut HubView, status: &MenuStatus, [x, y, w, _h]: [f32; 4]) {
    let wx = &status.weather;
    build_presets_and_toggles(view, wx, [x, y]);
    build_custom_steppers(view, wx, [x, y + 232.0]);
    let rx = x + LEFT_W + 20.0;
    let rw = (w - LEFT_W - 20.0).max(260.0);
    build_briefing(view, wx, [rx, y, rw]);
    build_anti_ice(view, wx, [rx, y + 356.0, rw]);
}

fn build_presets_and_toggles(view: &mut HubView, wx: &WeatherStatus, [x, y]: [f32; 2]) {
    view.text(
        [x, y + 4.0],
        11.0,
        HAlign::Left,
        Palette::LABEL,
        "WEATHER PRESETS",
    );
    let chip_w = (LEFT_W - GAP) * 0.5;
    for (idx, &(preset, label)) in PRESETS.iter().enumerate() {
        let col = (idx % 2) as f32;
        let row = (idx / 2) as f32;
        let rect = [
            x + col * (chip_w + GAP),
            y + 18.0 + row * 33.0,
            chip_w,
            28.0,
        ];
        view.widget(
            WidgetId::WeatherPreset(preset),
            rect,
            label,
            WidgetStyle::Chip,
            wx.preset == preset,
        );
    }
    let dyn_label = if wx.dynamic_evolution {
        "LIVE EVOLVE ON"
    } else {
        "LIVE EVOLVE OFF"
    };
    view.widget(
        WidgetId::WeatherDynamic,
        [x, y + 188.0, chip_w, 30.0],
        dyn_label,
        WidgetStyle::Chip,
        wx.dynamic_evolution,
    );
    let qnh_label = format!("SYNC QNH {:.0} HPA", wx.qnh_hpa);
    view.widget(
        WidgetId::WeatherSyncQnh,
        [x + chip_w + GAP, y + 188.0, chip_w, 30.0],
        &qnh_label,
        WidgetStyle::Primary,
        false,
    );
}

fn build_custom_steppers(view: &mut HubView, wx: &WeatherStatus, [x, y]: [f32; 2]) {
    view.text(
        [x, y],
        11.0,
        HAlign::Left,
        Palette::LABEL,
        "CUSTOM ATMOSPHERE / TUNING",
    );
    for (idx, param) in WeatherParamId::ALL.into_iter().enumerate() {
        let ry = y + 14.0 + idx as f32 * 34.0;
        view.panel([x, ry, LEFT_W, 30.0], Palette::PANEL, Some(Palette::EDGE));
        view.text(
            [x + 12.0, ry + 15.0],
            10.5,
            HAlign::Left,
            Palette::LABEL,
            param.label(),
        );
        let val = format_param_value(wx, param);
        view.text(
            [x + LEFT_W - 104.0, ry + 15.0],
            10.5,
            HAlign::Right,
            Palette::VALUE,
            &val,
        );
        view.icon_widget(
            WidgetId::WeatherParam(param, Step::Prev),
            [x + LEFT_W - 88.0, ry + 2.0, 38.0, 26.0],
            WidgetIcon::Minus,
            false,
        );
        view.icon_widget(
            WidgetId::WeatherParam(param, Step::Next),
            [x + LEFT_W - 44.0, ry + 2.0, 38.0, 26.0],
            WidgetIcon::Plus,
            false,
        );
    }
}

fn build_briefing(view: &mut HubView, wx: &WeatherStatus, [x, y, rw]: [f32; 3]) {
    view.panel([x, y, rw, 340.0], Palette::PANEL, Some(Palette::EDGE));
    view.text(
        [x + 14.0, y + 18.0],
        11.0,
        HAlign::Left,
        Palette::LABEL,
        "LIVE METAR / DEAD RECKONING / GRF",
    );
    let (m1, m2) = split_metar(&wx.metar, 50);
    view.text_fit([x + 14.0, y + 40.0], 10.0, Palette::READOUT, rw - 28.0, m1);
    if !m2.is_empty() {
        view.text_fit([x + 14.0, y + 56.0], 10.0, Palette::READOUT, rw - 28.0, m2);
    }
    let inhg = wx.altimeter_hpa / 33.863_886_666_7;
    let rows = [
        (
            "OAT / DEWPT",
            format!("{:.1} C / {:.1} C", wx.oat_c, wx.dewpoint_c),
            Palette::VALUE,
        ),
        (
            "QNH / ALTM",
            format!("{:.1} HPA   {inhg:.2} INHG", wx.qnh_hpa),
            Palette::VALUE,
        ),
        (
            "DENSITY ALT",
            format!("{:.0} FT", wx.density_alt_ft),
            Palette::VALUE,
        ),
        (
            "WIND ALOFT",
            format!("{:03.0} / {:.0} KT", wx.wind_dir_deg, wx.wind_speed_kt),
            Palette::VALUE,
        ),
        (
            "DEAD RECKON",
            format!(
                "WCA {:+.1} DEG   GS {:.0} KT",
                wx.wca_deg, wx.groundspeed_kt
            ),
            Palette::READOUT,
        ),
        (
            "VIS / PRECIP",
            format!(
                "{:.1} KM   {} {:.1} MM/H",
                wx.visibility_km, wx.precip_label, wx.precip_rate_mm_h
            ),
            Palette::VALUE,
        ),
        (
            "RUNWAY GRF",
            format!("{}   RCR {}/6", wx.runway_condition, wx.rcr_code),
            if wx.rcr_code <= 2 {
                Palette::WARN
            } else {
                Palette::VALUE
            },
        ),
        (
            "ICING / TURB",
            format!(
                "{}   {:.1} MM   EDR {:.2}",
                wx.icing_warning, wx.wing_ice_mm, wx.turbulence_edr
            ),
            if wx.wing_ice_mm > 1.0 {
                Palette::WARN
            } else {
                Palette::LABEL
            },
        ),
    ];
    for (idx, (k, v, ink)) in rows.into_iter().enumerate() {
        let ry = y + 84.0 + idx as f32 * 30.0;
        view.text([x + 14.0, ry], 10.5, HAlign::Left, Palette::HINT, k);
        view.text_fit([x + 150.0, ry], 10.5, ink, rw - 164.0, &v);
    }
}

fn build_anti_ice(view: &mut HubView, wx: &WeatherStatus, [x, y, rw]: [f32; 3]) {
    view.panel([x, y, rw, 162.0], Palette::PANEL, Some(Palette::EDGE));
    view.text(
        [x + 14.0, y + 18.0],
        11.0,
        HAlign::Left,
        Palette::LABEL,
        "ICE PROTECTION / WINDSHIELD OPTICS",
    );
    let inner = (rw - 28.0).max(200.0);
    let half = (inner - GAP) * 0.5;
    let x2 = x + 14.0 + half + GAP;
    let tag = |name: &str, on: bool| format!("{name} {}", if on { "ON" } else { "OFF" });
    let wiper = if wx.has_wiper {
        format!("WIPER {}", wx.wiper_mode.label())
    } else {
        "WIPER N/A".to_owned()
    };
    let cv_label = if !wx.has_clear_view_screen {
        "CLEAR VIEW N/A".to_owned()
    } else {
        tag("CLEAR VIEW", wx.clear_view_screen)
    };
    let rows = [
        (
            WidgetId::WeatherPitotHeat,
            x + 14.0,
            y + 36.0,
            tag("PITOT HEAT", wx.pitot_heat),
            wx.pitot_heat,
        ),
        (
            WidgetId::WeatherCarbHeat,
            x2,
            y + 36.0,
            tag("CARB HEAT", wx.carb_heat),
            wx.carb_heat,
        ),
        (
            WidgetId::WeatherDeice,
            x + 14.0,
            y + 76.0,
            tag("DE-ICE", wx.airframe_deice),
            wx.airframe_deice,
        ),
        (
            WidgetId::WeatherClearView,
            x2,
            y + 76.0,
            cv_label,
            wx.has_clear_view_screen && wx.clear_view_screen,
        ),
        (
            WidgetId::WeatherWiper,
            x + 14.0,
            y + 116.0,
            wiper,
            wx.has_wiper && wx.wiper_mode != sim_render::WindshieldWiperMode::Off,
        ),
        (
            WidgetId::WeatherRepellent,
            x2,
            y + 116.0,
            tag("REPELLENT", wx.rain_repellent),
            wx.rain_repellent,
        ),
    ];
    for (id, wx_x, wy_y, label, active) in rows {
        view.widget(
            id,
            [wx_x, wy_y, half, 34.0],
            &label,
            WidgetStyle::Chip,
            active,
        );
    }
}

fn format_param_value(wx: &WeatherStatus, param: WeatherParamId) -> String {
    match param {
        WeatherParamId::Qnh => format!("{:.0} HPA", wx.qnh_hpa),
        WeatherParamId::Temp => format!("{:.0} C", wx.oat_c),
        WeatherParamId::WindDir => format!("{:03.0} DEG", wx.wind_dir_deg),
        WeatherParamId::WindSpd => format!("{:.0} KT", wx.wind_speed_kt),
        WeatherParamId::CloudCov => format!("{}%", wx.cloud_coverage_pct),
        WeatherParamId::Precip => format!("{} {:.0}", wx.precip_label, wx.precip_rate_mm_h),
        WeatherParamId::Visibility => format!("{:.1} KM", wx.visibility_km),
        WeatherParamId::Turbulence => format!("EDR {:.2}", wx.turbulence_edr),
    }
}

fn split_metar(metar: &str, max_len: usize) -> (&str, &str) {
    if metar.len() <= max_len {
        return (metar, "");
    }
    let cut = metar
        .char_indices()
        .take_while(|&(i, _)| i <= max_len)
        .filter(|&(_, ch)| ch == ' ')
        .map(|(i, _)| i)
        .last()
        .unwrap_or(max_len.min(metar.len()));
    let (head, tail) = metar.split_at(cut);
    (head.trim(), tail.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esc_menu::tests::catalog;
    use crate::esc_menu::{EscMenu, HubTab, MenuCommand, MenuInput, MenuOutcome};

    #[test]
    fn weather_tab_has_no_clipped_or_overlapping_widgets_across_viewports() {
        let mut menu = EscMenu::default();
        menu.handle(
            MenuInput::Toggle,
            &HubView::build(&menu, &catalog(), &MenuStatus::default(), [1280, 720]),
            &catalog(),
        );
        let init = HubView::build(&menu, &catalog(), &MenuStatus::default(), [1280, 720]);
        menu.handle(MenuInput::Tab(HubTab::Weather), &init, &catalog());
        assert_eq!(menu.tab(), HubTab::Weather);

        let mut status = MenuStatus::default();
        status.weather.preset = WeatherPreset::ThunderstormSquall;
        status.weather.wing_ice_mm = 3.2;

        for size in [[1280, 720], [2560, 1440], [800, 1000]] {
            let view = HubView::build(&menu, &catalog(), &status, size);
            let widgets = view.widgets();
            assert!(!widgets.is_empty());
            for (i, a) in widgets.iter().enumerate() {
                assert!(
                    !a.clipped,
                    "clipped widget {:?} ({}) at {size:?}",
                    a.id, a.label
                );
                for b in widgets.iter().skip(i + 1) {
                    let overlap_x =
                        a.rect[0] < b.rect[0] + b.rect[2] && b.rect[0] < a.rect[0] + a.rect[2];
                    let overlap_y =
                        a.rect[1] < b.rect[1] + b.rect[3] && b.rect[1] < a.rect[1] + a.rect[3];
                    assert!(
                        !(overlap_x && overlap_y),
                        "overlap {:?} vs {:?} at {size:?}",
                        a.id,
                        b.id
                    );
                }
            }
        }
        assert_eq!(
            WidgetId::WeatherPreset(WeatherPreset::WinterIcing).command(),
            Some(MenuCommand::WeatherPreset(WeatherPreset::WinterIcing))
        );
        assert_eq!(
            MenuOutcome::Command(MenuCommand::SyncWeatherQnh),
            MenuOutcome::Command(WidgetId::WeatherSyncQnh.command().unwrap())
        );
    }
}
