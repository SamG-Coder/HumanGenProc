//! Camera and visibility rules shared by the browser studio and native tests.
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MESH_LAYERS: usize = 25;
const HAIR: u32 = 1 << MESH_LAYERS;
pub(crate) const ALL: u32 = (HAIR << 1) - 1;

// Preserve Blender layer numbers for every UI, export and WebMCP selection.
// T05, T07 and T08 contain additional atlas sources that remain under review.
// The eye-only optical stream is independent of the full T07 pages.
pub(crate) const REVIEWED: u32 = ALL & !((1 << 15) | (1 << 17) | (1 << 18));
pub(crate) const AVAILABLE: u32 = if cfg!(all(feature = "public-alpha", target_arch = "wasm32")) {
    REVIEWED
} else {
    ALL
};

#[cfg(target_arch = "wasm32")]
const _: () = assert!(HAIR == human_body_render::HAIR && ALL == human_body_render::ALL);

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct View {
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    pub mask: u32,
    pub focus: String,
    #[serde(default)]
    pub pan_x: f64,
    #[serde(default)]
    pub pan_y: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            mask: AVAILABLE,
            focus: "full".into(),
            pan_x: 0.,
            pan_y: 0.,
        }
    }
}

// Rest-pose anchors in metres. The pinned right cornea spans 1.592–1.604 m.
pub const FOCUS: [&str; 10] = [
    "full",
    "head",
    "mouth",
    "torso",
    "leftHand",
    "rightHand",
    "legs",
    "feet",
    "leftFoot",
    "rightFoot",
];

pub fn zoom_limit(focus: &str) -> f64 {
    match focus {
        "head" | "mouth" | "leftHand" | "rightHand" | "feet" | "leftFoot" | "rightFoot" => 16.,
        _ => 6.,
    }
}

fn framing(focus: &str) -> (Option<f32>, f64) {
    match focus {
        "head" => (Some(1.598), 6.),
        "mouth" => (Some(1.528), 15.),
        "leftHand" | "rightHand" => (Some(0.746), 8.1),
        "feet" => (Some(0.018), 4.95),
        "leftFoot" | "rightFoot" => (Some(0.018), 10.),
        "torso" => (Some(1.185), 2.7),
        "legs" => (Some(0.435), 2.1),
        _ => (None, 1.),
    }
}

impl View {
    pub fn focus_y(&self) -> Option<f32> {
        framing(&self.focus).0
    }

    pub fn reframe(&mut self, focus: String) {
        self.zoom = framing(&focus).1;
        // These initial views expose the nails and contact surfaces. The
        // camera then orbits the selected landmark, including during walks.
        match focus.as_str() {
            "leftHand" | "rightHand" => {
                self.yaw = if focus == "leftHand" { 2.91 } else { -2.91 };
                self.pitch = -0.24;
            }
            "feet" | "leftFoot" | "rightFoot" => {
                self.yaw = 0.;
                self.pitch = 1.08;
            }
            "mouth" => {
                self.yaw = 0.;
                self.pitch = 0.;
            }
            _ => {
                if matches!(self.focus.as_str(), "leftHand" | "rightHand") {
                    self.yaw = 0.;
                }
                self.pitch = 0.;
            }
        }
        self.focus = focus;
        self.pan_x = 0.;
        self.pan_y = 0.;
    }

    // The recorded stride spans much more depth than the standing footprint.
    // Shift the initial view only. Once orbiting, preserve the user's camera.
    pub fn fit_stride(&mut self, walking: bool) {
        let (yaw, pitch, zoom) = match self.focus.as_str() {
            "feet" => (0., 0.39, 3.5),
            "leftFoot" => (0.38, 0.54, 8.5),
            "rightFoot" => (-0.38, 0.54, 8.5),
            _ => return,
        };
        let rest = (0., 1.08, framing(&self.focus).1);
        let walk = (yaw, pitch, zoom);
        let (from, to) = if walking { (rest, walk) } else { (walk, rest) };
        if (self.yaw, self.pitch, self.zoom) == from && self.pan_x == 0. && self.pan_y == 0. {
            (self.yaw, self.pitch, self.zoom) = to;
        }
    }

    pub fn reset(&mut self) {
        *self = Self {
            mask: self.mask,
            ..Self::default()
        };
    }

    pub fn adjust(&mut self, yaw: f64, pitch: f64, factor: f64) {
        let angle = self.yaw + yaw;
        self.yaw = angle.sin().atan2(angle.cos());
        self.pitch = (self.pitch + pitch).clamp(-1.5, 1.5);
        self.zoom = (self.zoom * factor).clamp(0.5, zoom_limit(&self.focus));
    }

