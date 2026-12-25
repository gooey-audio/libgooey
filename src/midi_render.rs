//! Offline Standard MIDI File rendering.
//!
//! Parses a `.mid` file into note lists and renders them through the engine's
//! own instruments ([`PolySynth`], [`MonoSynth`], [`BassSynth`]) faster than
//! real time, so a MIDI clip can be auditioned with the sounds an app would
//! use. Tracks are assigned a voice from their name (see [`VoiceKind::for_track`])
//! or from explicit overrides in [`RenderOptions`].
//!
//! Percussion (MIDI channel 10) is not rendered yet.

use std::path::Path;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::effects::{Effect, PlateReverbEffect, SoftLimiter};
use crate::engine::Instrument;
use crate::instruments::bass::{BassConfig, BassSynth};
use crate::instruments::mono_synth::MonoSynth;
use crate::instruments::poly_synth::{PolySynth, PolySynthConfig};
use crate::music::note::midi_to_freq;
use crate::StereoFrame;

const DEFAULT_TEMPO_US: u32 = 500_000;
const PERCUSSION_CHANNEL: u8 = 9;

/// One note, in MIDI ticks from the start of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiNote {
    pub start_tick: u64,
    pub end_tick: u64,
    pub note: u8,
    pub velocity: u8,
}

/// The notes of one track/channel pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiTrack {
    pub name: String,
    pub channel: u8,
    pub notes: Vec<MidiNote>,
}

/// A parsed MIDI file: note tracks plus the tempo map needed to time them.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiSong {
    pub ticks_per_quarter: u32,
    /// `(tick, microseconds per quarter note)`, sorted by tick.
    pub tempo_map: Vec<(u64, u32)>,
    /// Quarter notes per bar, from the first time signature (4 if absent).
    pub quarters_per_bar: f64,
    pub tracks: Vec<MidiTrack>,
    /// Tick of the last note end.
    pub end_tick: u64,
}

impl MidiSong {
    /// Parse the bytes of a Standard MIDI File (format 0 or 1).
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let smf = Smf::parse(bytes).map_err(|e| format!("Invalid MIDI file: {e}"))?;
        let ticks_per_quarter = match smf.header.timing {
            Timing::Metrical(t) => u32::from(t.as_int()),
            Timing::Timecode(..) => return Err("SMPTE-timed MIDI files are not supported".into()),
        };
        if ticks_per_quarter == 0 {
            return Err("MIDI file has zero ticks per quarter note".into());
        }

        let mut tempo_map = Vec::new();
        let mut quarters_per_bar = None;
        let mut tracks: Vec<MidiTrack> = Vec::new();
        for (index, events) in smf.tracks.iter().enumerate() {
            let mut name = format!("track{index}");
            let mut tick = 0u64;
            // Notes sounding per (channel, key): (start tick, velocity).
            let mut open: Vec<(u8, u8, u64, u8)> = Vec::new();
            let mut by_channel: Vec<(u8, Vec<MidiNote>)> = Vec::new();
            let close = |open: &mut Vec<(u8, u8, u64, u8)>,
                         by_channel: &mut Vec<(u8, Vec<MidiNote>)>,
                         channel: u8,
                         key: u8,
                         tick: u64| {
                if let Some(pos) = open.iter().position(|o| o.0 == channel && o.1 == key) {
                    let (_, _, start_tick, velocity) = open.remove(pos);
                    let notes = match by_channel.iter().position(|(c, _)| *c == channel) {
                        Some(i) => &mut by_channel[i].1,
                        None => {
                            by_channel.push((channel, Vec::new()));
                            &mut by_channel.last_mut().expect("just pushed").1
                        }
                    };
                    notes.push(MidiNote {
                        start_tick,
                        end_tick: tick.max(start_tick + 1),
                        note: key,
                        velocity,
                    });
                }
            };
            for event in events {
                tick += u64::from(event.delta.as_int());
                match event.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(bytes)) => {
                        name = String::from_utf8_lossy(bytes).trim().to_string();
                    }
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                        tempo_map.push((tick, us.as_int().max(1)));
                    }
                    TrackEventKind::Meta(MetaMessage::TimeSignature(num, denom_pow, ..)) => {
                        quarters_per_bar.get_or_insert(
                            f64::from(num) * 4.0 / f64::from(1u32 << denom_pow.min(6)),
                        );
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let channel = channel.as_int();
                        match message {
                            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                                // A re-struck key ends the note already sounding.
                                close(&mut open, &mut by_channel, channel, key.as_int(), tick);
                                open.push((channel, key.as_int(), tick, vel.as_int()));
                            }
                            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                                close(&mut open, &mut by_channel, channel, key.as_int(), tick);
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            // Notes never released end with the track.
            for (channel, key, ..) in open.clone() {
                close(&mut open, &mut by_channel, channel, key, tick);
            }
            let split = by_channel.len() > 1;
            for (channel, mut notes) in by_channel {
                notes.sort_by_key(|n| (n.start_tick, n.note));
                let name = if split {
                    format!("{name} ch{}", channel + 1)
                } else {
                    name.clone()
                };
                tracks.push(MidiTrack {
                    name,
                    channel,
                    notes,
                });
            }
        }

