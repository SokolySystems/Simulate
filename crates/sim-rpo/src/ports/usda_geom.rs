//! Procedural triangle mesh and OpenUSD ASCII (`.usda`) serialization helpers
//! for reusable docking port assemblies (`upAxis = "Y"`, `metersPerUnit = 1`).

use std::fmt::{Arguments, Write};

use glam::DVec3;

use super::mesh::TriMeshBuilder;

fn push_fmt(buf: &mut String, args: Arguments<'_>) {
    if buf.write_fmt(args).is_err() {}
}

fn push_line_fmt(buf: &mut String, args: Arguments<'_>) {
    push_fmt(buf, args);
    buf.push('\n');
}

/// PBR material definition emitted into `/<Root>/Materials/<name>`.
#[derive(Clone, Copy)]
pub(super) struct UsdaMaterialSpec {
    pub(super) name: &'static str,
    pub(super) diffuse_rgb: [f64; 3],
    pub(super) emissive_rgb: [f64; 3],
    pub(super) metallic: f64,
    pub(super) roughness: f64,
}

pub(super) const MAT_TITANIUM: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatTitaniumMachined",
    diffuse_rgb: [0.64, 0.67, 0.71],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.84,
    roughness: 0.34,
};

pub(super) const MAT_DARK_ANODIZED: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatDarkAnodized",
    diffuse_rgb: [0.14, 0.16, 0.19],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.65,
    roughness: 0.45,
};

pub(super) const MAT_GOLD_KAPTON: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatGoldKapton",
    diffuse_rgb: [0.86, 0.58, 0.10],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.90,
    roughness: 0.28,
};

pub(super) const MAT_ELASTOMER: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatElastomerSeal",
    diffuse_rgb: [0.06, 0.065, 0.075],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.05,
    roughness: 0.82,
};

pub(super) const MAT_RETROREFLECTOR: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatRetroreflectorGlass",
    diffuse_rgb: [0.80, 0.92, 1.00],
    emissive_rgb: [0.06, 0.10, 0.16],
    metallic: 0.25,
    roughness: 0.05,
};

pub(super) const MAT_LED_BEACON: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatLedBeacon",
    diffuse_rgb: [0.30, 0.95, 0.55],
    emissive_rgb: [0.25, 0.85, 0.45],
    metallic: 0.10,
    roughness: 0.15,
};

pub(super) const MAT_TARGET_WHITE: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatAlignmentWhite",
    diffuse_rgb: [0.90, 0.92, 0.94],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.05,
    roughness: 0.45,
};

pub(super) const MAT_TARGET_BLACK: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatOpticalBlack",
    diffuse_rgb: [0.03, 0.03, 0.035],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.02,
    roughness: 0.90,
};

/// Sanitizes a USD prim identifier so invalid or empty strings never corrupt `.usda` output.
pub(super) fn sanitize_prim_name(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback.to_owned();
    }
    let mut out = String::with_capacity(trimmed.len());
    for (idx, ch) in trimmed.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        let c = if idx == 0 && ch.is_ascii_digit() {
            '_'
        } else if valid {
            ch
        } else {
            '_'
        };
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
            out.push(ch);
        } else {
            out.push(c);
        }
    }
    if out.is_empty() {
        fallback.to_owned()
    } else {
        out
    }
}

/// Text writer for valid `#usda 1.0` stages.
pub(super) struct UsdaWriter {
    buf: String,
    indent: usize,
}

impl UsdaWriter {
    pub(super) fn new(default_prim: &str, doc: &str) -> Self {
        let mut buf = String::with_capacity(16_384);
        push_line_fmt(&mut buf, format_args!("#usda 1.0"));
        push_line_fmt(&mut buf, format_args!("("));
        push_line_fmt(
            &mut buf,
            format_args!("    defaultPrim = \"{default_prim}\""),
        );
        push_line_fmt(&mut buf, format_args!("    doc = \"\"\"{doc}\"\"\""));
        push_line_fmt(&mut buf, format_args!("    metersPerUnit = 1"));
        push_line_fmt(&mut buf, format_args!("    upAxis = \"Y\""));
        push_line_fmt(&mut buf, format_args!(")"));
        buf.push('\n');
        Self { buf, indent: 0 }
    }

