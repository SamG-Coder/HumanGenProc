//! Bind preview controls once. Advancing a frame only updates the timeline.
use super::dom::{document, el, input, on, select, text};
use super::{Editor, request_draw, with_editor};
use crate::transport::Clip;
pub(super) use crate::transport::Playback;
use human_body_render::jaw::{Jaw, MAX_OPEN};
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
    pub(super) fn mouth_pose(&self) -> Jaw {
        let [opening, protrusion, glide] = self.jaw;
        let open_deg = if self.cycle_jaw {
            let phase = self.phase as f32 * std::f32::consts::PI;
            opening * phase.sin().powi(2)
        } else {
            opening
        };
        Jaw {
            open_deg,
            protrusion,
            glide,
        }
    }

    pub(super) fn uses_teeth(&self) -> bool {
        self.cycle_jaw || self.jaw != [0.; 3]
    }

    fn duration(&self) -> f64 {
        f64::from(match self.clip {
            Clip::Walk => WALK_SECONDS,
            Clip::Idle => IDLE_SECONDS,
            Clip::Look => LOOK_SECONDS,
        })
    }

    pub(super) fn snapshot(&self) -> Value {
        if cfg!(feature = "public-alpha") {
            return json!({"state":"rest","jaw":{"openDegrees":self.jaw[0],"protrusion":self.jaw[1],"glide":self.jaw[2]}});
        }
        json!({
            "clip": self.clip.name(),
            "state": self.state(),
            "phase": self.phase,
            "speed": self.speed,
            "loop": self.looping,
            "jaw": {"openDegrees":self.mouth_pose().open_deg,"protrusion":self.jaw[1],"glide":self.jaw[2],"cycle":self.cycle_jaw},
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

    fn sync(&self) {
        let data = el("motionPanel").dataset();
        data.set("state", self.state()).unwrap_throw();
        if !cfg!(feature = "public-alpha") {
            data.set("clip", self.clip.name()).unwrap_throw();
            for (id, clip) in CLIPS {
                if self.clip == clip {
                    input(id).set_checked(true);
                }
            }
            input("motionLoop").set_checked(self.looping);
            input("jawCycle").set_checked(self.cycle_jaw);
        }
        for (i, id) in ["jawOpen", "jawForward", "jawSide"].iter().enumerate() {
            let value = if i == 0 {
                self.jaw[i]
            } else {
                self.jaw[i] * 100.
            };
            input(id).set_value_as_number(f64::from(value));
            let label = if i == 0 {
                format!("{value:.1}\u{b0}")
            } else {
                format!("{value:.0}%")
            };
            text(&format!("{id}Out"), &label);
        }
        if cfg!(feature = "public-alpha") {
            return;
        }
        select("motionSpeed").set_value(&self.speed.to_string());
        text(
            "motionPlayLabel",
            if self.playing() { "Pause" } else { "Play" },
        );
        self.timeline();
    }

    pub(super) fn advance(&mut self, timestamp_ms: f64) -> bool {
        if !self.advancing() {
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

// One pending read is owned by the current device. Dropping it invalidates
// even a response that resolved just before a lock, detail or clip change.
#[cfg(feature = "exterior")]
#[derive(Default)]
pub(super) struct WalkRequest(Option<web_sys::AbortController>);

#[cfg(feature = "exterior")]
impl Drop for WalkRequest {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(feature = "exterior")]
impl WalkRequest {
    pub(super) fn cancel(&mut self) {
        if let Some(controller) = self.0.take() {
            controller.abort();
        }
    }

    fn start(&mut self) {
        if self.0.is_some() {
            return;
        }
        let controller = web_sys::AbortController::new().unwrap_throw();
        let signal = controller.signal();
        self.0 = Some(controller);
        el("motionPanel")
            .set_attribute("aria-busy", "true")
            .unwrap_throw();
        text("motionStatus", "Loading the recorded walk…");
        el("motionStatus").set_hidden(false);
        wasm_bindgen_futures::spawn_local(async move {
            let result = super::pack::walk(&signal).await;
            if signal.aborted() {
                return;
            }
            with_editor(|editor| {
                editor.walk.0 = None;
                let installed = result.and_then(|bytes| editor.body.renderer.install_walk(&bytes));
                if let Err(error) = installed {
                    editor.playback.stop();
                    editor.sync_playback();
                    text(
                        "motionStatus",
                        &format!("Walk unavailable. {error} Press Play to retry."),
                    );
                    el("motionStatus").set_hidden(false);
                } else {
                    editor.sync_playback();
                }
                request_draw();
            });
        });
    }
}

impl Editor {
    pub(super) fn sync_playback(&mut self) {
        #[cfg(feature = "exterior")]
        if cfg!(feature = "public-alpha") {
            self.playback.cycle_jaw = false;
        } else if self.playback.wait_for_walk(self.body.renderer.has_walk()) {
            self.walk.start();
        } else {
            self.walk.cancel();
            el("motionPanel")
                .remove_attribute("aria-busy")
                .unwrap_throw();
            el("motionStatus").set_hidden(true);
        }
        el("mouthRig").set_hidden(!self.body.renderer.has_lip_binding());
        self.playback.sync();
    }
}

fn change(update: impl FnOnce(&mut Playback)) {
    if with_editor(|editor| {
        let was_walking = editor.playback.needs_walk();
        update(&mut editor.playback);
        if editor.playback.needs_walk() != was_walking {
            editor.view.fit_stride(!was_walking);
        }
        editor.sync_playback();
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
    if !cfg!(feature = "public-alpha") {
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
        on(&el("jawCycle"), "change", |_| {
            change(|p| {
                p.cycle_jaw = input("jawCycle").checked();
                if p.cycle_jaw && p.jaw[0] == 0. {
                    p.jaw[0] = MAX_OPEN;
                }
            });
            super::stream::oral_surfaces();
        });
        on(&document(), "keydown", |event| {
            shortcut(event.unchecked_into())
        });
    }
    on(&el("jawFocus"), "click", |_| {
        with_editor(|e| e.view.reframe("mouth".into()));
        request_draw();
    });
    for (i, id) in ["jawOpen", "jawForward", "jawSide"].into_iter().enumerate() {
        on(&el(id), "input", move |_| {
            let n = input(id).value_as_number() as f32;
            change(|p| p.jaw[i] = if i == 0 { n } else { n / 100. });
            super::stream::oral_surfaces();
        });
    }
    on(&el("jawReset"), "click", |_| {
        change(|p| {
            p.jaw = [0.; 3];
            p.cycle_jaw = false;
        })
    });
}
