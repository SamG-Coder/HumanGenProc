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
    let strands = renderer.haircut(look.haircut, seed)?;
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
        if a.face == [0; 8] {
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
    for (i, id) in FIELDS.into_iter().enumerate() {
        on(&el(id), "input", move |_| {
            let value = input(id).value_as_number() as i8;
            with_editor(|editor| {
                let look = &mut editor.look;
                match i {
                    0..=7 => look.face[i] = value,
                    8 => look.tone = value,
                    9 => look.warmth = value,
                    _ => look.freckles = value as u8,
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
    choices("cut", &CUTS, |a, v| a.haircut = v, false);
    choices("pigment", &HAIR, |a, v| a.pigment = v, true);
    choices("knit", &PATTERNS, |a, v| a.knit = v, false);
    choices("dye", &DYE, |a, v| a.dye = v, true);
    on(&el("randomFace"), "click", |_| {
        commit(|a| a.face = Identity::portrait(random()))
    });
    on(&el("resetFace"), "click", |_| commit(|a| a.face = [0; 8]));
    on(&el("resetSkin"), "click", |_| {
        commit(|a| {
            a.tone = 0;
            a.warmth = 0;
            a.freckles = 0;
            a.iris = 0;
        })
    });
    for (id, focus) in [
        ("inspectFace", "head"),
        ("inspectHair", "head"),
        ("showBody", "full"),
    ] {
        on(&el(id), "click", move |_| {
            with_editor(|e| e.view.reframe(focus.into()));
            request_draw();
        });
    }
}
