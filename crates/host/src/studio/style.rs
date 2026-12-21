//! All style edits affect the current device in place. Only changing the
//! cut, seed or skin fit needs new follicles or strand geometry.
use super::{
    Editor,
    dom::{count, create, el, input, on, text},
    edited, random, request_draw, with_editor,
};
use crate::identity::{CUTS, DYE, HAIR, IRIS, Identity, PATTERNS};
use human_body_render::Appearance;
use wasm_bindgen::UnwrapThrowExt;

const FIELDS: [&str; 11] = [
    "faceWidth",
    "jawWidth",
    "chinLength",
    "cheekbones",
    "noseWidth",
    "noseDepth",
    "browHeight",
    "eyeSpacing",
    "skinTone",
    "skinWarmth",
    "freckles",
];

// Colours are specified in display sRGB. The pigment shader samples linear
// light, while the knit shader transforms its own base dye.
fn srgb(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((hex >> shift) & 255) as f32 / 255.)
}

fn pigment(index: u8, palette: &[u32]) -> [f32; 4] {
    if index == 0 {
        return [0.; 4];
    }
    let [r, g, b] = srgb(palette[index as usize - 1]).map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.]
}

impl Identity {
    fn appearance(self, seed: u32) -> Appearance {
        let [r, g, b] =
            srgb([0x293543, 0x333336, 0x21473e, 0x204b7a, 0x643344, 0x556378][self.dye as usize]);
        let [a, b1, c, d, e, f, g1, h] = self.face.map(|n| f32::from(n) / 100.);
        Appearance {
            shape: [a, b1, c, d],
            sculpt: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.sculpt[4 * i + j]) / 100.)
            }),
            contours: self.contours.map(|v| f32::from(v) / 100.),
            detail: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.detail[i * 4 + j]) / 100.)
            }),
            regions: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.regions[i * 4 + j]) / 100.)
            }),
            features: [e, f, g1, h],
            style: [f32::from(self.knit), r, g, b],
            skin: [
                f32::from(self.tone) / 100.,
                f32::from(self.warmth) / 100.,
                f32::from(self.freckles) / 100.,
                seed as f32 / 999999.,
            ],
            iris: pigment(
                self.iris,
                &[0x5483ad, 0x82919b, 0x648766, 0x8e773d, 0x70442b],
            ),
            hair: pigment(
                self.pigment,
                &[0x201c1b, 0x54331e, 0x773923, 0x926338, 0xc19961, 0xa9a5a1],
            ),
        }
    }
}

pub(super) fn apply(editor: &mut Editor, look: Identity) -> Result<(), String> {
    let seed = editor.seed.unwrap_or(511);
    let renderer = &mut editor.body.renderer;
    let strands = renderer.haircut_profile(look.haircut, seed, look.scalp_profile)?;
    renderer.set_appearance(look.appearance(seed));
    editor.look = look;
    text("scalpStrands", &count(strands as u64));
    el("studio")
        .dataset()
        .set("gpuBytes", &renderer.geometry_bytes().to_string())
        .unwrap_throw();
    Ok(())
}

fn summary(a: &Identity) {
    text(
        "faceSummary",
        if a.face == [0; 8]
            && a.regions == [0; 32]
            && a.detail[..4] == [0; 4]
            && a.contours == [0; 4]
            && a.sculpt[..12] == [0; 12]
        {
            "Original"
        } else {
            "Custom"
        },
    );
    text("skinSummary", IRIS[a.iris as usize]);
    text("cutSummary", CUTS[a.haircut as usize]);
    text("knitSummary", PATTERNS[a.knit as usize]);
}

