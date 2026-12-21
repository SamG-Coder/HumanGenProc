//! Preview timing is independent of the character, camera and browser.
//! Clip numbers and normalized phase are the renderer's only inputs.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(crate) enum Clip {
    Walk = 1,
    Idle = 2,
    Look = 3,
}

impl Clip {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Walk => "walk",
            Self::Idle => "idle",
            Self::Look => "look",
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    // Entering Motion from Design starts a preview. Visiting Layers leaves
    // even an explicitly stopped preview exactly where the user left it.
    Design,
    Rest,
    Playing,
    Paused,
}

// Sample elapsed time from one anchor at the current speed. Summing small
// phase increments can miss the end of a clip by an entire display frame.
#[derive(Clone)]
struct Clock {
    start_ms: f64,
    start_phase: f64,
    last_ms: f64,
}

impl Clock {
    fn reanchor(&mut self, phase: f64) {
        self.start_ms = self.last_ms;
        self.start_phase = phase;
    }
}

#[derive(Clone)]
pub(crate) struct Playback {
    pub(crate) clip: Clip,
    pub(crate) phase: f64,
    pub(crate) speed: f64,
    pub(crate) looping: bool,
    pub(crate) jaw: [f32; 3],
    pub(crate) cycle_jaw: bool,
    state: State,
    clock: Option<Clock>,
    waiting_for_walk: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            clip: Clip::Walk,
            phase: 0.,
            speed: 1.,
            looping: true,
            jaw: [0.; 3],
            cycle_jaw: false,
            state: State::Design,
            clock: None,
            waiting_for_walk: false,
        }
    }
}

impl Playback {
    pub(crate) fn needs_walk(&self) -> bool {
        self.clip == Clip::Walk && matches!(self.state, State::Playing | State::Paused)
    }

    // Retain play/pause intent and the latest scrub position while a new
    // device acquires the walk. No frame can use a substitute animation.
    #[cfg(any(feature = "exterior", test))]
    pub(crate) fn wait_for_walk(&mut self, installed: bool) -> bool {
        self.waiting_for_walk = !installed && self.needs_walk();
        if self.waiting_for_walk {
            self.suspend();
        }
        self.waiting_for_walk
    }

