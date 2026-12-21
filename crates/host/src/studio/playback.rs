//! Bind preview controls once. Advancing a frame only updates the timeline.
use super::dom::{document, el, input, on, select, text};
use super::{request_draw, with_editor};
use crate::transport::Clip;
pub(super) use crate::transport::Playback;
use human_body_render::motion::{IDLE_SECONDS, LOOK_SECONDS, WALK_SECONDS};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;
use web_sys::KeyboardEvent;

const CLIPS: [(&str, Clip); 3] = [
    ("motionWalk", Clip::Walk),
    ("motionIdle", Clip::Idle),
    ("motionLook", Clip::Look),
];

impl Playback {
    fn duration(&self) -> f64 {
        f64::from(match self.clip {
            Clip::Walk => WALK_SECONDS,
            Clip::Idle => IDLE_SECONDS,
            Clip::Look => LOOK_SECONDS,
        })
    }

    pub(super) fn snapshot(&self) -> Value {
        json!({
            "clip": self.clip.name(),
            "state": self.state(),
            "phase": self.phase,
            "speed": self.speed,
            "loop": self.looping,
            "timeSeconds": self.phase * self.duration(),
            "durationSeconds": self.duration(),
        })
    }

    fn timeline(&self) {
        let duration = self.duration();
        let time = format!("{:.2} / {duration:.2} s", self.phase * duration);
        let scrub = input("motionScrub");
        scrub.set_value_as_number(self.phase);
        scrub.set_attribute("aria-valuetext", &time).unwrap_throw();
        text("motionTime", &time);
    }

    pub(super) fn sync(&self) {
        let data = el("motionPanel").dataset();
        data.set("state", self.state()).unwrap_throw();
        data.set("clip", self.clip.name()).unwrap_throw();
        for (id, clip) in CLIPS {
            if self.clip == clip {
                input(id).set_checked(true);
            }
        }
        input("motionLoop").set_checked(self.looping);
        select("motionSpeed").set_value(&self.speed.to_string());
        text(
            "motionPlayLabel",
            if self.playing() { "Pause" } else { "Play" },
        );
        self.timeline();
    }

    pub(super) fn advance(&mut self, timestamp_ms: f64) -> bool {
        if !self.playing() {
            return false;
        }
        self.tick(timestamp_ms, self.duration());
        if self.playing() {
            self.timeline();
            true
        } else {
            // Non-looping playback has reached the end of this clip.
            self.sync();
            false
        }
    }
}

fn change(update: impl FnOnce(&mut Playback)) {
    if with_editor(|editor| {
        update(&mut editor.playback);
        editor.playback.sync();
    })
    .is_some()
    {
        request_draw();
    }
}

fn shortcut(event: KeyboardEvent) {
    if event.key() != " "
        || event.default_prevented()
        || event.is_composing()
        || event.ctrl_key()
        || event.meta_key()
        || event.alt_key()
        || event.shift_key()
        || !input("viewMotion").checked()
        || el("inspector").inert()
        || el("studio").hidden()
    {
        return;
    }
    // Keep native actions on controls, including Space on buttons and
    // Home / End on the range input.
    if let Some(target) = document().active_element()
        && target
            .closest("input, button, select, textarea, summary, a, [contenteditable]")
            .unwrap_throw()
            .is_some()
    {
        return;
    }
    event.prevent_default();
    if !event.repeat() {
        change(Playback::toggle);
    }
}

pub(super) fn bind() {
    on(&el("viewSimulation"), "change", |_| {
        change(Playback::design)
    });
    on(&el("viewMotion"), "change", |_| change(Playback::motion));
    for (id, clip) in CLIPS {
        on(&el(id), "change", move |_| change(|p| p.start(clip)));
    }
    on(&el("motionPlay"), "click", |_| change(Playback::toggle));
    on(&el("motionStop"), "click", |_| change(Playback::stop));
    on(&el("motionScrub"), "input", |_| {
        change(|p| p.scrub(input("motionScrub").value_as_number()))
    });
    on(&el("motionSpeed"), "change", |_| {
        if let Ok(speed) = select("motionSpeed").value().parse() {
            change(|p| p.set_speed(speed));
        }
    });
    on(&el("motionLoop"), "change", |_| {
        change(|p| p.looping = input("motionLoop").checked())
    });
    on(&document(), "keydown", |event| {
        shortcut(event.unchecked_into())
    });
}
