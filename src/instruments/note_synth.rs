//! A polyphonic synth with its own transport-locked note loop.
//!
//! Each registered instance is an independent mixer source, so a host can run
//! several melodic parts beside the chord-driven poly synth. Loops are prepared
//! on the control thread and swapped in whole; render never allocates or frees.

use super::{PolySynth, PolySynthConfig};
use crate::engine::Instrument;
use crate::frame::StereoFrame;

/// Loop resolution, matching the chord loop's musical ticks.
pub const NOTE_LOOP_TICKS_PER_BEAT: u32 = 96;
/// Largest accepted note loop.
pub const NOTE_LOOP_MAX_EVENTS: usize = 512;
/// Loop notes that can be held at once. Matches the synth's voice count.
const HELD_CAPACITY: usize = 6;
/// Shortest live note. A tap that starts and ends inside one audio buffer would
/// otherwise release before its attack and make no sound.
const MIN_LIVE_SECONDS: f64 = 0.015;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteLoopEvent {
    pub start_tick: u32,
    pub duration_ticks: u32,
    pub note: u8,
    pub velocity: f32,
}

/// An immutable, validated loop sorted by start tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteLoop {
    events: Vec<NoteLoopEvent>,
    length_ticks: u32,
}

impl NoteLoop {
    /// Rejects empty lengths, oversized loops and events outside the loop. Notes
    /// may overlap and may ring past the loop end into the next pass.
    pub fn new(mut events: Vec<NoteLoopEvent>, length_ticks: u32) -> Option<Self> {
        if length_ticks == 0 || events.len() > NOTE_LOOP_MAX_EVENTS {
            return None;
        }
        if events.iter().any(|event| {
            event.start_tick >= length_ticks
                || event.duration_ticks == 0
                || event.duration_ticks > length_ticks
                || event.note > 127
                || !event.velocity.is_finite()
        }) {
            return None;
        }
        for event in &mut events {
            event.velocity = event.velocity.clamp(0.0, 1.0);
        }
        events.sort_by_key(|event| (event.start_tick, event.note));
        Some(Self {
            events,
            length_ticks,
        })
    }
}

#[derive(Clone, Copy)]
struct HeldNote {
    note: u8,
    end_tick: u64,
    strike: u64,
}

#[derive(Clone, Copy)]
struct LiveNote {
    note: u8,
    strike: u64,
    start: f64,
    lifted: bool,
}

pub struct NoteSynth {
    synth: PolySynth,
    pattern: Box<NoteLoop>,
    /// Notes the loop is holding. Live notes are kept apart, so one never ends
    /// the other when both play the same pitch.
    held: [Option<HeldNote>; HELD_CAPACITY],
    live: [Option<LiveNote>; HELD_CAPACITY],
    last_tick: Option<u64>,
    generation: u64,
}

impl NoteSynth {
    pub fn new(sample_rate: f32) -> Self {
        let mut synth = PolySynth::with_config(sample_rate, PolySynthConfig::pluck());
        synth.set_steals_released_first(true);
        Self {
            synth,
            pattern: Box::default(),
            held: [None; HELD_CAPACITY],
            live: [None; HELD_CAPACITY],
            last_tick: None,
            generation: 0,
        }
    }

    /// Install a prepared loop and hand back the old one for control-side
    /// destruction. Sounding notes finish at their own end, so edits made
    /// during playback do not cut the phrase.
    pub fn swap_loop(&mut self, next: Box<NoteLoop>) -> Box<NoteLoop> {
        std::mem::replace(&mut self.pattern, next)
    }

    pub fn set_config(&mut self, config: PolySynthConfig) {
        self.synth.set_config(config);
    }

    pub fn set_param(&mut self, param: u32, value: f32) -> bool {
        self.synth.set_param(param, value)
    }

    fn strike(&mut self, note: u8, velocity: f32, time: f64) -> u64 {
        // Settle parameter edits made while silent; there is nothing to click.
        if !self.synth.is_active() {
            self.synth.snap_params();
        }
        self.synth.strike(note, velocity, time)
    }

    /// Start a live note, with or without the transport.
    pub fn note_on(&mut self, note: u8, velocity: f32, time: f64) {
        let slot = self
            .live
            .iter()
            .position(|live| live.is_some_and(|live| live.note == note))
            .or_else(|| self.live.iter().position(Option::is_none))
            .unwrap_or(0);
        if let Some(previous) = self.live[slot].take() {
            self.synth.release_strike(previous.strike);
        }
        let strike = self.strike(note, velocity, time);
        self.live[slot] = Some(LiveNote {
            note,
            strike,
            start: time,
            lifted: false,
        });
    }

    /// End a live note. It takes effect once the note has had time to sound.
    pub fn note_off(&mut self, note: u8) {
        for live in self.live.iter_mut().flatten() {
            if live.note == note {
                live.lifted = true;
            }
        }
    }