    pub(crate) fn state(&self) -> &'static str {
        if self.waiting_for_walk {
            return "loading";
        }
        match self.state {
            State::Design | State::Rest => "rest",
            State::Playing => "playing",
            State::Paused => "paused",
        }
    }

    pub(crate) fn playing(&self) -> bool {
        self.state == State::Playing
    }

    pub(crate) fn advancing(&self) -> bool {
        self.playing() && !self.waiting_for_walk
    }

    pub(crate) fn frame(&self) -> (u8, f32) {
        if self.waiting_for_walk {
            return (0, 0.);
        }
        match self.state {
            State::Design | State::Rest => (0, 0.),
            State::Playing | State::Paused => (self.clip as u8, self.phase as f32),
        }
    }

    pub(crate) fn suspend(&mut self) {
        self.clock = None;
    }

    fn seek(&mut self, state: State, phase: f64) {
        self.state = state;
        self.phase = phase;
        self.waiting_for_walk &= self.needs_walk();
        self.suspend();
    }

    pub(crate) fn design(&mut self) {
        self.jaw = [0.; 3];
        self.cycle_jaw = false;
        self.seek(State::Design, 0.);
    }

    pub(crate) fn motion(&mut self) {
        if self.state == State::Design {
            self.start(self.clip);
        }
    }

    pub(crate) fn start(&mut self, clip: Clip) {
        self.clip = clip;
        self.seek(State::Playing, 0.);
    }

    pub(crate) fn stop(&mut self) {
        self.jaw = [0.; 3];
        self.cycle_jaw = false;
        self.seek(State::Rest, 0.);
    }

    pub(crate) fn toggle(&mut self) {
        if self.playing() {
            self.seek(State::Paused, self.phase);
        } else if self.phase >= 1. {
            self.start(self.clip);
        } else {
            self.seek(State::Playing, self.phase);
        }
    }

    pub(crate) fn scrub(&mut self, phase: f64) {
        if phase.is_finite() {
            self.seek(State::Paused, phase.clamp(0., 1.));
        }
    }

    pub(crate) fn set_speed(&mut self, speed: f64) {
        if (0.25..=2.).contains(&speed) {
            if let Some(clock) = &mut self.clock {
                clock.reanchor(self.phase);
            }
            self.speed = speed;
        }
    }

    pub(crate) fn tick(&mut self, timestamp_ms: f64, duration_seconds: f64) {
        if !self.advancing()
            || !timestamp_ms.is_finite()
            || !duration_seconds.is_finite()
            || duration_seconds <= 0.
        {
            return;
        }
        // A resumed tab or a replaced GPU device has no previous frame.
        let clock = self.clock.get_or_insert(Clock {
            start_ms: timestamp_ms,
            start_phase: self.phase,
            last_ms: timestamp_ms,
        });
        if timestamp_ms <= clock.last_ms {
            return;
        }
        clock.last_ms = timestamp_ms;
        let phase = clock.start_phase
            + (timestamp_ms - clock.start_ms) * self.speed / (duration_seconds * 1000.);
        if phase < 1. {
            self.phase = phase;
        } else if self.looping {
            // Disabling Loop later should still finish the current cycle.
            self.phase = phase.fract();
            clock.reanchor(self.phase);
        } else {
            self.seek(State::Paused, 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_walk_keeps_the_last_seek_and_starts_the_clock_at_first_draw() {
        let mut p = Playback::default();
        assert!(!p.wait_for_walk(false));
        p.motion();
        assert!(p.wait_for_walk(false));
        assert!(!p.advancing());
        p.tick(0., 2.);
        p.tick(500., 2.);
        assert_eq!((p.state(), p.phase, p.frame()), ("loading", 0., (0, 0.)));
        p.scrub(0.34);
        assert!(p.wait_for_walk(false));
        assert_eq!(p.frame(), (0, 0.));
        assert!(!p.wait_for_walk(true));
        assert_eq!((p.state(), p.frame()), ("paused", (1, 0.34)));
        p.toggle();
        p.tick(1000., 2.);
        p.tick(1200., 2.);
        assert_eq!(p.frame(), (1, 0.44));

        // A new detail device needs a new read. No elapsed load time
        // should be added even when the clip had already been playing.
        assert!(p.wait_for_walk(false));
        p.tick(1800., 2.);
        assert!(!p.wait_for_walk(true));
        p.tick(2000., 2.);
        assert_eq!(p.frame(), (1, 0.44));
    }

    #[test]
    fn a_cancelled_or_failed_walk_never_overrides_a_later_clip() {
        let mut p = Playback::default();
        p.motion();
        assert!(p.wait_for_walk(false));
        p.design();
        assert!(!p.wait_for_walk(false));
        assert_eq!((p.state(), p.frame()), ("rest", (0, 0.)));
        p.motion();
        assert!(p.wait_for_walk(false));
        p.stop();
        assert!(!p.wait_for_walk(false));
        assert_eq!(p.state(), "rest");
        p.toggle();
        assert!(p.wait_for_walk(false));
        for clip in [Clip::Idle, Clip::Look] {
            p.start(clip);
            assert!(!p.wait_for_walk(false));
            assert_eq!((p.state(), p.frame()), ("playing", (clip as u8, 0.)));
        }
        p.start(Clip::Walk);
        assert!(!p.wait_for_walk(true));
        assert!(p.advancing());
    }

    #[test]
    fn design_returns_to_rest_and_remembers_the_clip() {
        let mut p = Playback::default();
        assert_eq!((p.state(), p.frame()), ("rest", (0, 0.)));
        p.motion();
        assert_eq!(
            (p.clip.name(), p.state(), p.frame()),
            ("walk", "playing", (1, 0.))
        );
        p.tick(0., 1.);
        p.tick(250., 1.);
        p.start(Clip::Idle);
        assert_eq!((p.clip.name(), p.frame()), ("idle", (2, 0.)));
        p.tick(10_000., 4.);
        assert_eq!(p.frame(), (2, 0.));
        p.start(Clip::Look);
        p.set_speed(1.5);
        p.looping = false;
        p.design();
        p.tick(20_000., 3.);
        assert_eq!((p.state(), p.frame()), ("rest", (0, 0.)));
        p.motion();
        assert_eq!((p.clip.name(), p.frame()), ("look", (3, 0.)));
        assert_eq!((p.speed, p.looping), (1.5, false));
    }

    #[test]
    fn returning_from_layers_keeps_the_preview_including_an_explicit_stop() {
        let mut p = Playback::default();
        p.motion();
        p.tick(0., 2.);
        p.tick(500., 2.);
        p.motion();
        p.tick(1000., 2.);
        assert_eq!(p.frame(), (1, 0.5));
        p.toggle();
        p.motion();
        p.tick(2000., 2.);
        assert_eq!((p.state(), p.frame()), ("paused", (1, 0.5)));
        p.stop();
        p.motion();
        assert_eq!((p.state(), p.frame()), ("rest", (0, 0.)));
        p.toggle();
        assert_eq!((p.state(), p.frame()), ("playing", (1, 0.)));
    }

    #[test]
    fn speed_and_looping_use_elapsed_time_and_preserve_the_remainder() {
        let mut p = Playback::default();
        p.motion();
        p.tick(100., 2.);
        p.set_speed(0.5);
        p.tick(1100., 2.);
        assert_eq!(p.frame(), (1, 0.25));
        p.set_speed(2.);
        p.tick(3350., 2.);
        assert_eq!(p.frame(), (1, 0.5));
        p.looping = false;
        p.tick(3600., 2.);
        assert_eq!((p.state(), p.frame()), ("playing", (1, 0.75)));
        p.tick(3950., 2.);
        assert_eq!((p.state(), p.frame()), ("paused", (1, 1.)));
        p.toggle();
        p.tick(9000., 2.);
        assert_eq!((p.state(), p.frame()), ("playing", (1, 0.)));
    }

    #[test]
    fn clip_end_is_independent_of_refresh_rate() {
        for fps in [10, 30, 60, 90, 120, 144] {
            let mut p = Playback::default();
            p.motion();
            p.looping = false;
            for i in 0..=fps {
                p.tick(f64::from(i * 1000) / f64::from(fps), 1.);
            }
            assert_eq!((p.state(), p.frame()), ("paused", (1, 1.)));
        }
    }

    #[test]
    fn scrubbing_and_suspension_exclude_time_away() {
        let mut p = Playback::default();
        p.motion();
        p.tick(0., 1.);
        p.scrub(0.25);
        p.tick(10_000., 1.);
        assert_eq!((p.state(), p.frame()), ("paused", (1, 0.25)));
        p.toggle();
        p.tick(18_000., 1.);
        p.tick(18_250., 1.);
        p.suspend();
        p.tick(30_500., 1.);
        assert_eq!((p.state(), p.frame()), ("playing", (1, 0.5)));
        p.tick(30_750., 1.);
        assert_eq!(p.frame(), (1, 0.75));
    }

    #[test]
    fn bad_inputs_do_not_poison_the_clock_or_pose() {
        let mut p = Playback::default();
        p.motion();
        p.tick(100., 1.);
        for invalid in [f64::NAN, f64::INFINITY, -10., 0., 100.] {
            p.set_speed(invalid);
            p.tick(invalid, 1.);
        }
        for invalid in [f64::NAN, f64::INFINITY, -1., 0.] {
            p.tick(500., invalid);
        }
        p.scrub(f64::NAN);
        p.tick(350., 1.);
        assert_eq!((p.speed, p.frame()), (1., (1, 0.25)));
        p.scrub(-1.);
        assert_eq!(p.frame(), (1, 0.));
        p.scrub(2.);
        assert_eq!(p.frame(), (1, 1.));
    }
}