        tempo_map.sort_by_key(|(tick, _)| *tick);
        if tempo_map.first().map(|(tick, _)| *tick) != Some(0) {
            tempo_map.insert(0, (0, DEFAULT_TEMPO_US));
        }
        let end_tick = tracks
            .iter()
            .flat_map(|t| t.notes.iter().map(|n| n.end_tick))
            .max()
            .unwrap_or(0);
        Ok(Self {
            ticks_per_quarter,
            tempo_map,
            quarters_per_bar: quarters_per_bar.filter(|q| *q > 0.0).unwrap_or(4.0),
            tracks,
            end_tick,
        })
    }

    /// Read and parse a MIDI file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::parse(&bytes)
    }

    /// Seconds from the start of the file to `tick`, following the tempo map.
    pub fn tick_to_seconds(&self, tick: u64) -> f64 {
        let mut seconds = 0.0;
        for (i, &(start, us)) in self.tempo_map.iter().enumerate() {
            if start >= tick {
                break;
            }
            let end = self
                .tempo_map
                .get(i + 1)
                .map_or(tick, |&(next, _)| next.min(tick));
            seconds +=
                (end - start) as f64 * f64::from(us) / 1e6 / f64::from(self.ticks_per_quarter);
        }
        seconds
    }

    /// Length in ticks of the file rounded up to a whole number of bars.
    pub fn loop_ticks(&self) -> u64 {
        let bar = (self.quarters_per_bar * f64::from(self.ticks_per_quarter)).round() as u64;
        let bar = bar.max(1);
        self.end_tick.div_ceil(bar).max(1) * bar
    }
}

/// Which engine instrument plays a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceKind {
    /// Polyphonic synth; honours note lengths. Six voices per layer.
    Poly(PolyPreset),
    /// Monophonic synth, last note wins; honours note lengths.
    Mono(PolyPreset),
    /// Bass synth. Notes are struck and decay; note length is ignored.
    Bass(BassPreset),
    /// Track is not rendered.
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolyPreset {
    Default,
    Keys,
    Pad,
    Pluck,
    Strings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BassPreset {
    Default,
    Sub,
    Acid,
    Reese,
    Stab,
}

impl PolyPreset {
    pub const NAMES: [&'static str; 5] = ["default", "keys", "pad", "pluck", "strings"];

    fn config(self) -> PolySynthConfig {
        match self {
            Self::Default => PolySynthConfig::default(),
            Self::Keys => PolySynthConfig::keys(),
            Self::Pad => PolySynthConfig::pad(),
            Self::Pluck => PolySynthConfig::pluck(),
            Self::Strings => PolySynthConfig::strings(),
        }
    }

    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "" | "default" => Ok(Self::Default),
            "keys" => Ok(Self::Keys),
            "pad" => Ok(Self::Pad),
            "pluck" => Ok(Self::Pluck),
            "strings" => Ok(Self::Strings),
            other => Err(format!(
                "Unknown synth preset '{other}' (default, keys, pad, pluck, strings)"
            )),
        }
    }
}

impl BassPreset {
    pub const NAMES: [&'static str; 5] = ["default", "sub", "acid", "reese", "stab"];

    fn config(self) -> BassConfig {
        match self {
            Self::Default => BassConfig::default(),
            Self::Sub => BassConfig::sub(),
            Self::Acid => BassConfig::acid(),
            Self::Reese => BassConfig::reese(),
            Self::Stab => BassConfig::stab(),
        }
    }

    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "" | "default" => Ok(Self::Default),
            "sub" => Ok(Self::Sub),
            "acid" => Ok(Self::Acid),
            "reese" => Ok(Self::Reese),
            "stab" => Ok(Self::Stab),
            other => Err(format!(
                "Unknown bass preset '{other}' (default, sub, acid, reese, stab)"
            )),
        }
    }
}

