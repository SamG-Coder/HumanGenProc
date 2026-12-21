//! Character inspector. Listeners live for the page, while the committed
//! settings live with the editor and can be reapplied to a new assembly.
use super::dom::{count, create, document, el, input, on, select, text};
use super::{change_fat, edited, request_draw, with_editor};
use crate::body::{Body, GroomReport, studio_height};
use crate::design::{
    DEFAULT_DIET, Groom, REFERENCE_CM, Settings, diet_energy, fat_percent, original,
};
use human_life::{diet, fat, hair::REGIONS, height, recipe::Recipe};
use serde_json::Value;
use wasm_bindgen::{JsCast, UnwrapThrowExt};
use web_sys::{Event, HtmlDetailsElement, KeyboardEvent};

const DIET: [&str; 4] = ["dietProtein", "dietCarbs", "dietFat", "dietDays"];

pub(super) struct Design {
    settings: Settings,
    fresh: bool,
    region: usize,
    beard_max: f64,
    beard_guides: u64,
    beard_mean: f64,
}

const DENSITIES: [&str; 3] = ["cheekDensity", "chinDensity", "lipDensity"];

fn beard_max(mm: f64) -> f64 {
    (mm * 2.).ceil() / 2.
}

impl Design {
    pub(super) fn new(body: &Body, recipe: Option<&Recipe>, key: &str) -> Result<Self, String> {
        Self::from_recipe(recipe, key, beard_max(body.beard_max()))
    }

    fn from_recipe(recipe: Option<&Recipe>, key: &str, beard_max: f64) -> Result<Self, String> {
        Ok(Self {
            settings: Settings::new(recipe, key, beard_max)?,
            fresh: true,
            region: REGIONS.iter().position(|r| r.name == "Chest").unwrap_or(0),
            beard_max,
            beard_guides: 0,
            beard_mean: 0.,
        })
    }

    /// Build a candidate against the staged banks, validating every report
    /// before publishing the new GPU pages or changing the live controls.
    pub(super) fn switch(
        &mut self,
        body: &mut Body,
        inventory: &mut Value,
        key: &str,
        changes: human_assembly::states::Composition,
        start: Option<Option<&Recipe>>,
    ) -> Result<(), String> {
        let previous_max = self.beard_max;
        let ((mut candidate, lengths, energy), report) = body.preset(key, changes, |mm| {
            let max = beard_max(mm);
            let next = if let Some(recipe) = start {
                Self::from_recipe(recipe, key, max)?
            } else {
                let mut groom = self.settings.groom;
                groom.restrict_beard(max);
                Self {
                    settings: Settings {
                        fat: fat_percent(key)?,
                        groom,
                        ..self.settings
                    },
                    beard_max: max,
                    ..*self
                }
            };
            let lengths = studio_height(next.height_cm())?;
            let energy = diet_energy(next.settings.diet)?;
            let groom = next.settings.groom;
            Ok(((next, lengths, energy), groom))
        })?;
        candidate.record_groom(report, inventory);
        candidate.sync(previous_max, lengths, energy);
        *self = candidate;
        Ok(())
    }

    pub(super) fn apply(
        &mut self,
        body: &mut Body,
        inventory: &mut Value,
        key: &str,
    ) -> Result<(), String> {
        let mut groom = self.settings.groom;
        let previous_max = self.beard_max;
        if !self.fresh {
            let capture = fat_percent(key)?;
            // Reloading the same 12% base must retain a lean estimate.
            if self.settings.fat.max(12) != capture {
                self.settings.fat = capture;
            }
            self.beard_max = beard_max(body.beard_max());
            groom.restrict_beard(self.beard_max);
        }
        // Fresh assemblies already have the unmodified body guide banks and
        // dormant beard. Avoid copying them for an untouched reference.
        if groom.enabled || groom.trimmed() != 0 {
            self.apply_groom(groom, body, inventory)?;
        } else {
            self.settings.groom = groom;
        }
        self.sync(
            previous_max,
            studio_height(self.height_cm())?,
            diet_energy(self.settings.diet)?,
        );
        Ok(())
    }

    fn sync(&mut self, previous_max: f64, lengths: height::Preview, energy: diet::Energy) {
        self.reset_fat();
        if self.fresh {
            show_muscle(self.settings.muscle_gain);
            let cm = self.height_cm();
            input("heightCm").set_value_as_number(cm);
            show_height(cm, lengths);
            set_diet(self.settings.diet);
            show_diet(energy);
            select("hairRegion").set_value(REGIONS[self.region].name);
            self.show_hair();
        }
        if self.fresh || self.settings.groom.enabled || previous_max != self.beard_max {
            self.show_beard();
        }
        self.fresh = false;
    }