    pub fn orbit_drag(&mut self, dx: f64, dy: f64) {
        self.adjust(-dx * 0.008, dy * 0.008, 1.);
    }

    pub fn pan(&mut self, dx: f64, dy: f64, client: [f64; 2], image: [f64; 2]) {
        // The canvas uses object-fit: contain. Exclude its gutters from both axes.
        let [width, height] = image;
        let scale = (client[0] / width).min(client[1] / height);
        if width > 0. && height > 0. && scale > 0. {
            self.pan_x = (self.pan_x + dx / (scale * width)).clamp(-0.5, 0.5);
            self.pan_y = (self.pan_y + dy / (scale * height)).clamp(-0.5, 0.5);
        }
    }

    pub fn toggle(&mut self, bits: u32, visible: bool) -> bool {
        let next = if visible {
            self.mask | bits
        } else {
            self.mask & !bits
        };
        if next == 0 {
            return false;
        }
        self.mask = next;
        true
    }
}

pub(crate) struct Layer {
    pub name: String,
    pub count: u64,
    pub bit: u32,
}

pub(crate) struct Layers {
    pub entries: Vec<Layer>,
    pub groups: [(&'static str, u32); 4],
    pub presets: [(&'static str, u32); 5],
    pub surface_mask: u32,
}

impl Layers {
    pub fn from_inventory(inventory: &Value) -> Result<Self, String> {
        let rows = inventory["layers"]
            .as_array()
            .filter(|rows| rows.len() == MESH_LAYERS)
            .ok_or("Incomplete layer inventory.")?;
        let mut entries = Vec::with_capacity(MESH_LAYERS + 1);
        let (mut bones, mut muscles, mut support, mut organs, mut skin, mut eyes) =
            (0, 0, 0, 0, HAIR, 0);
        for (i, row) in rows.iter().enumerate() {
            // The renderer assigns bits in inventory order, independent of the UI groups.
            let bit = 1 << i;
            if bit & AVAILABLE == 0 {
                continue;
            }
            let raw = row["name"].as_str().ok_or("Missing layer name.")?;
            let (mask, label) = match raw.as_bytes() {
                [b'T', b'0'..=b'9', b'0'..=b'9', ..] => {
                    let mask = match &raw[..3] {
                        "T01" | "T03" | "T04" => &mut muscles,
                        "T02" | "T10" => &mut support,
                        "T05" | "T06" | "T07" | "T08" => &mut organs,
                        "T09" => &mut skin,
                        "T11" | "T12" => &mut eyes,
                        _ => return Err("Unmapped layer.".into()),
                    };
                    (
                        mask,
                        raw[3..].strip_prefix(char::is_whitespace).unwrap_or(raw),
                    )
                }
                _ => (&mut bones, raw),
            };
            *mask |= bit;
            entries.push(Layer {
                name: label.split_whitespace().collect::<Vec<_>>().join(" "),
                count: row["meshes"].as_u64().ok_or("Missing mesh count.")?,
                bit,
            });
        }
        entries.push(Layer {
            name: "Hair".into(),
            count: inventory["regions"]
                .as_u64()
                .ok_or("Missing hair regions.")?,
            bit: HAIR,
        });
        let surface_mask = skin | eyes;
        Ok(Self {
            entries,
            surface_mask,
            groups: [
                ("Skeleton", bones),
                ("Support & movement", muscles | support),
                ("Internal systems", organs),
                ("Surface & eyes", surface_mask),
            ],
            presets: [
                ("all", AVAILABLE),
                ("skeleton", bones),
                ("muscles", bones | muscles),
                ("organs", organs),
                ("skin", surface_mask),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::f64::consts::{FRAC_PI_2, PI};

    #[test]
    fn stride_fits_feet_without_overriding_manual_camera_changes() {
        for mode in ["leftFoot", "rightFoot", "feet"] {
            let mut view = View::default();
            view.reframe(mode.into());
            let rest = view.clone();
            view.fit_stride(true);
            assert!(view.zoom < rest.zoom && view.pitch < rest.pitch);
            view.fit_stride(false);
            assert_eq!(view.zoom, rest.zoom);
            view.adjust(0.1, -0.3, 0.75);
            let edited = view.clone();
            view.fit_stride(true);
            assert_eq!((view.zoom, view.pitch), (edited.zoom, edited.pitch));
        }
    }

    #[test]
    fn reviewed_layers_keep_the_original_blender_indices() {
        assert_eq!(REVIEWED.count_ones(), 23);
        assert_eq!(REVIEWED & HAIR, HAIR);
        for i in 0..MESH_LAYERS {
            assert_eq!(REVIEWED & (1 << i) != 0, ![15, 17, 18].contains(&i));
        }
    }

    #[test]
    fn camera_snapshot_accepts_missing_pan_and_exports_camel_case() {
        let mut view: View = serde_json::from_value(json!({
            "yaw": 0, "pitch": 0, "zoom": 1, "mask": 67108863, "focus": "full"
        }))
        .unwrap();
        assert_eq!((view.pan_x, view.pan_y, view.mask), (0., 0., ALL));
        view.pan_x = 0.25;
        let snapshot = serde_json::to_value(view).unwrap();
        assert_eq!(snapshot["panX"], 0.25);
        assert_eq!(snapshot["panY"], 0.);
    }

    #[test]
    fn reframe_preserves_direction_and_reset_preserves_layers() {
        let mut view = View {
            yaw: FRAC_PI_2,
            pitch: 0.3,
            pan_x: 0.25,
            pan_y: -0.4,
            mask: HAIR,
            ..View::default()
        };
        for (preset, anchor, zoom) in [
            ("head", 1.598, 6.),
            ("torso", 1.185, 2.7),
            ("legs", 0.435, 2.1),
        ] {
            view.reframe(preset.into());
            assert_eq!((view.focus_y(), view.zoom), (Some(anchor), zoom));
            assert_eq!((view.pitch, view.pan_x, view.pan_y), (0., 0., 0.));
            view.adjust(0., 0., 100.);
            assert_eq!(view.yaw, FRAC_PI_2);
            assert_eq!(view.zoom, if preset == "head" { 16. } else { 6. });
        }
        view.reset();
        assert_eq!(
            (view.focus_y(), view.zoom, view.yaw, view.mask),
            (None, 1., 0., HAIR)
        );
    }

    #[test]
    fn orbit_follows_pointer_and_clamps_extremes() {
        let mut view = View::default();
        view.orbit_drag(50., 25.);
        assert!((view.yaw + 0.4).abs() < 1e-12);
        assert_eq!(view.pitch, 0.2);
        view.orbit_drag(-50., 500.);
        assert!(view.yaw.abs() < 1e-12);
        assert_eq!(view.pitch, 1.5);
        view.adjust(PI + 0.1, -4., 0.001);
        assert!((view.yaw + PI - 0.1).abs() < 1e-12);
        assert_eq!((view.pitch, view.zoom), (-1.5, 0.5));
    }

    #[test]
    fn pan_excludes_canvas_gutters() {
        let mut view = View::default();
        let image = [1100., 1200.];
        view.pan(55., 120., [900., 600.], image);
        assert_eq!((view.pan_x, view.pan_y), (0.1, 0.2));
        view.pan(-55., -120., [550., 900.], image);
        assert_eq!((view.pan_x, view.pan_y), (0., 0.));
        view.pan(5000., -5000., image, image);
        view.pan(-5000., 5000., [0., 0.], image);
        assert_eq!((view.pan_x, view.pan_y), (0.5, -0.5));
    }

    #[test]
    fn groups_and_presets_keep_inventory_bits_and_last_visible_layer() {
        let mut rows = vec![json!({"name":"Bone", "meshes":1}); 25];
        for i in 1..=12 {
            rows[10 + i]["name"] = json!(format!("T{i:02}   Tissue   {i}"));
        }
        rows[24]["name"] = json!("Thorax");
        let mut inventory = json!({"layers":rows, "regions":22});
        let layers = Layers::from_inventory(&inventory).unwrap();
        assert_eq!(layers.entries[11].name, "Tissue 1");
        assert_eq!(layers.entries[24].name, "Thorax");
        let hair = &layers.entries[25];
        assert_eq!(
            (hair.name.as_str(), hair.count, hair.bit),
            ("Hair", 22, HAIR)
        );
        let bones = ((1 << 11) - 1) | (3 << 23);
        assert_eq!(
            layers.groups,
            [
                ("Skeleton", bones),
                ("Support & movement", (15 << 11) | (1 << 20)),
                ("Internal systems", 15 << 15),
                ("Surface & eyes", HAIR | (1 << 19) | (3 << 21)),
            ]
        );
        assert_eq!(
            layers.presets,
            [
                ("all", ALL),
                ("skeleton", bones),
                ("muscles", bones | (0b1101 << 11)),
                ("organs", 15 << 15),
                ("skin", HAIR | (1 << 19) | (3 << 21)),
            ]
        );
        assert_eq!(layers.surface_mask, layers.presets[4].1);
        let mut view = View::default();
        assert!(view.toggle(ALL ^ HAIR, false));
        assert!(!view.toggle(HAIR, false));
        assert_eq!(view.mask, HAIR);
        assert!(view.toggle(bones, true));
        assert_eq!(view.mask, bones | HAIR);
        inventory["layers"][11]["name"] = json!("T13 Unassigned");
        assert!(Layers::from_inventory(&inventory).is_err());
    }
}
