//! IAC sector callouts and SUA limits. A number alone never determines a reference.

use super::AirspaceStyle;
use super::volumes::{class, clearance_ft, part, source_datum};
use serde_json::{Value, json};

fn feet(upper: bool) -> Value {
    if upper {
        json!([
            "coalesce",
            ["get", "sector_upper_ft"],
            ["get", "upper_ft"],
            ["/", ["get", "upper_m"], 0.3048]
        ])
    } else {
        json!([
            "coalesce",
            ["get", "lower_ft"],
            ["/", ["get", "lower_m"], 0.3048]
        ])
    }
}

fn signed(label: Value, upper: bool, sua: bool) -> Value {
    let (key, sign) = if upper {
        ("upper_exclusive", if sua { "<" } else { "-" })
    } else {
        ("lower_exclusive", if sua { ">" } else { "+" })
    };
    json!([
        "case",
        ["==", ["get", key], true],
        ["concat", sign, label],
        label
    ])
}

fn tag(upper: bool, sua: bool) -> Value {
    let ft = feet(upper);
    let datum = if upper {
        json!([
            "coalesce",
            ["get", "sector_upper_datum"],
            source_datum(true)
        ])
    } else {
        source_datum(false)
    };
    let hundred = json!(["round", ["/", ft, 100]]);
    let padded = json!([
        "case",
        ["all", [">=", hundred, 0], ["<", hundred, 10]],
        ["concat", "0", ["to-string", hundred]],
        ["to-string", hundred]
    ]);
    let mut value = padded;
    if sua {
        let clearance = clearance_ft(upper);
        // Fractional hundreds need their exact feet to distinguish, for example,
        // 17,999 ft MSL from a flight level at the next hundred.
        value = json!([
            "case",
            ["has", clearance],
            [
                "concat",
                "MAX(",
                ["to-string", ["round", ft]],
                "' MSL, ",
                ["to-string", ["get", clearance]],
                "' AGL)"
            ],
            ["==", datum, "fl"],
            ["concat", "FL", value],
            ["==", datum, "agl"],
            ["concat", ["to-string", ["round", ft]], "' AGL"],
            ["any", [">=", ft, 18_000], ["!=", ["*", hundred, 100], ft]],
            ["concat", ["to-string", ["round", ft]], "' MSL"],
            value
        ]);
    }
    let value = signed(value, upper, sua);
    if upper {
        json!([
            "case",
            [
                "match",
                datum,
                ["unl", "unlimited", "unltd", "UNL", "UNLIMITED", "UNLTD"],
                true,
                false
            ],
            "UNL",
            value
        ])
    } else {
        json!([
            "case",
            [
                "any",
                ["==", datum, "sfc"],
                ["all", ["==", datum, "agl"], ["==", ft, 0]]
            ],
            "SFC",
            value
        ])
    }
}

pub(super) fn layers(source: &str, filter: &Value, style: &AirspaceStyle) -> Vec<Value> {
    let mut layers = Vec::new();
    let alpha = if style.paper { 0.94 } else { 0.96 };
    let theme = if style.paper { "paper" } else { "dark" };
    if style.chart.show_controlled_altitude_labels && !style.chart.high_altitude_sua_only {
        for (cls, zoom) in [("D", 8.8), ("B", 7.4), ("C", 8.0)] {
            let core = json!(["all", ["==", part(), "walls"], ["==", feet(false), 0]]);
            let (eligible, floor) = if cls == "D" {
                (
                    json!(["any", ["==", part(), "full"], core]),
                    json!([
                        "case",
                        ["all", ["==", part(), "full"], [">", feet(false), 0]],
                        tag(false, false),
                        ""
                    ]),
                )
            } else {
                (
                    json!([
                        "any",
                        ["match", part(), ["full", "floor"], true, false],
                        core
                    ]),
                    tag(false, false),
                )
            };
            let end = if cls == "D" { 9.5 } else { zoom + 0.8 };
            layers.push(json!({
                "id":format!("airspace-label-class-{}",cls.to_ascii_lowercase()),"type":"symbol",
                "source":source,"source-layer":"airspace","minzoom":zoom,
                "filter":["all",filter,["==",class(),cls],eligible],
                "layout":{
                    "symbol-placement":"point",
                    "icon-image":["concat",format!("airspace_tag:{cls}|{theme}|"),tag(true,false),"|",floor],
                    "icon-size":["interpolate",["linear"],["zoom"],zoom,0.88,11.5,1.08],
                    "icon-rotation-alignment":"viewport","icon-pitch-alignment":"viewport",
                    "icon-padding":6,"icon-allow-overlap":false
                },
                "paint":{"icon-opacity":["interpolate",["linear"],["zoom"],zoom,0.0,end,alpha]}
            }));
        }
    }
    let (p, rw, other) = if style.paper {
        ("#dc2626", "#2952b3", "#9e2a7b")
    } else {
        ("#ef4444", "#4e7fe8", "#c74ca3")
    };
    layers.push(json!({
        "id":"airspace-label-sua","type":"symbol","source":source,"source-layer":"airspace","minzoom":7.4,
        "filter":["all",filter,["match",class(),["P","R","W","MOA","A","NSA"],true,false],
                  ["any",["match",part(),["full","floor"],true,false],
                   ["all",["==",part(),"walls"],["==",feet(false),0]]]],
        "layout":{
            "symbol-placement":"point","text-field":["concat",["coalesce",["get","ident"],class()],
                "\n",tag(false,true),"–",tag(true,true)],
            "text-font":["Noto Sans Bold"],"text-size":["interpolate",["linear"],["zoom"],7.4,9.5,12.0,11.5],
            "text-line-height":1.05,"text-justify":"center","text-rotation-alignment":"viewport",
            "text-pitch-alignment":"viewport","text-padding":6
        },
        "paint":{
            "text-color":["match",class(),"P",p,["R","W"],rw,other],
            "text-halo-color":"#070d16","text-halo-width":1.6,
            "text-opacity":["interpolate",["linear"],["zoom"],7.4,0.0,8.2,alpha]
        }
    }));
    layers
}