    pub(super) fn height_cm(&self) -> f64 {
        self.settings.height_cm
    }

    pub(super) fn snapshot(&self) -> Result<(Value, Value), String> {
        // Block export while a field is incomplete. Sliders can also have
        // uncommitted previews, so export the settings of the displayed body.
        read_diet()?;
        studio_height(number("heightCm")?)?;
        Ok(self.settings.snapshot())
    }

    pub(super) fn set_percent(&mut self, percent: u32) -> bool {
        let changed = self.settings.fat != percent;
        self.settings.fat = percent;
        changed
    }

    pub(super) fn composition(&self) -> [f32; 4] {
        // Fractional radius gain from a circular cross-section, length fixed.
        [
            12u32.saturating_sub(self.settings.fat) as f32,
            (1.0 + self.settings.muscle_gain as f32 * 0.01).sqrt() - 1.0,
            0.,
            0.,
        ]
    }

    pub(super) fn reset_fat(&self) {
        let percent = f64::from(self.settings.fat);
        input("fatPercent").set_value_as_number(percent);
        input("fatValue").set_value_as_number(percent);
        show_fat(self.settings.fat);
    }

    fn apply_groom(
        &mut self,
        next: Groom,
        body: &mut Body,
        inventory: &mut Value,
    ) -> Result<(), String> {
        let report = body.groom(&next)?;
        self.settings.groom = next;
        self.record_groom(report, inventory);
        Ok(())
    }

    fn record_groom(&mut self, report: GroomReport, inventory: &mut Value) {
        self.beard_guides = report.beard_guides;
        self.beard_mean = report.beard_mean;
        for (field, value) in [("strands", report.strands), ("points", report.points)] {
            inventory[field] = value.into();
            text(field, &count(value));
        }
    }
}

fn number(id: &str) -> Result<f64, &'static str> {
    let field = input(id);
    let value = field.value_as_number();
    if field.validity().valid() && value.is_finite() && value.abs() <= 9_007_199_254_740_991. {
        Ok(value)
    } else {
        Err("Enter a valid value.")
    }
}

fn formatted(value: f64) -> String {
    js_sys::Number::from(value).to_locale_string("en-GB").into()
}

/// Keep the measurement nodes in place during a drag.
fn rows(list: &str, entries: &[(&str, &str)]) {
    let list = el(list);
    for (label, id) in entries {
        let name = create("dt");
        let value = create("dd");
        name.set_text_content(Some(label));
        value.set_id(id);
        list.append_with_node_2(&name, &value).unwrap_throw();
    }
}

fn set_diet(values: [f64; 4]) {
    for (id, value) in DIET.into_iter().zip(values) {
        input(id).set_value_as_number(value);
    }
}

fn read_diet() -> Result<([f64; 4], diet::Energy), &'static str> {
    let [protein, carbs, fat, days] = DIET.map(number);
    let values = [protein?, carbs?, fat?, days?];
    Ok((values, diet_energy(values)?))
}

fn show_diet(energy: diet::Energy) {
    let daily = format!("{} kcal/day", formatted(energy.kcal_per_day));
    text("dietSummary", &daily);
    text(
        "dietResult",
        &format!("{daily} · {} kcal total", formatted(energy.total_kcal)),
    );
}

fn update_diet() {
    match read_diet() {
        Ok((values, energy)) => {
            show_diet(energy);
            if with_editor(|editor| editor.design.settings.diet = values).is_some() {
                edited();
            }
        }
        Err(error) => {
            text("dietSummary", "");
            text("dietResult", error);
        }
    }
}

fn show_height(cm: f64, lengths: height::Preview) {
    input("heightRange").set_value_as_number(cm);
    text("heightSummary", &format!("{} cm", formatted(cm)));
    text(
        "heightResult",
        &format!(
            "Hip height change {:+.1} mm",
            height::offsets(lengths.delta_m)[1] * 1000.
        ),
    );
    el("legLengths").set_hidden(false);
    let sides = |left: f64, right: f64| format!("{left:.1} / {right:.1} mm");
    text(
        "thigh",
        &sides(lengths.left_thigh_mm, lengths.right_thigh_mm),
    );
    text(
        "shank",
        &sides(lengths.left_shank_mm, lengths.right_shank_mm),
    );
}