pub(super) fn sync(a: &Identity) {
    summary(a);
    super::dom::select("scalpProfile").set_selected_index(i32::from(a.scalp_profile));
    for (i, n) in a
        .regions
        .iter()
        .chain(&a.detail)
        .chain(&a.contours)
        .chain(&a.sculpt)
        .enumerate()
    {
        let id = format!("region{i}");
        input(&id).set_value_as_number(f64::from(*n));
        text(&format!("{id}Out"), &n.to_string());
    }
    for (id, n) in
        FIELDS.into_iter().zip(
            a.face
                .into_iter()
                .chain([a.tone, a.warmth, a.freckles as i8]),
        )
    {
        input(id).set_value_as_number(f64::from(n));
        text(&format!("{id}Out"), &n.to_string());
    }
    for (group, idx, n) in [
        ("iris", a.iris, IRIS.len()),
        ("cut", a.haircut, CUTS.len()),
        ("pigment", a.pigment, HAIR.len()),
        ("knit", a.knit, PATTERNS.len()),
        ("dye", a.dye, DYE.len()),
    ] {
        for i in 0..n {
            let active = i == usize::from(idx);
            el(&format!("{group}{i}"))
                .set_attribute("aria-pressed", if active { "true" } else { "false" })
                .unwrap_throw();
        }
    }
    for (group, label) in [
        ("iris", IRIS[a.iris as usize]),
        ("pigment", HAIR[a.pigment as usize]),
        ("dye", DYE[a.dye as usize]),
    ] {
        text(&format!("{group}Name"), label);
    }
}

pub(super) fn hair_preset(cut: u8, profile: u8) {
    commit(|look| {
        look.haircut = cut;
        look.scalp_profile = profile;
    })
}

fn commit(update: impl FnOnce(&mut Identity)) {
    let result = with_editor(|e| {
        let mut next = e.look;
        update(&mut next);
        if next == e.look {
            return Ok(false);
        }
        apply(e, next)?;
        sync(&next);
        Ok::<_, String>(true)
    });
    match result {
        Some(Ok(true)) => {
            edited();
            request_draw();
        }
        Some(Err(error)) => text("notice", &error),
        _ => {}
    }
}

fn choices(group: &'static str, labels: &[&str], assign: fn(&mut Identity, u8), swatches: bool) {
    for (i, &name) in labels.iter().enumerate() {
        let id = format!("{group}{i}");
        if swatches {
            let b = create("button");
            b.set_id(&id);
            b.set_attribute("aria-label", name).unwrap_throw();
            b.set_title(name);
            el(group).append_child(&b).unwrap_throw();
        }
        on(&el(&id), "click", move |_| {
            commit(|next| assign(next, i as u8))
        });
    }
}