impl VoiceKind {
    /// Parse `poly`, `poly:keys`, `mono:pluck`, `bass:sub`, `mute`.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let (kind, preset) = spec.split_once(':').unwrap_or((spec, ""));
        match kind {
            "poly" => Ok(Self::Poly(PolyPreset::parse(preset)?)),
            "mono" => Ok(Self::Mono(PolyPreset::parse(preset)?)),
            "bass" => Ok(Self::Bass(BassPreset::parse(preset)?)),
            "mute" => Ok(Self::Mute),
            other => Err(format!("Unknown voice '{other}' (poly, mono, bass, mute)")),
        }
    }

    /// Default voice for a track, chosen from its name. Percussion-channel
    /// tracks are muted.
    pub fn for_track(track: &MidiTrack) -> Self {
        if track.channel == PERCUSSION_CHANNEL {
            return Self::Mute;
        }
        let name = track.name.to_lowercase();
        if name.contains("bass") {
            Self::Bass(BassPreset::Default)
        } else if name.contains("melody") || name.contains("lead") {
            Self::Mono(PolyPreset::Pluck)
        } else if name.contains("pad") || name.contains("string") {
            Self::Poly(PolyPreset::Pad)
        } else {
            Self::Poly(PolyPreset::Keys)
        }
    }
}

/// Settings for [`render_song`].
#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub sample_rate: f32,
    /// Times to play the file, each pass padded to a whole bar.
    pub loops: usize,
    /// Seconds rendered after the last pass so releases and reverb ring out.
    pub tail_secs: f64,
    /// Plate reverb wet mix, 0-1. Zero bypasses the reverb.
    pub reverb_mix: f32,
    /// `(track pattern, voice)`; the first match wins over `default_voice`
    /// and [`VoiceKind::for_track`]. See [`track_matches`] for patterns.
    pub voices: Vec<(String, VoiceKind)>,
    /// Voice for tracks no pattern matches, instead of choosing by name.
    /// Percussion-channel tracks stay muted unless a pattern names them.
    pub default_voice: Option<VoiceKind>,
    /// `(track pattern, linear gain)`; unmatched tracks use 1.0.
    pub gains: Vec<(String, f32)>,
}

/// Whether a track pattern selects a track: `ch<N>` selects MIDI channel N
/// (1-16); anything else is a case-insensitive substring of the track name.
pub fn track_matches(pattern: &str, track: &MidiTrack) -> bool {
    let pattern = pattern.to_lowercase();
    match pattern.strip_prefix("ch").map(str::parse::<u8>) {
        Some(Ok(channel)) => channel == track.channel + 1,
        _ => track.name.to_lowercase().contains(&pattern),
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            sample_rate: 44_100.0,
            loops: 1,
            tail_secs: 1.5,
            reverb_mix: 0.12,
            voices: Vec::new(),
            default_voice: None,
            gains: Vec::new(),
        }
    }
}

impl RenderOptions {
    /// The voice a track will be rendered with.
    pub fn voice_for(&self, track: &MidiTrack) -> VoiceKind {
        if let Some((_, voice)) = self.voices.iter().find(|(p, _)| track_matches(p, track)) {
            return *voice;
        }
        match self.default_voice {
            Some(voice) if track.channel != PERCUSSION_CHANNEL => voice,
            _ => VoiceKind::for_track(track),
        }
    }

    fn gain_for(&self, track: &MidiTrack) -> f32 {
        self.gains
            .iter()
            .find(|(p, _)| track_matches(p, track))
            .map_or(1.0, |(_, gain)| *gain)
    }
}

/// Poly layers per track. Each [`PolySynth`] has six voices; alternating
/// chords between two layers lets one chord's release ring under the next.
const POLY_LAYERS: usize = 2;

const POLY_TRIM: f32 = 2.0;
const MONO_TRIM: f32 = 6.0;
const BASS_TRIM: f32 = 0.6;

enum Voice {
    Poly {
        layers: Vec<PolySynth>,
        /// Layer holding each sounding key.
        held: Vec<(u8, usize)>,
        next_layer: usize,
        last_onset: Option<usize>,
    },
    Mono {
        synth: Box<MonoSynth>,
        held: Option<u8>,
    },
    Bass(Box<BassSynth>),
}