fn update_height() {
    let result = number("heightCm").and_then(|cm| studio_height(cm).map(|lengths| (cm, lengths)));
    match result {
        Ok((cm, lengths)) => {
            show_height(cm, lengths);
            let changed = with_editor(|editor| {
                let before = editor.design.height_cm();
                editor.design.settings.height_cm = cm;
                before != cm
            });
            if changed == Some(true) {
                edited();
                request_draw();
            }
        }
        Err(error) => {
            text("heightSummary", "");
            text("heightResult", error);
            el("legLengths").set_hidden(true);
        }
    }
}

fn set_height(cm: f64) {
    input("heightCm").set_value_as_number(cm);
    update_height();
}

fn show_muscle(value: u32) {
    for id in ["musclePercent", "muscleValue"] {
        input(id).set_value_as_number(f64::from(value));
    }
    text("muscleSummary", &format!("+{value}%"));
}
fn update_muscle() {
    let value = input("musclePercent").value_as_number() as u32;
    show_muscle(value);
    if with_editor(|e| {
        let gain = &mut e.design.settings.muscle_gain;
        let changed = *gain != value;
        *gain = value;
        changed
    }) == Some(true)
    {
        edited();
        request_draw();
    }
}

fn show_fat(current: u32) {
    let percent = input("fatPercent").value_as_number();
    el("fatMeasurements").set_hidden(percent < 12.);
    if percent < 12. {
        text("fatSummary", &format!("{percent}% est."));
        text(
            "fatResult",
            if percent == f64::from(current) {
                "Estimated from regional surface movement."
            } else {
                "Release to update the model."
            },
        );
        return;
    }
    let Ok(sample) = fat::sample(percent) else {
        return;
    };
    text("fatSummary", &format!("{percent}%"));
    text(
        "fatResult",
        if percent == f64::from(current) {
            ""
        } else {
            "Release to update the model."
        },
    );
    text("skinShift", &format!("{:.2} mm", sample.skin_mm));
    text("envelopeShift", &format!("{:.2} mm", sample.envelope_mm));
    for (id, litres) in [
        ("trunkGain", sample.trunk_gain_l),
        ("armGain", sample.arm_gain_l),
        ("legGain", sample.leg_gain_l),
        ("headGain", sample.head_neck_gain_l),
    ] {
        text(id, &format!("{litres:.2} L"));
    }
}

fn preview_fat() {
    with_editor(|editor| show_fat(editor.design.settings.fat));
}

fn commit_fat() {
    let percent = input("fatPercent").value_as_number();
    if !(5.0..=32.0).contains(&percent) {
        return;
    }
    let Ok(sample) = fat::sample(percent.max(12.)) else {
        return;
    };
    let Some(changed) = with_editor(|editor| sample.key != editor.key) else {
        return;
    };
    if changed {
        text("fatResult", "Updating model…");
    }
    // Also notify the loader if the user moves back to the original key
    // before an earlier request finishes.
    change_fat(sample.key.into(), percent as u32);
}

fn populate_regions() {
    let field = select("hairRegion");
    let groups = ["Torso", "Face", "Arms and legs"].map(|name| {
        let group = create("optgroup");
        group.set_attribute("label", name).unwrap_throw();
        field.append_child(&group).unwrap_throw();
        group
    });
    for region in REGIONS {
        let name = region.name;
        let group = if ["lash", "Brow", "facial"].iter().any(|s| name.contains(s)) {
            &groups[1]
        } else if ["arm", "Hand", "leg", "Thigh", "Foot"]
            .iter()
            .any(|s| name.contains(s))
        {
            &groups[2]
        } else {
            &groups[0]
        };
        let option = create("option");
        option.set_text_content(Some(name));
        group.append_child(&option).unwrap_throw();
    }
}

fn set_length(range: &str, field: &str, mm: f64, max: f64) {
    for id in [range, field] {
        let control = input(id);
        control.set_max(&max.to_string());
        control.set_value_as_number(mm);
    }
}

impl Design {
    fn hair_label(&self) {
        let region = REGIONS[self.region];
        let hair = input("hairMm");
        let length = if hair.value_as_number() == original(self.region) {
            "Original".into()
        } else {
            format!("{} mm", hair.value())
        };
        text(
            "hairResult",
            &format!(
                "{length} · {} guides · Mean at rest {:.2} mm",
                count(region.active as u64),
                region.mean_mm
            ),
        );
    }