    pub(super) fn finish(self) -> String {
        self.buf
    }

    fn pad(&self) -> String {
        "    ".repeat(self.indent)
    }

    pub(super) fn open_xform(&mut self, name: &str, translate_y: Option<f64>) {
        let p = self.pad();
        push_line_fmt(&mut self.buf, format_args!("{p}def Xform \"{name}\""));
        push_line_fmt(&mut self.buf, format_args!("{p}{{"));
        self.indent = self.indent.wrapping_add(1);
        if let Some(y) = translate_y {
            let pi = self.pad();
            push_line_fmt(
                &mut self.buf,
                format_args!("{pi}double3 xformOp:translate = (0, {y:.6}, 0)"),
            );
            push_line_fmt(
                &mut self.buf,
                format_args!("{pi}uniform token[] xformOpOrder = [\"xformOp:translate\"]"),
            );
        }
    }

    pub(super) fn close(&mut self) {
        self.indent = self.indent.saturating_sub(1);
        let p = self.pad();
        push_line_fmt(&mut self.buf, format_args!("{p}}}"));
    }

    pub(super) fn emit_docking_reference(&mut self) {
        self.open_xform("DockingReference", Some(0.0));
        self.close();
    }

    pub(super) fn emit_materials(&mut self, root_prim: &str, mats: &[UsdaMaterialSpec]) {
        let p = self.pad();
        push_line_fmt(&mut self.buf, format_args!("{p}def Scope \"Materials\""));
        push_line_fmt(&mut self.buf, format_args!("{p}{{"));
        self.indent = self.indent.wrapping_add(1);
        for mat in mats {
            self.emit_single_material(root_prim, mat);
        }
        self.close();
    }