impl Voice {
    fn new(kind: VoiceKind, sample_rate: f32) -> Option<Self> {
        match kind {
            VoiceKind::Poly(preset) => Some(Self::Poly {
                layers: (0..POLY_LAYERS)
                    .map(|_| PolySynth::with_config(sample_rate, preset.config()))
                    .collect(),
                held: Vec::new(),
                next_layer: 0,
                last_onset: None,
            }),
            VoiceKind::Mono(preset) => Some(Self::Mono {
                synth: Box::new(MonoSynth::with_config(sample_rate, preset.config())),
                held: None,
            }),
            VoiceKind::Bass(preset) => Some(Self::Bass(Box::new(BassSynth::with_config(
                sample_rate,
                preset.config(),
            )))),
            VoiceKind::Mute => None,
        }
    }

    fn note_on(&mut self, note: u8, velocity: f32, frame: usize, time: f64) {
        match self {
            Self::Poly {
                layers,
                held,
                next_layer,
                last_onset,
            } => {
                // Notes struck together share a layer; a new onset moves on.
                if last_onset.is_some_and(|f| f != frame) {
                    *next_layer = (*next_layer + 1) % layers.len();
                }
                *last_onset = Some(frame);
                layers[*next_layer].trigger_note(note, velocity);
                held.push((note, *next_layer));
            }
            Self::Mono { synth, held } => {
                synth.note_on(note, velocity);
                *held = Some(note);
            }
            Self::Bass(synth) => {
                synth.set_frequency(bass_frequency_normalized(note));
                // Pitch is sampled at the trigger, so it must not glide in.
                synth.snap_params();
                synth.trigger_with_velocity(time, velocity);
            }
        }
    }

    fn note_off(&mut self, note: u8) {
        match self {
            Self::Poly { layers, held, .. } => {
                if let Some(pos) = held.iter().position(|(n, _)| *n == note) {
                    let (_, layer) = held.remove(pos);
                    layers[layer].release_note(note);
                }
            }
            Self::Mono { synth, held } => {
                // A later note may already have replaced this one.
                if *held == Some(note) {
                    synth.note_off();
                    *held = None;
                }
            }
            Self::Bass(_) => {}
        }
    }

    /// One frame, trimmed so the three voice kinds sit at comparable levels:
    /// the poly synth carries headroom for six voices and the bass has none.
    fn tick(&mut self, time: f64) -> StereoFrame {
        match self {
            Self::Poly { layers, .. } => {
                let mut out = StereoFrame::default();
                for layer in layers {
                    out += layer.tick_frame(time);
                }
                out.scaled(POLY_TRIM)
            }
            Self::Mono { synth, .. } => synth.tick_frame(time).scaled(MONO_TRIM),
            Self::Bass(synth) => StereoFrame::mono(synth.tick(time) * BASS_TRIM),
        }
    }
}

/// Normalized [`BassSynth`] frequency for a MIDI note. The synth spans
/// 30-200 Hz, so notes outside it are folded by octaves into range.
fn bass_frequency_normalized(note: u8) -> f32 {
    const MIN_HZ: f64 = 30.0;
    const MAX_HZ: f64 = 200.0;
    let mut hz = midi_to_freq(note);
    while hz > MAX_HZ {
        hz /= 2.0;
    }
    while hz < MIN_HZ {
        hz *= 2.0;
    }
    ((hz - MIN_HZ) / (MAX_HZ - MIN_HZ)) as f32
}

struct Event {
    frame: usize,
    voice: usize,
    /// Velocity for a note on; `None` for a note off.
    on: Option<f32>,
    note: u8,
}