    fn show_hair(&self) {
        let groom = &self.settings.groom;
        set_length(
            "hairMm",
            "hairValue",
            groom.limits[self.region],
            original(self.region),
        );
        text(
            "hairSummary",
            &match groom.trimmed() {
                0 => "Original".into(),
                1 => "1 region edited".into(),
                n => format!("{n} regions edited"),
            },
        );
        input("hairDensity").set_value_as_number(groom.density[self.region].into());
        input("hairThickness").set_value_as_number(groom.thickness[self.region].into());
        select("browStyle").set_value(&groom.brow_style.to_string());
        self.hair_label();
    }

    fn show_beard(&self) {
        let groom = &self.settings.groom;
        let enable = input("beardEnable");
        enable.set_disabled(self.beard_max == 0.);
        enable.set_checked(groom.enabled);
        set_length(
            "beardMm",
            "beardValue",
            groom.trim,
            groom.ceiling(self.beard_max),
        );
        select("beardPattern").set_disabled(groom.beard_style == 0);
        select("beardPattern").set_value(&groom.pattern.to_string());
        select("beardGrain").set_disabled(groom.beard_style == 0);
        select("beardGrain").set_value(&groom.grain.to_string());
        select("beardStyle").set_disabled(self.beard_max == 0.);
        select("beardStyle").set_value(&groom.beard_style.to_string());
        for (id, n) in DENSITIES.into_iter().zip(groom.beard_density) {
            input(id).set_disabled(!groom.enabled);
            input(id).set_value_as_number(n.into());
        }
        input("beardDays").set_value_as_number(f64::from(groom.days));
        for id in ["beardMm", "beardValue", "beardDays"] {
            input(id).set_disabled(!groom.enabled);
        }
        if self.beard_max == 0. {
            text("beardSummary", "Unavailable");
            text("beardResult", "Beard pack unavailable");
        } else if !groom.enabled {
            text("beardSummary", "Off");
            text("beardResult", "");
        } else {
            let trim = format!("{} mm cut", groom.trim);
            let mean = self.beard_mean;
            if groom.days == 0 {
                text("beardSummary", &trim);
            } else {
                text("beardSummary", &format!("Mean {mean:.1} mm"));
            }
            text(
                "beardResult",
                &format!(
                    "{trim} · {} guides · Mean {mean:.2} mm · {}",
                    count(self.beard_guides),
                    match groom.beard_style {
                        0 => "Source lengths",
                        4 => "Procedural up to 24 mm",
                        _ => "Procedural up to 65 mm",
                    }
                ),
            );
        }
    }

    pub(super) fn groom(&self) -> Groom {
        self.settings.groom
    }

    pub(super) fn styled(&self, index: usize) -> Result<Groom, String> {
        self.next_groom(Edit::Preset(index))
    }

    pub(super) fn brows(&self, index: u8) -> Groom {
        Groom {
            brow_style: index,
            ..self.settings.groom
        }
    }

    fn next_groom(&self, edit: Edit) -> Result<Groom, String> {
        let mut next = self.settings.groom;
        match edit {
            Edit::Hair => next.limits[self.region] = number("hairMm")?,
            Edit::HairProfile => {
                next.density[self.region] = number("hairDensity")? as u8;
                next.thickness[self.region] = number("hairThickness")? as u8;
            }
            Edit::Brows => next.brow_style = select("browStyle").selected_index() as u8,
            Edit::ShaveBody => {
                for (i, region) in REGIONS.iter().enumerate() {
                    if !region.name.starts_with("Brow ")
                        && !region.name.contains("lashes")
                        && region.name != "Fine facial hair"
                    {
                        next.limits[i] = 0.;
                    }
                }
            }
            Edit::RestoreHair => {
                next.limits[self.region] = original(self.region);
                next.density[self.region] = 100;
                next.thickness[self.region] = 100;
            }
            Edit::BeardProfile => {
                for (i, id) in DENSITIES.iter().enumerate() {
                    next.beard_density[i] = number(id)? as u8;
                }
            }
            Edit::Preset(index) => {
                let (_, recipe) = crate::english::design(index);
                next.enabled = recipe.beard && self.beard_max > 0.;
                next.trim = f64::from(recipe.beard_step) / 2.;
                next.days = recipe.beard_days;
                next.beard_style = recipe.beard_style;
                next.grain = recipe.beard_grain;
                next.pattern = recipe.beard_pattern;
                next.restrict_beard(self.beard_max);
            }
            Edit::Style => {
                let style = select("beardStyle").selected_index() as u8;
                if style != 0 && next.beard_style == 0 {
                    next.trim = 24.;
                }
                next.beard_style = style;
                next.pattern = select("beardPattern").selected_index() as u8;
                next.grain = select("beardGrain").selected_index() as u8;
                next.enabled = true;
                next.restrict_beard(self.beard_max);
            }
            Edit::Beard => next.enabled = input("beardEnable").checked() && self.beard_max > 0.,
            Edit::Trim => next.trim = number("beardMm")?,
            Edit::Days => next.days = number("beardDays")? as u32,
            Edit::RestoreBeard => {
                next = Groom {
                    limits: next.limits,
                    density: next.density,
                    thickness: next.thickness,
                    brow_style: next.brow_style,
                    ..Groom::original(self.beard_max)
                }
            }
            Edit::RestoreBoth => next = Groom::original(self.beard_max),
        }
        Ok(next)
    }
}