    fn emit_single_material(&mut self, root_prim: &str, mat: &UsdaMaterialSpec) {
        let p = self.pad();
        let name = mat.name;
        let [dr, dg, db] = mat.diffuse_rgb;
        let [er, eg, eb] = mat.emissive_rgb;
        push_line_fmt(&mut self.buf, format_args!("{p}def Material \"{name}\""));
        push_line_fmt(&mut self.buf, format_args!("{p}{{"));
        push_line_fmt(
            &mut self.buf,
            format_args!(
                "{p}    token outputs:surface.connect = </{root_prim}/Materials/{name}/PreviewSurface.outputs:surface>"
            ),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}    def Shader \"PreviewSurface\""),
        );
        push_line_fmt(&mut self.buf, format_args!("{p}    {{"));
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}        uniform token info:id = \"UsdPreviewSurface\""),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}        color3f inputs:diffuseColor = ({dr:.4}, {dg:.4}, {db:.4})"),
        );
        if er > 0.0 || eg > 0.0 || eb > 0.0 {
            push_line_fmt(
                &mut self.buf,
                format_args!(
                    "{p}        color3f inputs:emissiveColor = ({er:.4}, {eg:.4}, {eb:.4})"
                ),
            );
        }
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}        float inputs:metallic = {:.3}", mat.metallic),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}        float inputs:roughness = {:.3}", mat.roughness),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{p}        token outputs:surface"),
        );
        push_line_fmt(&mut self.buf, format_args!("{p}    }}"));
        push_line_fmt(&mut self.buf, format_args!("{p}}}"));
    }

    pub(super) fn emit_mesh(
        &mut self,
        name: &str,
        root_prim: &str,
        mat: &UsdaMaterialSpec,
        mesh: &TriMeshBuilder,
    ) {
        let p = self.pad();
        let pi = format!("{p}    ");
        push_line_fmt(&mut self.buf, format_args!("{p}def Mesh \"{name}\" ("));
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}prepend apiSchemas = [\"MaterialBindingAPI\"]"),
        );
        push_line_fmt(&mut self.buf, format_args!("{p})"));
        push_line_fmt(&mut self.buf, format_args!("{p}{{"));
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}uniform bool doubleSided = 0"),
        );
        self.write_mesh_arrays(&pi, mesh);
        let [r, g, b] = mat.diffuse_rgb;
        push_line_fmt(
            &mut self.buf,
            format_args!(
                "{pi}rel material:binding = </{root_prim}/Materials/{}>",
                mat.name
            ),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}color3f[] primvars:displayColor = [({r:.4}, {g:.4}, {b:.4})]"),
        );
        push_line_fmt(&mut self.buf, format_args!("{p}}}"));
    }

    fn write_mesh_arrays(&mut self, pi: &str, mesh: &TriMeshBuilder) {
        push_fmt(
            &mut self.buf,
            format_args!("{pi}int[] faceVertexCounts = ["),
        );
        for idx in 0..mesh.indices.len() {
            if idx > 0 {
                self.buf.push_str(", ");
            }
            self.buf.push('3');
        }
        self.buf.push_str("]\n");

        push_fmt(
            &mut self.buf,
            format_args!("{pi}int[] faceVertexIndices = ["),
        );
        for (idx, tri) in mesh.indices.iter().enumerate() {
            if idx > 0 {
                self.buf.push_str(", ");
            }
            let [a, b, c] = *tri;
            push_fmt(&mut self.buf, format_args!("{a}, {b}, {c}"));
        }
        self.buf.push_str("]\n");

        self.write_vec3f_array(pi, "normal3f[] normals", &mesh.normals, Some("vertex"));
        self.write_vec3f_array(pi, "point3f[] points", &mesh.points, None);
    }

    fn write_vec3f_array(&mut self, pi: &str, decl: &str, vecs: &[DVec3], interp: Option<&str>) {
        push_fmt(&mut self.buf, format_args!("{pi}{decl} = ["));
        for (idx, v) in vecs.iter().enumerate() {
            if idx > 0 {
                self.buf.push_str(", ");
            }
            push_fmt(
                &mut self.buf,
                format_args!("({:.5}, {:.5}, {:.5})", v.x, v.y, v.z),
            );
        }
        if let Some(kind) = interp {
            push_line_fmt(&mut self.buf, format_args!("] ("));
            push_line_fmt(
                &mut self.buf,
                format_args!("{pi}    interpolation = \"{kind}\""),
            );
            push_line_fmt(&mut self.buf, format_args!("{pi})"));
        } else {
            self.buf.push_str("]\n");
        }
    }

    pub(super) fn emit_sphere(
        &mut self,
        name: &str,
        root_prim: &str,
        mat: &UsdaMaterialSpec,
        radius: f64,
        pos: DVec3,
    ) {
        let p = self.pad();
        let pi = format!("{p}    ");
        let [r, g, b] = mat.diffuse_rgb;
        push_line_fmt(&mut self.buf, format_args!("{p}def Sphere \"{name}\" ("));
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}prepend apiSchemas = [\"MaterialBindingAPI\"]"),
        );
        push_line_fmt(&mut self.buf, format_args!("{p})"));
        push_line_fmt(&mut self.buf, format_args!("{p}{{"));
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}double radius = {radius:.5}"),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!(
                "{pi}double3 xformOp:translate = ({:.5}, {:.5}, {:.5})",
                pos.x, pos.y, pos.z
            ),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}uniform token[] xformOpOrder = [\"xformOp:translate\"]"),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!(
                "{pi}rel material:binding = </{root_prim}/Materials/{}>",
                mat.name
            ),
        );
        push_line_fmt(
            &mut self.buf,
            format_args!("{pi}color3f[] primvars:displayColor = [({r:.4}, {g:.4}, {b:.4})]"),
        );
        push_line_fmt(&mut self.buf, format_args!("{p}}}"));
    }
}