    pub fn release_all(&mut self) {
        self.held = [None; HELD_CAPACITY];
        self.live = [None; HELD_CAPACITY];
        self.synth.release_all();
    }

    fn release_lifted(&mut self, time: f64) {
        for slot in &mut self.live {
            if slot.is_some_and(|live| live.lifted && time - live.start >= MIN_LIVE_SECONDS) {
                if let Some(live) = slot.take() {
                    self.synth.release_strike(live.strike);
                }
            }
        }
    }

    /// Advance one sample. `beat` is the shared pre-tick transport position.
    pub fn tick_frame(
        &mut self,
        time: f64,
        running: bool,
        beat: f64,
        generation: u64,
    ) -> StereoFrame {
        if !running {
            if self.last_tick.take().is_some() {
                self.release_held();
            }
        } else {
            // A reset or seek starts a new pass: old end positions are void.
            if self.generation != generation {
                self.release_held();
                self.last_tick = None;
                self.generation = generation;
            }
            // Beats accumulate in f64 steps; the epsilon keeps a boundary from
            // landing one sample late.
            let tick = ((beat * f64::from(NOTE_LOOP_TICKS_PER_BEAT)) + 1e-6).max(0.0) as u64;
            if self.last_tick != Some(tick) {
                self.last_tick = Some(tick);
                self.play_tick(tick, time);
            }
        }
        self.release_lifted(time);
        if self.synth.is_active() {
            self.synth.tick_frame(time)
        } else {
            StereoFrame::default()
        }
    }

    fn release_held(&mut self) {
        for slot in &mut self.held {
            if let Some(held) = slot.take() {
                self.synth.release_strike(held.strike);
            }
        }
    }

    fn play_tick(&mut self, tick: u64, time: f64) {
        for slot in &mut self.held {
            if slot.is_some_and(|held| tick >= held.end_tick) {
                if let Some(held) = slot.take() {
                    self.synth.release_strike(held.strike);
                }
            }
        }
        if self.pattern.length_ticks == 0 {
            return;
        }
        let phase = (tick % u64::from(self.pattern.length_ticks)) as u32;
        let mut index = self
            .pattern
            .events
            .partition_point(|event| event.start_tick < phase);
        while let Some(event) = self.pattern.events.get(index).copied() {
            if event.start_tick != phase {
                break;
            }
            index += 1;
            self.start_held(event, tick, time);
        }
    }