/// Render a parsed MIDI file to stereo frames at `options.sample_rate`.
pub fn render_song(song: &MidiSong, options: &RenderOptions) -> Vec<StereoFrame> {
    let sample_rate = options.sample_rate;
    let rate = f64::from(sample_rate);
    let loops = options.loops.max(1);
    let loop_ticks = song.loop_ticks();

    let mut voices = Vec::new();
    let mut gains = Vec::new();
    let mut events = Vec::new();
    for track in &song.tracks {
        let Some(voice) = Voice::new(options.voice_for(track), sample_rate) else {
            continue;
        };
        let index = voices.len();
        voices.push(voice);
        gains.push(options.gain_for(track));
        for pass in 0..loops as u64 {
            let offset = pass * loop_ticks;
            let frame_at =
                |tick: u64| (song.tick_to_seconds(offset + tick) * rate).round() as usize;
            for note in &track.notes {
                let start = frame_at(note.start_tick);
                events.push(Event {
                    frame: start,
                    voice: index,
                    on: Some(f32::from(note.velocity) / 127.0),
                    note: note.note,
                });
                events.push(Event {
                    frame: frame_at(note.end_tick).max(start + 1),
                    voice: index,
                    on: None,
                    note: note.note,
                });
            }
        }
    }
    // Releases before strikes on the same frame, so a repeated key retriggers.
    events.sort_by_key(|e| (e.frame, e.on.is_some()));

    let body = (song.tick_to_seconds(loops as u64 * loop_ticks) * rate).round() as usize;
    let total = body + (options.tail_secs.max(0.0) * rate).round() as usize;
    let reverb = (options.reverb_mix > 0.0)
        .then(|| PlateReverbEffect::new(sample_rate, 0.45, options.reverb_mix, 0.5));
    let limiter = SoftLimiter::new(0.9);

    let mut out = Vec::with_capacity(total);
    let mut next = 0;
    for frame in 0..total {
        let time = frame as f64 / rate;
        while next < events.len() && events[next].frame <= frame {
            let event = &events[next];
            match event.on {
                Some(velocity) => voices[event.voice].note_on(event.note, velocity, frame, time),
                None => voices[event.voice].note_off(event.note),
            }
            next += 1;
        }
        let mut mix = StereoFrame::default();
        for (voice, gain) in voices.iter_mut().zip(&gains) {
            mix += voice.tick(time).scaled(*gain);
        }
        if let Some(reverb) = &reverb {
            mix = reverb.process_stereo(mix);
        }
        out.push(limiter.process_stereo(mix));
    }
    out
}

/// Write stereo frames as a 16- or 24-bit WAV file.
pub fn write_stereo_wav(
    path: &Path,
    frames: &[StereoFrame],
    sample_rate: f32,
    bit_depth: u16,
) -> Result<(), String> {
    let scale = match bit_depth {
        16 => f32::from(i16::MAX),
        24 => 8_388_607.0,
        other => return Err(format!("Unsupported bit depth: {other}. Use 16 or 24.")),
    };
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sample_rate as u32,
        bits_per_sample: bit_depth,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer =
        hound::WavWriter::create(path, spec).map_err(|e| format!("Failed to create WAV: {e}"))?;
    for frame in frames {
        for sample in [frame.l, frame.r] {
            writer
                .write_sample((sample.clamp(-1.0, 1.0) * scale).round() as i32)
                .map_err(|e| format!("Failed to write sample: {e}"))?;
        }
    }
    writer
        .finalize()
        .map_err(|e| format!("Failed to finalize WAV: {e}"))
}