#[derive(Clone, Copy)]
enum Edit {
    HairProfile,
    Brows,
    ShaveBody,
    BeardProfile,
    Preset(usize),
    Style,
    Hair,
    RestoreHair,
    Beard,
    Trim,
    Days,
    RestoreBeard,
    RestoreBoth,
}

pub(super) fn brow_preset(index: u8) {
    select("browStyle").set_selected_index(i32::from(index));
    commit_groom(Edit::Brows);
}

pub(super) fn beard_preset(index: usize) {
    commit_groom(Edit::Preset(index));
}

fn commit_groom(edit: Edit) {
    let changed = with_editor(|editor| {
        let design = &mut editor.design;
        let result = design.next_groom(edit).and_then(|next| {
            if next == design.settings.groom {
                return Ok(false);
            }
            design.apply_groom(next, &mut editor.body, &mut editor.inventory)?;
            Ok(true)
        });
        // Restore the committed controls even if validation or uploading the
        // proposed curves failed. Never recompute the other panel on a drag.
        let hair = matches!(
            edit,
            Edit::Hair | Edit::RestoreHair | Edit::HairProfile | Edit::Brows | Edit::ShaveBody
        );
        if hair || matches!(edit, Edit::RestoreBoth) {
            design.show_hair();
        }
        if !hair {
            design.show_beard();
        }
        match result {
            Ok(changed) => changed,
            Err(error) => {
                let output = if hair { "hairResult" } else { "beardResult" };
                text(output, &format!("Edit not applied. {error}"));
                false
            }
        }
    });
    if changed == Some(true) {
        edited();
        request_draw();
    }
}

/// Slider input only previews. Release or a valid numeric edit commits once.
fn pair(range: &'static str, field: &'static str, preview: fn(), commit: fn()) {
    on(&el(range), "input", move |_| {
        input(field).set_value(&input(range).value());
        preview();
    });
    on(&el(range), "change", move |_| commit());
    on(&el(field), "keydown", move |event| {
        if event.unchecked_ref::<KeyboardEvent>().key() == "Enter" {
            event.prevent_default();
            let _ = input(field).blur();
        }
    });
    on(&el(field), "change", move |_| {
        let typed = input(field);
        let slider = input(range);
        if typed.value().is_empty() || !typed.report_validity() {
            typed.set_value(&slider.value());
            return;
        }
        slider.set_value(&typed.value());
        preview();
        commit();
    });
    on(&el(field), "blur", move |_| {
        input(field).set_value(&input(range).value())
    });
}