    fn start_held(&mut self, event: NoteLoopEvent, tick: u64, time: f64) {
        // Restriking a held pitch replaces it.
        let slot = self
            .held
            .iter()
            .position(|held| held.is_some_and(|held| held.note == event.note))
            .or_else(|| self.held.iter().position(Option::is_none))
            .unwrap_or_else(|| {
                // Full: give up the note closest to its own end.
                (0..HELD_CAPACITY)
                    .min_by_key(|&index| self.held[index].map_or(0, |held| held.end_tick))
                    .unwrap_or(0)
            });
        if let Some(previous) = self.held[slot].take() {
            self.synth.release_strike(previous.strike);
        }
        let strike = self.strike(event.note, event.velocity, time);
        self.held[slot] = Some(HeldNote {
            note: event.note,
            end_tick: tick + u64::from(event.duration_ticks),
            strike,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn event(start_tick: u32, duration_ticks: u32, note: u8) -> NoteLoopEvent {
        NoteLoopEvent {
            start_tick,
            duration_ticks,
            note,
            velocity: 0.9,
        }
    }

    /// Run at 120 BPM from `from` for `beats`, returning the peak level.
    fn run(synth: &mut NoteSynth, from: f64, beats: f64, generation: u64) -> f32 {
        let mut peak = 0.0_f32;
        for sample in 0..(beats * RATE / 2.0) as usize {
            let beat = from + sample as f64 * 2.0 / RATE;
            let frame = synth.tick_frame(beat / 2.0, true, beat, generation);
            peak = peak.max(frame.l.abs());
        }
        peak
    }

    #[test]
    fn rejects_events_outside_the_loop() {
        assert!(NoteLoop::new(vec![event(384, 24, 60)], 384).is_none());
        assert!(NoteLoop::new(vec![event(0, 0, 60)], 384).is_none());
        assert!(NoteLoop::new(vec![], 0).is_none());
        assert!(NoteLoop::new(vec![event(0, 1, 60); NOTE_LOOP_MAX_EVENTS + 1], 384).is_none());
        let ordered = NoteLoop::new(vec![event(96, 24, 60), event(0, 24, 64)], 384).unwrap();
        assert_eq!(ordered.events[0].start_tick, 0);
    }

    #[test]
    fn loop_repeats_and_rests_stay_silent() {
        let mut synth = NoteSynth::new(RATE as f32);
        // One short note on beat two of a one-bar loop.
        synth.swap_loop(Box::new(
            NoteLoop::new(vec![event(96, 24, 60)], 384).unwrap(),
        ));
        assert_eq!(run(&mut synth, 0.0, 0.99, 1), 0.0);
        assert!(run(&mut synth, 1.0, 0.5, 1) > 0.001);
        run(&mut synth, 1.5, 3.4, 1);
        assert!(run(&mut synth, 5.0, 0.5, 1) > 0.001);
    }

    #[test]
    fn stopping_releases_loop_notes() {
        let mut synth = NoteSynth::new(RATE as f32);
        synth.swap_loop(Box::new(
            NoteLoop::new(vec![event(0, 384, 60)], 384).unwrap(),
        ));
        run(&mut synth, 0.0, 0.5, 1);
        assert!(synth.held.iter().any(Option::is_some));
        for sample in 0..(RATE as usize * 6) {
            synth.tick_frame(0.25 + sample as f64 / RATE, false, 0.5, 1);
        }
        assert!(synth.held.iter().all(Option::is_none));
        assert!(!synth.synth.is_active());
    }

    #[test]
    fn restart_retriggers_the_downbeat() {
        let mut synth = NoteSynth::new(RATE as f32);
        synth.swap_loop(Box::new(
            NoteLoop::new(vec![event(0, 24, 60)], 384).unwrap(),
        ));
        run(&mut synth, 0.0, 0.001, 1);
        assert_eq!(synth.last_tick, Some(0));
        let before = synth.held[0].unwrap().end_tick;
        run(&mut synth, 0.0, 0.001, 2);
        assert_eq!(synth.held[0].unwrap().end_tick, before);
        assert_eq!(synth.held.iter().flatten().count(), 1);
    }

    /// Level of the last tenth of a beat after running for `beats`.
    fn tail(synth: &mut NoteSynth, from: f64, beats: f64) -> f32 {
        run(synth, from, beats - 0.1, 1);
        run(synth, from + beats - 0.1, 0.1, 1)
    }

    #[test]
    fn loop_and_live_notes_of_one_pitch_do_not_end_each_other() {
        let sustained = || {
            let mut synth = NoteSynth::new(RATE as f32);
            let mut config = PolySynthConfig::default();
            config.set_param(crate::instruments::POLY_PARAM_AMP_RELEASE, 0.2);
            synth.set_config(config);
            synth
        };
        // The loop's short C4 ends while a live C4 is held.
        let mut synth = sustained();
        synth.swap_loop(Box::new(
            NoteLoop::new(vec![event(0, 24, 60)], 768).unwrap(),
        ));
        synth.note_on(60, 0.9, 0.0);
        assert!(tail(&mut synth, 0.0, 3.0) > 0.01);
        // A live C4 is lifted while the loop's long C4 sounds.
        let mut synth = sustained();
        synth.swap_loop(Box::new(
            NoteLoop::new(vec![event(0, 700, 60)], 768).unwrap(),
        ));
        synth.note_on(60, 0.9, 0.0);
        run(&mut synth, 0.0, 0.5, 1);
        synth.note_off(60);
        assert!(tail(&mut synth, 0.5, 3.0) > 0.01);
    }

    #[test]
    fn a_tap_inside_one_buffer_is_heard_then_ends() {
        let mut synth = NoteSynth::new(RATE as f32);
        synth.note_on(60, 0.9, 0.0);
        synth.note_off(60);
        let mut peak = 0.0_f32;
        for sample in 0..RATE as usize * 4 {
            let frame = synth.tick_frame(sample as f64 / RATE, false, 0.0, 0);
            peak = peak.max(frame.l.abs());
        }
        assert!(peak > 0.01);
        assert!(!synth.synth.is_active());
        assert!(synth.live.iter().all(Option::is_none));
    }

    #[test]
    fn fading_notes_are_taken_over_before_held_ones() {
        let mut synth = NoteSynth::new(RATE as f32);
        synth.set_config(PolySynthConfig::pad());
        // A bar-long low note under short notes whose tails overlap.
        let mut events = vec![event(0, 380, 36)];
        events.extend((1..8).map(|i| event(i * 48, 40, 60 + i as u8)));
        synth.swap_loop(Box::new(NoteLoop::new(events, 384).unwrap()));
        run(&mut synth, 0.0, 3.9, 1);
        let low = synth.held.iter().flatten().find(|held| held.note == 36);
        assert!(synth.synth.is_holding(low.unwrap().strike));
    }

    #[test]
    fn held_notes_are_bounded_and_restrikes_replace() {
        let mut synth = NoteSynth::new(RATE as f32);
        let mut events: Vec<_> = (0..12).map(|i| event(0, 200, 48 + i)).collect();
        events.push(event(24, 200, 48 + 11));
        synth.swap_loop(Box::new(NoteLoop::new(events, 384).unwrap()));
        run(&mut synth, 0.0, 0.5, 1);
        assert_eq!(synth.held.iter().flatten().count(), HELD_CAPACITY);
        let same = synth.held.iter().flatten().filter(|h| h.note == 59).count();
        assert_eq!(same, 1);
    }
}