/// Render a MIDI file straight to a stereo WAV file.
pub fn render_midi_to_wav(
    input: &Path,
    output: &Path,
    options: &RenderOptions,
) -> Result<(), String> {
    let song = MidiSong::load(input)?;
    let frames = render_song(&song, options);
    write_stereo_wav(output, &frames, options.sample_rate, 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a format-1 file: a tempo track plus one named track per entry.
    /// Notes are `(start tick, key, length in ticks, velocity)`.
    fn smf(ppq: u16, bpm: f64, tracks: &[(&str, u8, &[(u32, u8, u32, u8)])]) -> Vec<u8> {
        fn var_len(mut value: u32, out: &mut Vec<u8>) {
            let mut bytes = vec![(value & 0x7f) as u8];
            value >>= 7;
            while value > 0 {
                bytes.push((value & 0x7f) as u8 | 0x80);
                value >>= 7;
            }
            out.extend(bytes.iter().rev());
        }
        fn chunk(body: Vec<u8>, out: &mut Vec<u8>) {
            out.extend(b"MTrk");
            out.extend((body.len() as u32 + 4).to_be_bytes());
            out.extend(body);
            out.extend([0x00, 0xff, 0x2f, 0x00]);
        }
        let mut out = b"MThd".to_vec();
        out.extend(6u32.to_be_bytes());
        out.extend(1u16.to_be_bytes());
        out.extend((tracks.len() as u16 + 1).to_be_bytes());
        out.extend(ppq.to_be_bytes());
        let us = (60_000_000.0 / bpm).round() as u32;
        let mut tempo = vec![0x00, 0xff, 0x51, 0x03];
        tempo.extend(&us.to_be_bytes()[1..]);
        chunk(tempo, &mut out);
        for (name, channel, notes) in tracks {
            let mut events: Vec<(u32, u8, u8, u8)> = Vec::new();
            for &(start, key, len, vel) in *notes {
                events.push((start, 0x90 | channel, key, vel));
                events.push((start + len, 0x80 | channel, key, 0));
            }
            events.sort_by_key(|e| (e.0, e.1));
            let mut body = vec![0x00, 0xff, 0x03, name.len() as u8];
            body.extend(name.bytes());
            let mut now = 0;
            for (tick, status, key, vel) in events {
                var_len(tick - now, &mut body);
                body.extend([status, key, vel]);
                now = tick;
            }
            chunk(body, &mut out);
        }
        out
    }

    fn options() -> RenderOptions {
        RenderOptions {
            sample_rate: 44_100.0,
            reverb_mix: 0.0,
            tail_secs: 0.0,
            ..RenderOptions::default()
        }
    }

    fn rms(frames: &[StereoFrame]) -> f32 {
        (frames.iter().map(|f| f.l * f.l).sum::<f32>() / frames.len().max(1) as f32).sqrt()
    }

    /// Normalized autocorrelation of the left channel at a lag of one period
    /// of `hz`: near 1 when the signal repeats at that pitch.
    fn periodicity(frames: &[StereoFrame], sample_rate: f32, hz: f32) -> f32 {
        let lag = (sample_rate / hz).round() as usize;
        let (a, b) = (&frames[..frames.len() - lag], &frames[lag..]);
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x.l * y.l).sum();
        let energy: f32 = a.iter().map(|x| x.l * x.l).sum();
        dot / energy.max(f32::MIN_POSITIVE)
    }

    #[test]
    fn parses_tracks_notes_and_tempo() {
        let bytes = smf(
            96,
            120.0,
            &[
                ("chords", 0, &[(0, 60, 96, 100), (0, 64, 96, 90)]),
                ("bass", 1, &[(96, 36, 48, 110)]),
            ],
        );
        let song = MidiSong::parse(&bytes).unwrap();
        assert_eq!(song.ticks_per_quarter, 96);
        assert_eq!(song.tempo_map, vec![(0, 500_000)]);
        assert_eq!(song.tracks.len(), 2);
        assert_eq!(song.tracks[0].name, "chords");
        assert_eq!(
            song.tracks[1].notes,
            vec![MidiNote {
                start_tick: 96,
                end_tick: 144,
                note: 36,
                velocity: 110
            }]
        );
        assert_eq!(song.end_tick, 144);
        // One bar of 4/4 at 96 PPQ, and a quarter note is half a second.
        assert_eq!(song.loop_ticks(), 384);
        assert!((song.tick_to_seconds(96) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn rejects_garbage() {
        assert!(MidiSong::parse(b"not a midi file").is_err());
    }

    #[test]
    fn tempo_changes_are_followed() {
        let mut song = MidiSong::parse(&smf(96, 120.0, &[("a", 0, &[(0, 60, 96, 100)])])).unwrap();
        song.tempo_map.push((96, 1_000_000));
        assert!((song.tick_to_seconds(192) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn voices_follow_track_names_and_overrides() {
        let track = |name: &str, channel| MidiTrack {
            name: name.into(),
            channel,
            notes: Vec::new(),
        };
        assert_eq!(
            VoiceKind::for_track(&track("Bass", 1)),
            VoiceKind::Bass(BassPreset::Default)
        );
        assert_eq!(
            VoiceKind::for_track(&track("melody", 2)),
            VoiceKind::Mono(PolyPreset::Pluck)
        );
        assert_eq!(
            VoiceKind::for_track(&track("chords", 0)),
            VoiceKind::Poly(PolyPreset::Keys)
        );
        assert_eq!(VoiceKind::for_track(&track("drums", 9)), VoiceKind::Mute);
        let mut opts = options();
        opts.voices
            .push(("chord".into(), VoiceKind::parse("poly:pad").unwrap()));
        assert_eq!(
            opts.voice_for(&track("Chords", 0)),
            VoiceKind::Poly(PolyPreset::Pad)
        );
        // A channel pattern and a default voice; percussion stays muted.
        opts.voices
            .push(("ch3".into(), VoiceKind::parse("bass:sub").unwrap()));
        opts.default_voice = Some(VoiceKind::parse("mono:strings").unwrap());
        assert_eq!(
            opts.voice_for(&track("anything", 2)),
            VoiceKind::Bass(BassPreset::Sub)
        );
        assert_eq!(
            opts.voice_for(&track("melody", 5)),
            VoiceKind::Mono(PolyPreset::Strings)
        );
        assert_eq!(opts.voice_for(&track("drums", 9)), VoiceKind::Mute);
        assert!(VoiceKind::parse("poly:nope").is_err());
        assert!(VoiceKind::parse("organ").is_err());
    }

    #[test]
    fn render_length_covers_whole_bars_per_loop() {
        let bytes = smf(96, 120.0, &[("chords", 0, &[(0, 60, 96, 100)])]);
        let song = MidiSong::parse(&bytes).unwrap();
        let mut opts = options();
        opts.loops = 2;
        // Two passes of one 2-second bar.
        assert_eq!(render_song(&song, &opts).len(), 4 * 44_100);
    }

    #[test]
    fn notes_sound_when_played_and_not_before() {
        // A quarter note starting on beat 3 of a 120 bpm bar (1.0s in).
        let bytes = smf(96, 120.0, &[("chords", 0, &[(192, 60, 96, 100)])]);
        let song = MidiSong::parse(&bytes).unwrap();
        let frames = render_song(&song, &options());
        assert_eq!(rms(&frames[..44_000]), 0.0);
        assert!(rms(&frames[44_100..66_150]) > 0.01);
    }

    #[test]
    fn each_voice_kind_plays_the_written_pitch() {
        // (track name, key, expected Hz): A3 on the poly and mono synths, A1 on bass.
        for (name, key, hz) in [
            ("chords", 57, 220.0),
            ("melody", 57, 220.0),
            ("bass", 33, 55.0),
        ] {
            let bytes = smf(96, 60.0, &[(name, 0, &[(0, key, 384, 100)])]);
            let song = MidiSong::parse(&bytes).unwrap();
            let frames = render_song(&song, &options());
            let held = &frames[8_820..22_050];
            let on_pitch = periodicity(held, 44_100.0, hz);
            // A tritone away shares no harmonics with the written note.
            let off_pitch = periodicity(held, 44_100.0, hz * 2f32.sqrt());
            assert!(
                on_pitch > 0.8 && on_pitch > off_pitch + 0.3,
                "{name}: periodicity {on_pitch} at {hz} Hz, {off_pitch} a tritone away"
            );
        }
    }

    #[test]
    fn bass_notes_outside_the_synth_range_fold_by_octaves() {
        // A4 (440 Hz) folds to 110 Hz; A0 (27.5 Hz) folds to 55 Hz.
        let a2 = bass_frequency_normalized(45);
        assert!((bass_frequency_normalized(69) - a2).abs() < 1e-6);
        assert!((bass_frequency_normalized(21) - bass_frequency_normalized(33)).abs() < 1e-6);
    }

    #[test]
    fn muted_tracks_are_silent() {
        let bytes = smf(96, 120.0, &[("chords", 0, &[(0, 60, 96, 100)])]);
        let song = MidiSong::parse(&bytes).unwrap();
        let mut opts = options();
        opts.voices.push(("chords".into(), VoiceKind::Mute));
        assert_eq!(rms(&render_song(&song, &opts)), 0.0);
    }
}

#[cfg(test)]
mod wav_tests {
    use super::*;

    #[test]
    fn writes_stereo_wav_at_both_bit_depths() {
        let frames = vec![StereoFrame { l: 0.5, r: -0.5 }; 64];
        for depth in [16u16, 24] {
            let path = std::env::temp_dir().join(format!("gooey_midi_render_{depth}.wav"));
            write_stereo_wav(&path, &frames, 44_100.0, depth).unwrap();
            let reader = hound::WavReader::open(&path).unwrap();
            assert_eq!(reader.spec().channels, 2);
            assert_eq!(reader.spec().bits_per_sample, depth);
            assert_eq!(reader.len(), 128);
            std::fs::remove_file(&path).unwrap();
        }
        let path = std::env::temp_dir().join("gooey_midi_render_bad.wav");
        assert!(write_stereo_wav(&path, &frames, 44_100.0, 8).is_err());
    }
}