fn bind_groom() {
    populate_regions();
    on(&el("browStyle"), "change", |_| commit_groom(Edit::Brows));
    on(&el("shaveBody"), "click", |_| commit_groom(Edit::ShaveBody));
    for (id, names) in [
        (
            "beardPattern",
            &[
                "Continuous",
                "Low cheek line",
                "Sparse cheeks",
                "Disconnected",
                "Patchy",
            ][..],
        ),
        ("beardGrain", &["Natural", "Straight", "Wavy", "Curly"][..]),
    ] {
        let menu = select(id);
        for (i, name) in names.iter().enumerate() {
            let option = create("option");
            option.set_attribute("value", &i.to_string()).unwrap_throw();
            option.set_text_content(Some(name));
            menu.append_child(&option).unwrap_throw();
        }
    }
    on(&el("beardPattern"), "change", |_| commit_groom(Edit::Style));
    on(&el("beardGrain"), "change", |_| commit_groom(Edit::Style));
    on(&el("beardStyle"), "change", |_| commit_groom(Edit::Style));
    for id in DENSITIES {
        on(&el(id), "change", |_| commit_groom(Edit::BeardProfile));
    }
    for id in ["hairDensity", "hairThickness"] {
        on(&el(id), "change", |_| commit_groom(Edit::HairProfile));
    }
    on(&el("hairRegion"), "change", |_| {
        let name = select("hairRegion").value();
        if let Some(index) = REGIONS.iter().position(|r| r.name == name) {
            with_editor(|editor| {
                editor.design.region = index;
                editor.design.show_hair();
            });
        }
    });
    pair(
        "hairMm",
        "hairValue",
        || {
            with_editor(|editor| editor.design.hair_label());
        },
        || commit_groom(Edit::Hair),
    );
    pair(
        "beardMm",
        "beardValue",
        || {
            text(
                "beardResult",
                &format!("{} mm cut", input("beardMm").value()),
            );
        },
        || commit_groom(Edit::Trim),
    );
    on(&el("beardEnable"), "change", |_| commit_groom(Edit::Beard));
    on(&el("beardDays"), "change", |_| commit_groom(Edit::Days));
    on(&el("groomReset"), "click", |_| {
        commit_groom(Edit::RestoreBoth)
    });
    on(&el("inspectBeard"), "click", |_| {
        el("skin").click();
        el("front").click();
        let focus = select("focus");
        focus.set_value("head");
        focus
            .dispatch_event(&Event::new("change").unwrap_throw())
            .unwrap_throw();
    });
}

fn reset(name: &str, action: fn()) {
    let query = format!("#simulation [data-reset='{name}']");
    let button = document()
        .query_selector(&query)
        .unwrap_throw()
        .unwrap_throw();
    on(&button, "click", move |_| action());
}

fn bind_sections() {
    let nodes = document()
        .query_selector_all("#simulation > details")
        .unwrap_throw();
    let sections: Vec<_> = (0..nodes.length())
        .map(|i| {
            nodes
                .item(i)
                .unwrap_throw()
                .unchecked_into::<HtmlDetailsElement>()
        })
        .collect();
    let label = || {
        let closed = document()
            .query_selector("#simulation > details:not([open])")
            .unwrap_throw()
            .is_some();
        text(
            "expandAll",
            if closed { "Expand all" } else { "Collapse all" },
        );
    };
    label();
    for section in &sections {
        on(section, "toggle", move |_| label());
    }
    on(&el("expandAll"), "click", move |_| {
        let open = sections.iter().any(|section| !section.open());
        for section in &sections {
            section.set_open(open);
        }
        label();
    });
}

pub(super) fn bind() {
    bind_sections();
    bind_groom();
    reset("hair", || commit_groom(Edit::RestoreHair));
    reset("beard", || commit_groom(Edit::RestoreBeard));

    rows(
        "shifts",
        &[("Skin", "skinShift"), ("Fat layer", "envelopeShift")],
    );
    rows(
        "gains",
        &[
            ("Trunk", "trunkGain"),
            ("Arms", "armGain"),
            ("Legs", "legGain"),
            ("Head and neck", "headGain"),
        ],
    );
    pair("musclePercent", "muscleValue", update_muscle, update_muscle);
    reset("muscle", || {
        input("musclePercent").set_value("0");
        update_muscle();
    });
    pair("fatPercent", "fatValue", preview_fat, commit_fat);
    reset("fat", || {
        input("fatPercent").set_value("12");
        input("fatValue").set_value("12");
        preview_fat();
        commit_fat();
    });

    rows(
        "legLengths",
        &[("Segment", "sides"), ("Thigh", "thigh"), ("Shank", "shank")],
    );
    text("sides", "Left / right");
    on(&el("heightRange"), "input", |_| {
        set_height(input("heightRange").value_as_number())
    });
    on(&el("heightCm"), "input", |_| update_height());
    on(&el("heightCm"), "blur", |_| {
        if let Some(cm) = with_editor(|editor| editor.design.height_cm())
            && number("heightCm") != Ok(cm)
        {
            set_height(cm);
        }
    });
    on(&el("compareHeight"), "click", |_| {
        set_height(height::ENGLAND_2024_MM / 10.)
    });
    reset("height", || set_height(REFERENCE_CM));

    for id in DIET {
        on(&el(id), "input", |_| update_diet());
    }
    reset("diet", || {
        set_diet(DEFAULT_DIET);
        update_diet();
    });
}