pub(super) fn bind() {
    // Insert each control next to its anatomical neighbours.
    for (i, (after, name)) in [
        (10, "Upper lid"),
        (10, "Lower lid"),
        (10, "Lid hood"),
        (10, "Eye opening"),
        (15, "Bridge curve"),
        (15, "Nostril flare"),
        (15, "Tip rotation"),
        (27, "Philtrum"),
        (27, "Cupid's bow"),
        (27, "Corner depth"),
        (6, "Forehead arc"),
        (6, "Temple depth"),
        (39, "Visible ageing"),
        (39, "Pore detail"),
        (39, "Pigment variation"),
        (39, "Under-eye shade"),
    ]
    .into_iter()
    .enumerate()
    .rev()
    {
        let anchor = el(&format!("region{after}Label"));
        let label = create("label");
        label.set_id(&format!("region{}Label", 44 + i));
        label.set_text_content(Some(name));
        anchor
            .parent_node()
            .unwrap_throw()
            .insert_before(&label, anchor.next_sibling().as_ref())
            .unwrap_throw();
    }
    for i in 0..60 {
        let id = format!("region{i}");
        let label = el(&format!("{id}Label"));
        label.set_attribute("for", &id).unwrap_throw();
        label.set_class_name("morph");
        let slider = create("input");
        slider.set_id(&id);
        for (key, value) in [
            ("type", "range"),
            (
                "min",
                if (36..40).contains(&i) || i >= 56 {
                    "0"
                } else {
                    "-100"
                },
            ),
            ("max", "100"),
            ("value", "0"),
        ] {
            slider.set_attribute(key, value).unwrap_throw();
        }
        let output = create("output");
        output.set_id(&format!("{id}Out"));
        output.set_attribute("for", &id).unwrap_throw();
        label.append_child(&slider).unwrap_throw();
        label.append_child(&output).unwrap_throw();
    }
    for i in 0..FIELDS.len() + 60 {
        let id = FIELDS.get(i).map_or_else(
            || format!("region{}", i - FIELDS.len()),
            |id| id.to_string(),
        );
        on(&el(&id), "input", move |_| {
            let value = input(&id).value_as_number() as i8;
            with_editor(|editor| {
                let look = &mut editor.look;
                match i {
                    0..=7 => look.face[i] = value,
                    8 => look.tone = value,
                    9 => look.warmth = value,
                    10 => look.freckles = value as u8,
                    _ if i < FIELDS.len() + 32 => look.regions[i - FIELDS.len()] = value,
                    _ if i < FIELDS.len() + 40 => look.detail[i - FIELDS.len() - 32] = value,
                    _ if i < FIELDS.len() + 44 => look.contours[i - FIELDS.len() - 40] = value,
                    _ => look.sculpt[i - FIELDS.len() - 44] = value,
                }
                editor
                    .body
                    .renderer
                    .set_appearance(look.appearance(editor.seed.unwrap_or(511)));
                text(&format!("{id}Out"), &value.to_string());
                summary(look);
            });
            edited();
            request_draw();
        });
    }
    choices("iris", &IRIS, |a, v| a.iris = v, true);
    let profile = super::dom::select("scalpProfile");
    for name in [
        "Original sides",
        "Fuller sides and nape",
        "Receding crown",
        "Ear-length waves",
        "Loose curls",
        "Hand-cut crop",
        "Long part",
    ] {
        let row = create("option");
        row.set_text_content(Some(name));
        profile.append_child(&row).unwrap_throw();
    }
    on(&profile, "change", |_| {
        commit(|a| a.scalp_profile = super::dom::select("scalpProfile").selected_index() as u8)
    });

    choices("pigment", &HAIR, |a, v| a.pigment = v, true);
    choices("knit", &PATTERNS, |a, v| a.knit = v, false);
    choices("dye", &DYE, |a, v| a.dye = v, true);
    on(&el("randomFace"), "click", |_| {
        let n = random();
        commit(|a| {
            a.face = Identity::portrait(n);
            a.sculpt[..12].copy_from_slice(&Identity::sculpt(n)[..12]);
            a.contours = Identity::contours(n);
            a.detail[..4].copy_from_slice(&Identity::details(n)[..4]);
            a.regions = Identity::regions(n)
        })
    });
    on(&el("resetFace"), "click", |_| {
        commit(|a| {
            a.face = [0; 8];
            a.sculpt[..12].fill(0);
            a.contours = [0; 4];
            a.detail[..4].fill(0);
            a.regions = [0; 32];
        })
    });
    on(&el("classicFace"), "click", |_| {
        let seed = with_editor(|e| e.seed).flatten();
        commit(|a| {
            a.face = seed.map(Identity::portrait).unwrap_or_default();
            a.sculpt[..12].fill(0);
            a.contours = [0; 4];
            a.detail[..4].fill(0);
            a.regions = [0; 32];
        })
    });
    on(&el("seedFace"), "click", |_| {
        let look = with_editor(|e| {
            e.english
                .map(|i| crate::english::design(i).0)
                .unwrap_or_else(|| Identity::seeded(e.seed))
        })
        .unwrap_or_default();
        commit(|a| {
            a.face = look.face;
            a.sculpt[..12].copy_from_slice(&look.sculpt[..12]);
            a.contours = look.contours;
            a.detail[..4].copy_from_slice(&look.detail[..4]);
            a.regions = look.regions
        })
    });
    on(&el("resetSkin"), "click", |_| {
        commit(|a| {
            a.tone = 0;
            a.warmth = 0;
            a.sculpt[12..].fill(0);
            a.detail[4..].fill(0);
            a.freckles = 0;
            a.iris = 0;
        })
    });
    for (id, focus) in [
        ("inspectFace", "head"),
        ("inspectSkull", "head"),
        ("inspectHair", "head"),
        ("showBody", "full"),
    ] {
        on(&el(id), "click", move |_| {
            match id {
                "inspectSkull" => super::stream::select((1 << 1) | (1 << 2) | (1 << 3) | (1 << 7)),
                "inspectFace" => el("skin").click(),
                _ => {}
            }
            with_editor(|e| e.view.reframe(focus.into()));
            request_draw();
        });
    }
}
