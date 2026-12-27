//! C FFI bindings for the gooey audio engine
//!
//! This module exposes the audio engine to C/Swift via C-compatible functions.
//! Designed for integration with iOS (and other platforms in the future).

use crate::automation::control::{
    AutomationCommand, AutomationControl, AutomationState, AUTOMATION_QUEUE_CAPACITY,
};
use crate::automation::{
    active_definition, MacroBank, MacroDefinition, MacroLfoRunner, MacroLfoSettings, MacroLfoShape,
    MacroMapping, MotionClock, MotionCurve, MotionDefinition, MotionDuration, MotionEndMode,
    MotionPhase, MotionQuantize, MotionRunner, ParamTarget,
};
use crate::effects::{
    DelayEffect, DelayTiming, Effect, FeedbackWaveshaper, LowpassFilterEffect, PlateReverbEffect,
    SoftLimiter, SpringReverbEffect, TiltFilterEffect, TubeCompressor, TubeSaturation, Waveshaper,
};
use crate::engine::lfo::{Lfo, LfoWaveform, MusicalDivision};
use crate::engine::{
    Instrument, Modulatable, Sequencer, SequencerBlendSetting, SequencerStepSettings,
};
use crate::envelope::ADSRConfig;
use crate::frame::StereoFrame;
use crate::instruments::multisample::{
    LoopMode, MultiSampleConfig, MultiSampleInstrument, SampleMap, SampleZone,
};
use crate::instruments::multisample_control::{
    MultiSampleCommand, MultiSampleControl, MULTISAMPLE_INSTRUMENT_COUNT,
};
use crate::instruments::poly_synth_control::{PolySynthControl, PolySynthPending};
use crate::instruments::sampler_control::{SamplerCommand, SamplerControl};
use crate::instruments::{
    BassConfig, BassSynth, FilterSlope, Granulator, HiHat2, HiHat2Config, KickConfig, KickDrum,
    MelodyNotePool, MelodyVoice, NoiseColor, NoteLoop, NoteLoopEvent, NoteSynth, PercussionEngine,
    PercussionEngineKind, PercussionPreset, PolyModRoute, PolyModSource, PolySynth,
    PolySynthConfig, SampleBuffer, SamplerBuffer, SamplerRack, SnareConfig, SnareDrum, Tom2,
    Tom2Config, TwinCorePercBodyMode, TwinCorePercConfig, TwinCorePercNoiseMode, TwinCorePercVoice,
};
use crate::live_control::{
    DrumCell, EngineLifecycle, LiveCommand, LiveControlShared, SynthGesture, DRUM_LANE_COUNT,
    DRUM_STEP_COUNT, LIVE_QUEUE_CAPACITY,
};
use crate::metronome::{Metronome, MetronomeDivision, DEFAULT_METRONOME_LEVEL};
use crate::mixer::graph::SOURCE_CAPACITY;
use crate::mixer::{
    ChannelEffect, EffectChain, LaunchQuantization, Mixer, MixerControl, MixerGraph, PitchMode,
    RetrimTiming, StereoSampleBuffer,
};
use crate::music::{
    apply_voicing, available_voicings, transform_progression_voicings, Chord, ChordSet, Key,
    NoteName, ProgressionChord, ScaleType, VoiceLeadingStrategy, VoicingType, PADS_PER_SET,
};
use crate::output_scope::{OutputScopeBuffer, OutputScopeCapture};
use crate::performance::control::{ChordControl, ChordControlScratch};
use crate::performance::{
    prepare_chord_event, ChordCommandAction, ChordGate, ChordLoopSnapshot, PerformanceRecorder,
    PlayerAction, PreparedChordEvent, RecordMode, CHORD_TARGET_PIANO, CHORD_TARGET_POLY,
    TICKS_PER_QUARTER,
};
use crate::utils::{PresetBlender, SmoothedParam};
use std::ffi::{c_char, c_void, CStr, CString};
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

// =============================================================================
// LFO constants
// =============================================================================

/// Number of LFOs in the pool
pub const LFO_COUNT: usize = 8;
/// Maximum number of routes per LFO
pub const LFO_MAX_ROUTES: usize = 16;

/// LFO timing: 4 bars (16 beats)
pub const LFO_TIMING_FOUR_BARS: u32 = 0;
/// LFO timing: 2 bars (8 beats)
pub const LFO_TIMING_TWO_BARS: u32 = 1;
/// LFO timing: 1 bar (4 beats)
pub const LFO_TIMING_ONE_BAR: u32 = 2;
/// LFO timing: Half note (2 beats)
pub const LFO_TIMING_HALF: u32 = 3;
/// LFO timing: Quarter note (1 beat)
pub const LFO_TIMING_QUARTER: u32 = 4;
/// LFO timing: Eighth note (1/2 beat)
pub const LFO_TIMING_EIGHTH: u32 = 5;
/// LFO timing: Sixteenth note (1/4 beat)
pub const LFO_TIMING_SIXTEENTH: u32 = 6;
/// LFO timing: Thirty-second note (1/8 beat)
pub const LFO_TIMING_THIRTY_SECOND: u32 = 7;
/// Invalid LFO value (returned on error or when LFO is in Hz mode)
pub const LFO_INVALID: u32 = 0xFFFFFFFF;

/// LFO waveform: sine (the default).
pub const LFO_WAVEFORM_SINE: u32 = 0;
/// LFO waveform: linear 0 → 1 → 0 → -1 → 0.
pub const LFO_WAVEFORM_TRIANGLE: u32 = 1;
/// LFO waveform: rising ramp, starting at 0 like sine.
pub const LFO_WAVEFORM_SAW: u32 = 2;
/// LFO waveform: 1 for the first half of the cycle, -1 for the second.
pub const LFO_WAVEFORM_SQUARE: u32 = 3;
/// LFO waveform: a random level held for each cycle.
pub const LFO_WAVEFORM_SAMPLE_HOLD: u32 = 4;

const _: () = assert!(LfoWaveform::Sine as u32 == LFO_WAVEFORM_SINE);
const _: () = assert!(LfoWaveform::Triangle as u32 == LFO_WAVEFORM_TRIANGLE);
const _: () = assert!(LfoWaveform::Saw as u32 == LFO_WAVEFORM_SAW);
const _: () = assert!(LfoWaveform::Square as u32 == LFO_WAVEFORM_SQUARE);
const _: () = assert!(LfoWaveform::SampleHold as u32 == LFO_WAVEFORM_SAMPLE_HOLD);

// =============================================================================
// Twin-core percussion standalone voice constants
// =============================================================================

pub const TWIN_CORE_PERC_PARAM_COUNT: u32 = 12;
pub const TWIN_CORE_PERC_PRESET_KICK: u32 = 0;
pub const TWIN_CORE_PERC_PRESET_TOM: u32 = 1;
pub const TWIN_CORE_PERC_PRESET_SNARE: u32 = 2;
pub const TWIN_CORE_PERC_PRESET_CLAP: u32 = 3;
pub const TWIN_CORE_PERC_PRESET_METALLIC: u32 = 4;
pub const TWIN_CORE_PERC_BODY_LOW: u32 = 0;
pub const TWIN_CORE_PERC_BODY_MID: u32 = 1;
pub const TWIN_CORE_PERC_BODY_HIGH: u32 = 2;
pub const TWIN_CORE_PERC_NOISE_LOWPASS: u32 = 0;
pub const TWIN_CORE_PERC_NOISE_HIGHPASS: u32 = 1;
pub const TWIN_CORE_PERC_NOISE_BODY: u32 = 2;
pub const PERCUSSION_ENGINE_ROUTING_MATRIX: u32 = 0;
pub const PERCUSSION_ENGINE_TWIN_CORE: u32 = 1;
pub const PERCUSSION_PRESET_KICK: u32 = 0;
pub const PERCUSSION_PRESET_TOM: u32 = 1;
pub const PERCUSSION_PRESET_SNARE: u32 = 2;
pub const PERCUSSION_PRESET_CLAP_HYBRID: u32 = 3;
pub const PERCUSSION_PRESET_METALLIC: u32 = 4;

/// LFO route configuration
#[derive(Clone)]
struct LfoRoute {
    /// Unique ID for this route (used for removal)
    id: u32,
    /// Target channel slot index (0–4), independent of the selected type.
    instrument: u32,
    /// Target parameter index (KICK_PARAM_FREQUENCY, etc.)
    param: u32,
    /// Modulation depth for this route (0.0 to 1.0)
    depth: f32,
}

/// Maximum number of MIDI events buffered per render pass.
/// Events beyond this limit are silently dropped to avoid audio-thread allocation.
const MIDI_EVENT_CAPACITY: usize = 64;

/// A MIDI event produced by the sequencer during render.
///
/// Used to export note-on events to the host (e.g., AUv3 MIDI output).
/// `sample_offset` is the frame position within the render buffer (0 to frameCount-1)
/// where the note fired, enabling sample-accurate MIDI timing.
#[repr(C)]
pub struct GooeyMidiEvent {
    pub instrument_index: u32,
    pub velocity: f32,
    pub sample_offset: u32,
}

// =============================================================================
// Live-control ABI data
// =============================================================================

/// Version of the additive live-control C ABI.
pub const GOOEY_LIVE_CONTROL_API_VERSION: u32 = 1;
/// Maximum accepted commands waiting for one render-buffer boundary.
pub const GOOEY_LIVE_CONTROL_QUEUE_CAPACITY: u32 = 64;
/// Fixed number of drum lanes in a submitted snapshot.
pub const GOOEY_DRUM_LANE_COUNT: u32 = 4;
/// Fixed number of steps in each drum lane.
pub const GOOEY_DRUM_STEP_COUNT: u32 = 16;
/// Maximum effects in one submitted track rack.
pub const GOOEY_TRACK_RACK_MAX_EFFECTS: u32 = 8;

pub const GOOEY_DRUM_LANE_KICK: u32 = 0;
pub const GOOEY_DRUM_LANE_SNARE: u32 = 1;
pub const GOOEY_DRUM_LANE_HIHAT: u32 = 2;
pub const GOOEY_DRUM_LANE_TOM: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GooeyDrumStep {
    pub enabled: u32,
    pub velocity: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GooeyDrumPattern {
    // Keep these dimensions literal so cbindgen emits a standalone C POD;
    // matching public GOOEY_* constants are documented alongside it.
    pub lanes: [[GooeyDrumStep; 16]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyEffectParamDescriptor {
    pub param: u32,
    pub value: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyEffectDescriptor {
    pub effect: u32,
    pub params: *const GooeyEffectParamDescriptor,
    pub param_count: u32,
}

/// Opaque, single-producer endpoint for controls that are safe while rendering.
pub struct GooeyLiveControl {
    shared: Arc<LiveControlShared>,
    track_count: usize,
    active_sources: Vec<bool>,
    projected_rack_generations: Vec<u64>,
    projected_rack_layouts: Vec<Vec<u32>>,
    sample_rate: f32,
    bpm: f32,
}

impl Drop for GooeyLiveControl {
    fn drop(&mut self) {
        self.shared.reap_retired();
        self.shared.lifecycle.detach_control();
    }
}

// =============================================================================
// Channel instrument and blender enums
// =============================================================================

/// A polymorphic instrument that can be any drum synth type.
/// Each channel holds one of these, enabling runtime instrument reassignment.
pub(crate) enum ChannelInstrument {
    Kick(KickDrum),
    Snare(SnareDrum),
    HiHat(HiHat2),
    Tom(Tom2),
    Bass(BassSynth),
    Resonator(PercussionEngine),
    TwinCore(PercussionEngine),
}

impl ChannelInstrument {
    /// Returns the instrument type constant for this variant.
    fn instrument_type(&self) -> u32 {
        match self {
            Self::Kick(_) => INSTRUMENT_KICK,
            Self::Snare(_) => INSTRUMENT_SNARE,
            Self::HiHat(_) => INSTRUMENT_HIHAT,
            Self::Tom(_) => INSTRUMENT_TOM,
            Self::Bass(_) => INSTRUMENT_BASS,
            Self::Resonator(_) => INSTRUMENT_RESONATOR,
            Self::TwinCore(_) => INSTRUMENT_TWIN_CORE,
        }
    }

    /// Trigger the instrument with a given velocity.
    fn trigger_with_velocity(&mut self, time: f64, velocity: f32) {
        match self {
            Self::Kick(k) => k.trigger_with_velocity(time, velocity),
            Self::Snare(s) => s.trigger_with_velocity(time, velocity),
            Self::HiHat(h) => h.trigger_with_velocity(time, velocity),
            Self::Tom(t) => t.trigger_with_velocity(time, velocity),
            Self::Bass(b) => b.trigger_with_velocity(time, velocity),
            Self::Resonator(p) | Self::TwinCore(p) => p.trigger_with_velocity(time, velocity),
        }
    }

    /// Snap all smoothed parameters to their targets instantly.
    /// Used for per-step sequencer blend overrides to avoid off-by-one latency.
    fn snap_params(&mut self) {
        match self {
            Self::Kick(k) => k.snap_params(),
            Self::Snare(s) => s.snap_params(),
            Self::HiHat(h) => h.snap_params(),
            Self::Tom(_) => {} // Tom2 uses plain f32, already immediate
            Self::Bass(b) => b.snap_params(),
            Self::Resonator(_) | Self::TwinCore(_) => {}
        }
    }

    /// Generate the next audio sample.
    fn tick(&mut self, current_time: f64) -> f32 {
        match self {
            Self::Kick(k) => k.tick(current_time),
            Self::Snare(s) => s.tick(current_time),
            Self::HiHat(h) => h.tick(current_time),
            Self::Tom(t) => t.tick(current_time),
            Self::Bass(b) => b.tick(current_time),
            Self::Resonator(p) | Self::TwinCore(p) => p.tick(current_time),
        }
    }

    /// Get the current normalized frequency parameter (0-1) for pitched instruments.
    fn get_freq_param(&self) -> Option<f32> {
        match self {
            Self::Kick(k) => Some(k.params.frequency.get()),
            Self::Tom(t) => Some(t.tune()),
            Self::Bass(b) => Some(b.params.frequency.get()),
            _ => None,
        }
    }

    /// Get the current tuning value (0-1, 0.5 = neutral).
    fn get_tuning(&self) -> f32 {
        match self {
            Self::Kick(k) => k.params.tuning.get(),
            Self::Snare(s) => s.params.tuning.get(),
            Self::HiHat(h) => h.params.tuning.get(),
            Self::Tom(t) => t.tuning(),
            Self::Bass(b) => b.params.tuning.get(),
            Self::Resonator(p) => p.routing_matrix().map_or(0.5, |v| v.channel_tuning()),
            Self::TwinCore(p) => p.twin_core().map_or(0.5, |v| v.channel_tuning()),
        }
    }

    /// Read the commanded tuning for an instrument swap, even if smoothing is
    /// still in progress on a legacy voice.
    fn tuning_target(&self) -> f32 {
        match self {
            Self::Kick(k) => k.params.tuning.target(),
            Self::Snare(s) => s.params.tuning.target(),
            Self::HiHat(h) => h.params.tuning.target(),
            Self::Tom(t) => t.tuning(),
            Self::Bass(b) => b.params.tuning.target(),
            Self::Resonator(p) => p.routing_matrix().map_or(0.5, |v| v.channel_tuning()),
            Self::TwinCore(p) => p.twin_core().map_or(0.5, |v| v.channel_tuning()),
        }
    }

    fn set_tuning(&mut self, value: f32) {
        if !value.is_finite() {
            return;
        }
        match self {
            Self::Resonator(p) => {
                if let Some(v) = p.routing_matrix_mut() {
                    v.set_channel_tuning(value);
                }
            }
            Self::TwinCore(p) => {
                if let Some(v) = p.twin_core_mut() {
                    v.set_channel_tuning(value);
                }
            }
            _ => {
                let param = match self.instrument_type() {
                    INSTRUMENT_KICK => KICK_PARAM_TUNING,
                    INSTRUMENT_SNARE => SNARE_PARAM_TUNING,
                    INSTRUMENT_HIHAT => HIHAT_PARAM_TUNING,
                    INSTRUMENT_TOM => TOM_PARAM_TUNING,
                    INSTRUMENT_BASS => BASS_PARAM_TUNING,
                    _ => return,
                };
                self.set_param(param, value);
            }
        }
    }

    /// Set a parameter by index. Dispatches to the correct setter for the current instrument type.
    /// All parameters use normalized 0-1 range from the FFI.
    fn set_param(&mut self, param: u32, value: f32) {
        match self {
            Self::Kick(k) => match param {
                KICK_PARAM_FREQUENCY => k.set_frequency(value),
                KICK_PARAM_PUNCH => k.set_punch(value),
                KICK_PARAM_SUB => k.set_sub(value),
                KICK_PARAM_CLICK => k.set_click(value),
                KICK_PARAM_DECAY => k.set_oscillator_decay(value),
                KICK_PARAM_PITCH_ENVELOPE => k.set_pitch_envelope_amount(value),
                KICK_PARAM_VOLUME => k.set_volume(value),
                KICK_PARAM_TUNING => k.set_tuning(value),
                KICK_PARAM_PITCH_ENVELOPE_CURVE => k.set_pitch_envelope_curve(value),
                KICK_PARAM_PITCH_START_RATIO => k.set_pitch_start_ratio(value),
                KICK_PARAM_PHASE_MOD_AMOUNT => k.set_phase_mod_amount(value),
                KICK_PARAM_NOISE_AMOUNT => k.set_noise_amount(value),
                KICK_PARAM_NOISE_CUTOFF => k.set_noise_cutoff(value),
                KICK_PARAM_NOISE_RESONANCE => k.set_noise_resonance(value),
                KICK_PARAM_OVERDRIVE => k.set_overdrive(value),
                KICK_PARAM_FEEDBACK_AMOUNT => k.set_feedback(value),
                KICK_PARAM_FEEDBACK_CUTOFF => k.set_feedback_cutoff(value),
                KICK_PARAM_AMP_DECAY => k.set_amp_decay(value),
                KICK_PARAM_AMP_DECAY_CURVE => k.set_amp_decay_curve(value),
                _ => {}
            },
            Self::Snare(s) => match param {
                SNARE_PARAM_FREQUENCY => s.set_frequency(value),
                SNARE_PARAM_DECAY => s.set_decay(value),
                SNARE_PARAM_BRIGHTNESS => s.set_brightness(value),
                SNARE_PARAM_VOLUME => s.set_volume(value),
                SNARE_PARAM_TONAL => s.set_tonal(value),
                SNARE_PARAM_NOISE => s.set_noise(value),
                SNARE_PARAM_PITCH_DROP => s.set_pitch_drop(value),
                SNARE_PARAM_TONAL_DECAY => s.set_tonal_decay(value),
                SNARE_PARAM_NOISE_DECAY => s.set_noise_decay(value),
                SNARE_PARAM_NOISE_TAIL_DECAY => s.set_noise_tail_decay(value),
                SNARE_PARAM_FILTER_CUTOFF => s.set_filter_cutoff(value),
                SNARE_PARAM_FILTER_RESONANCE => s.set_filter_resonance(value),
                SNARE_PARAM_FILTER_TYPE => s.set_filter_type(value as u8),
                SNARE_PARAM_XFADE => s.set_xfade(value),
                SNARE_PARAM_PHASE_MOD_AMOUNT => s.set_phase_mod_amount(value),
                SNARE_PARAM_OVERDRIVE => s.set_overdrive(value),
                SNARE_PARAM_AMP_DECAY => s.set_amp_decay(value),
                SNARE_PARAM_AMP_DECAY_CURVE => s.set_amp_decay_curve(value),
                SNARE_PARAM_TONAL_DECAY_CURVE => s.set_tonal_decay_curve(value),
                SNARE_PARAM_TUNING => s.set_tuning(value),
                _ => {}
            },
            Self::HiHat(h) => match param {
                HIHAT_PARAM_PITCH => h.set_pitch(value),
                HIHAT_PARAM_DECAY => h.set_decay(value),
                HIHAT_PARAM_ATTACK => h.set_attack(value),
                HIHAT_PARAM_VOLUME => h.set_volume(value),
                HIHAT_PARAM_TONE => h.set_tone(value),
                HIHAT_PARAM_TUNING => h.set_tuning(value),
                HIHAT_PARAM_NOISE_COLOR => h.set_noise_color(if value.round() >= 1.0 {
                    NoiseColor::Pink
                } else {
                    NoiseColor::White
                }),
                HIHAT_PARAM_FILTER_SLOPE => h.set_filter_slope(if value.round() >= 1.0 {
                    FilterSlope::Db24
                } else {
                    FilterSlope::Db12
                }),
                _ => {}
            },
            Self::Tom(t) => {
                // Tom2 uses 0-100 range internally, FFI uses 0-1 normalized
                let scaled = value.clamp(0.0, 1.0) * 100.0;
                match param {
                    TOM_PARAM_TUNE => t.set_tune(scaled),
                    TOM_PARAM_BEND => t.set_bend(scaled),
                    TOM_PARAM_TONE => t.set_tone(scaled),
                    TOM_PARAM_COLOR => t.set_color(scaled),
                    TOM_PARAM_DECAY => t.set_decay(scaled),
                    TOM_PARAM_MEMBRANE => t.set_membrane(scaled),
                    TOM_PARAM_MEMBRANE_Q => t.set_membrane_q(scaled),
                    TOM_PARAM_VOLUME => t.set_volume(scaled),
                    // Tuning uses 0-1 directly (not 0-100)
                    TOM_PARAM_TUNING => t.set_tuning(value.clamp(0.0, 1.0)),
                    _ => {}
                }
            }
            Self::Bass(b) => match param {
                BASS_PARAM_FREQUENCY => b.set_frequency(value),
                BASS_PARAM_SUB_LEVEL => b.set_sub_level(value),
                BASS_PARAM_OSC_LEVEL => b.set_osc_level(value),
                BASS_PARAM_DETUNE_LEVEL => b.set_detune_level(value),
                BASS_PARAM_DETUNE_AMOUNT => b.set_detune_amount(value),
                BASS_PARAM_OSC_SHAPE => b.set_osc_shape(value),
                BASS_PARAM_FILTER_CUTOFF => b.set_filter_cutoff(value),
                BASS_PARAM_FILTER_RESONANCE => b.set_filter_resonance(value),
                BASS_PARAM_FILTER_ENV_AMOUNT => b.set_filter_env_amount(value),
                BASS_PARAM_FILTER_ENV_DECAY => b.set_filter_env_decay(value),
                BASS_PARAM_FILTER_ENV_CURVE => b.set_filter_env_curve(value),
                BASS_PARAM_AMP_DECAY => b.set_amp_decay(value),
                BASS_PARAM_AMP_DECAY_CURVE => b.set_amp_decay_curve(value),
                BASS_PARAM_OVERDRIVE => b.set_overdrive(value),
                BASS_PARAM_VOLUME => b.set_volume(value),
                BASS_PARAM_TUNING => b.set_tuning(value),
                _ => {}
            },
            Self::Resonator(p) => {
                if param < RESONATOR_PARAM_COUNT && value.is_finite() {
                    p.set_parameter_normalized(param as usize, value.clamp(0.0, 1.0));
                }
            }
            Self::TwinCore(p) => {
                if !value.is_finite() {
                    return;
                }
                if param < TWIN_CORE_PERC_PARAM_COUNT {
                    p.set_parameter_normalized(param as usize, value.clamp(0.0, 1.0));
                } else if let Some(voice) = p.twin_core_mut() {
                    let mode = value.round().clamp(0.0, 2.0) as u32;
                    match param {
                        TWIN_CORE_PARAM_BODY_MODE => voice.set_body_mode(match mode {
                            0 => TwinCorePercBodyMode::Low,
                            1 => TwinCorePercBodyMode::Mid,
                            _ => TwinCorePercBodyMode::High,
                        }),
                        TWIN_CORE_PARAM_NOISE_MODE => voice.set_noise_mode(match mode {
                            0 => TwinCorePercNoiseMode::Lowpass,
                            1 => TwinCorePercNoiseMode::Highpass,
                            _ => TwinCorePercNoiseMode::Body,
                        }),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Read the most-recently-set value of a parameter, in the same normalized 0-1
    /// range used by `set_param`. Returns `f32::NAN` if `param` is not recognized
    /// for the current variant.
    ///
    /// Uses `SmoothedParam::target()` (not `.get()`) so callers see the value they
    /// set, independent of any in-flight smoothing — appropriate for state recovery.
    fn get_param(&self, param: u32) -> f32 {
        match self {
            Self::Kick(k) => match param {
                KICK_PARAM_FREQUENCY => k.params.frequency.target(),
                KICK_PARAM_PUNCH => k.params.punch.target(),
                KICK_PARAM_SUB => k.params.sub.target(),
                KICK_PARAM_CLICK => k.params.click.target(),
                KICK_PARAM_DECAY => k.params.oscillator_decay.target(),
                KICK_PARAM_PITCH_ENVELOPE => k.params.pitch_envelope_amount.target(),
                KICK_PARAM_VOLUME => k.params.volume.target(),
                KICK_PARAM_TUNING => k.params.tuning.target(),
                KICK_PARAM_PITCH_ENVELOPE_CURVE => k.params.pitch_envelope_curve.target(),
                KICK_PARAM_PITCH_START_RATIO => k.params.pitch_start_ratio.target(),
                KICK_PARAM_PHASE_MOD_AMOUNT => k.params.phase_mod_amount.target(),
                KICK_PARAM_NOISE_AMOUNT => k.params.noise_amount.target(),
                KICK_PARAM_NOISE_CUTOFF => k.params.noise_cutoff.target(),
                KICK_PARAM_NOISE_RESONANCE => k.params.noise_resonance.target(),
                KICK_PARAM_OVERDRIVE => k.params.overdrive.target(),
                KICK_PARAM_FEEDBACK_AMOUNT => k.params.feedback.target(),
                KICK_PARAM_FEEDBACK_CUTOFF => k.params.feedback_cutoff.target(),
                KICK_PARAM_AMP_DECAY => k.params.amp_decay.target(),
                KICK_PARAM_AMP_DECAY_CURVE => k.params.amp_decay_curve.target(),
                _ => f32::NAN,
            },
            Self::Snare(s) => match param {
                SNARE_PARAM_FREQUENCY => s.params.frequency.target(),
                SNARE_PARAM_DECAY => s.params.decay.target(),
                SNARE_PARAM_BRIGHTNESS => s.params.brightness.target(),
                SNARE_PARAM_VOLUME => s.params.volume.target(),
                SNARE_PARAM_TONAL => s.params.tonal.target(),
                SNARE_PARAM_NOISE => s.params.noise.target(),
                SNARE_PARAM_PITCH_DROP => s.params.pitch_drop.target(),
                SNARE_PARAM_TONAL_DECAY => s.params.tonal_decay.target(),
                SNARE_PARAM_NOISE_DECAY => s.params.noise_decay.target(),
                SNARE_PARAM_NOISE_TAIL_DECAY => s.params.noise_tail_decay.target(),
                SNARE_PARAM_FILTER_CUTOFF => s.params.filter_cutoff.target(),
                SNARE_PARAM_FILTER_RESONANCE => s.params.filter_resonance.target(),
                SNARE_PARAM_FILTER_TYPE => s.params.filter_type as f32,
                SNARE_PARAM_XFADE => s.params.xfade.target(),
                SNARE_PARAM_PHASE_MOD_AMOUNT => s.params.phase_mod_amount.target(),
                SNARE_PARAM_OVERDRIVE => s.params.overdrive.target(),
                SNARE_PARAM_AMP_DECAY => s.params.amp_decay.target(),
                SNARE_PARAM_AMP_DECAY_CURVE => s.params.amp_decay_curve.target(),
                SNARE_PARAM_TONAL_DECAY_CURVE => s.params.tonal_decay_curve.target(),
                SNARE_PARAM_TUNING => s.params.tuning.target(),
                _ => f32::NAN,
            },
            Self::HiHat(h) => match param {
                HIHAT_PARAM_PITCH => h.params.pitch.target(),
                HIHAT_PARAM_DECAY => h.params.decay.target(),
                HIHAT_PARAM_ATTACK => h.params.attack.target(),
                HIHAT_PARAM_VOLUME => h.params.volume.target(),
                HIHAT_PARAM_TONE => h.params.tone.target(),
                HIHAT_PARAM_TUNING => h.params.tuning.target(),
                HIHAT_PARAM_NOISE_COLOR => match h.noise_color {
                    NoiseColor::White => 0.0,
                    NoiseColor::Pink => 1.0,
                },
                HIHAT_PARAM_FILTER_SLOPE => match h.filter_slope {
                    FilterSlope::Db12 => 0.0,
                    FilterSlope::Db24 => 1.0,
                },
                _ => f32::NAN,
            },
            Self::Tom(t) => match param {
                // Tom2 stores 0-100 internally; renormalize to 0-1 for the FFI surface.
                TOM_PARAM_TUNE => t.tune() / 100.0,
                TOM_PARAM_BEND => t.bend() / 100.0,
                TOM_PARAM_TONE => t.tone() / 100.0,
                TOM_PARAM_COLOR => t.color() / 100.0,
                TOM_PARAM_DECAY => t.decay() / 100.0,
                TOM_PARAM_MEMBRANE => t.membrane() / 100.0,
                TOM_PARAM_MEMBRANE_Q => t.membrane_q() / 100.0,
                TOM_PARAM_VOLUME => t.volume() / 100.0,
                // Tuning is stored 0-1 directly, mirroring the setter exception.
                TOM_PARAM_TUNING => t.tuning(),
                _ => f32::NAN,
            },
            Self::Bass(b) => match param {
                BASS_PARAM_FREQUENCY => b.params.frequency.target(),
                BASS_PARAM_SUB_LEVEL => b.params.sub_level.target(),
                BASS_PARAM_OSC_LEVEL => b.params.osc_level.target(),
                BASS_PARAM_DETUNE_LEVEL => b.params.detune_level.target(),
                BASS_PARAM_DETUNE_AMOUNT => b.params.detune_amount.target(),
                BASS_PARAM_OSC_SHAPE => b.params.osc_shape.target(),
                BASS_PARAM_FILTER_CUTOFF => b.params.filter_cutoff.target(),
                BASS_PARAM_FILTER_RESONANCE => b.params.filter_resonance.target(),
                BASS_PARAM_FILTER_ENV_AMOUNT => b.params.filter_env_amount.target(),
                BASS_PARAM_FILTER_ENV_DECAY => b.params.filter_env_decay.target(),
                BASS_PARAM_FILTER_ENV_CURVE => b.params.filter_env_curve.target(),
                BASS_PARAM_AMP_DECAY => b.params.amp_decay.target(),
                BASS_PARAM_AMP_DECAY_CURVE => b.params.amp_decay_curve.target(),
                BASS_PARAM_OVERDRIVE => b.params.overdrive.target(),
                BASS_PARAM_VOLUME => b.params.volume.target(),
                BASS_PARAM_TUNING => b.params.tuning.target(),
                _ => f32::NAN,
            },
            Self::Resonator(p) => p.parameter_normalized(param as usize).unwrap_or(f32::NAN),
            Self::TwinCore(p) => match param {
                TWIN_CORE_PARAM_BODY_MODE => {
                    match p.twin_core().map(|v| v.config_targets().body_mode) {
                        Some(TwinCorePercBodyMode::Low) => 0.0,
                        Some(TwinCorePercBodyMode::Mid) => 1.0,
                        Some(TwinCorePercBodyMode::High) => 2.0,
                        None => f32::NAN,
                    }
                }
                TWIN_CORE_PARAM_NOISE_MODE => {
                    match p.twin_core().map(|v| v.config_targets().noise_mode) {
                        Some(TwinCorePercNoiseMode::Lowpass) => 0.0,
                        Some(TwinCorePercNoiseMode::Highpass) => 1.0,
                        Some(TwinCorePercNoiseMode::Body) => 2.0,
                        None => f32::NAN,
                    }
                }
                _ => p.parameter_normalized(param as usize).unwrap_or(f32::NAN),
            },
        }
    }

    /// Apply LFO modulation to a parameter. Uses bipolar modulation for smoothed params.
    fn apply_modulation(&mut self, param: u32, value: f32) {
        match self {
            Self::Kick(k) => match param {
                KICK_PARAM_FREQUENCY => k.params.frequency.set_bipolar(value),
                KICK_PARAM_PUNCH => k.params.punch.set_bipolar(value),
                KICK_PARAM_SUB => k.params.sub.set_bipolar(value),
                KICK_PARAM_CLICK => k.params.click.set_bipolar(value),
                KICK_PARAM_DECAY => k.params.oscillator_decay.set_bipolar(value),
                // KICK_PARAM_PITCH_ENVELOPE is no longer modulatable: it was
                // baked at trigger time and never re-read. Use KICK_PARAM_TUNING
                // for live pitch modulation instead.
                KICK_PARAM_VOLUME => k.params.volume.set_bipolar(value),
                KICK_PARAM_TUNING => k.params.tuning.set_bipolar(value),
                // Curve, start ratio and amp decay are latched at trigger, so
                // modulating them shapes the next hit rather than the current one.
                KICK_PARAM_PITCH_ENVELOPE_CURVE => k.params.pitch_envelope_curve.set_bipolar(value),
                KICK_PARAM_PITCH_START_RATIO => k.params.pitch_start_ratio.set_bipolar(value),
                KICK_PARAM_PHASE_MOD_AMOUNT => k.params.phase_mod_amount.set_bipolar(value),
                KICK_PARAM_NOISE_AMOUNT => k.params.noise_amount.set_bipolar(value),
                KICK_PARAM_NOISE_CUTOFF => k.params.noise_cutoff.set_bipolar(value),
                KICK_PARAM_NOISE_RESONANCE => k.params.noise_resonance.set_bipolar(value),
                KICK_PARAM_OVERDRIVE => k.params.overdrive.set_bipolar(value),
                KICK_PARAM_FEEDBACK_AMOUNT => k.params.feedback.set_bipolar(value),
                KICK_PARAM_FEEDBACK_CUTOFF => k.params.feedback_cutoff.set_bipolar(value),
                KICK_PARAM_AMP_DECAY => k.params.amp_decay.set_bipolar(value),
                KICK_PARAM_AMP_DECAY_CURVE => k.params.amp_decay_curve.set_bipolar(value),
                _ => {}
            },
            Self::Snare(s) => match param {
                SNARE_PARAM_FREQUENCY => s.params.frequency.set_bipolar(value),
                SNARE_PARAM_DECAY => s.params.decay.set_bipolar(value),
                SNARE_PARAM_BRIGHTNESS => s.params.brightness.set_bipolar(value),
                SNARE_PARAM_VOLUME => s.params.volume.set_bipolar(value),
                SNARE_PARAM_TONAL => s.params.tonal.set_bipolar(value),
                SNARE_PARAM_NOISE => s.params.noise.set_bipolar(value),
                SNARE_PARAM_PITCH_DROP => s.params.pitch_drop.set_bipolar(value),
                SNARE_PARAM_TONAL_DECAY => s.params.tonal_decay.set_bipolar(value),
                SNARE_PARAM_NOISE_DECAY => s.params.noise_decay.set_bipolar(value),
                SNARE_PARAM_NOISE_TAIL_DECAY => s.params.noise_tail_decay.set_bipolar(value),
                SNARE_PARAM_FILTER_CUTOFF => s.params.filter_cutoff.set_bipolar(value),
                SNARE_PARAM_FILTER_RESONANCE => s.params.filter_resonance.set_bipolar(value),
                SNARE_PARAM_XFADE => s.params.xfade.set_bipolar(value),
                SNARE_PARAM_PHASE_MOD_AMOUNT => s.params.phase_mod_amount.set_bipolar(value),
                SNARE_PARAM_OVERDRIVE => s.params.overdrive.set_bipolar(value),
                SNARE_PARAM_AMP_DECAY => s.params.amp_decay.set_bipolar(value),
                SNARE_PARAM_AMP_DECAY_CURVE => s.params.amp_decay_curve.set_bipolar(value),
                SNARE_PARAM_TONAL_DECAY_CURVE => s.params.tonal_decay_curve.set_bipolar(value),
                SNARE_PARAM_TUNING => s.params.tuning.set_bipolar(value),
                _ => {}
            },
            Self::HiHat(h) => match param {
                HIHAT_PARAM_PITCH => h.params.pitch.set_bipolar(value),
                HIHAT_PARAM_DECAY => h.params.decay.set_bipolar(value),
                HIHAT_PARAM_ATTACK => h.params.attack.set_bipolar(value),
                HIHAT_PARAM_TONE => h.params.tone.set_bipolar(value),
                HIHAT_PARAM_VOLUME => h.params.volume.set_bipolar(value),
                HIHAT_PARAM_TUNING => h.params.tuning.set_bipolar(value),
                _ => {}
            },
            Self::Tom(t) => {
                // Tom2 uses 0-100 range, scale modulation accordingly
                let scaled = value * 100.0;
                match param {
                    TOM_PARAM_TUNE => t.set_tune(scaled),
                    TOM_PARAM_BEND => t.set_bend(scaled),
                    TOM_PARAM_TONE => t.set_tone(scaled),
                    TOM_PARAM_COLOR => t.set_color(scaled),
                    TOM_PARAM_DECAY => t.set_decay(scaled),
                    TOM_PARAM_MEMBRANE => t.set_membrane(scaled),
                    TOM_PARAM_MEMBRANE_Q => t.set_membrane_q(scaled),
                    TOM_PARAM_VOLUME => t.set_volume(scaled),
                    // Tuning uses 0-1 directly (not 0-100)
                    TOM_PARAM_TUNING => t.set_tuning(value.clamp(0.0, 1.0)),
                    _ => {}
                }
            }
            Self::Bass(b) => match param {
                BASS_PARAM_FREQUENCY => b.params.frequency.set_bipolar(value),
                BASS_PARAM_SUB_LEVEL => b.params.sub_level.set_bipolar(value),
                BASS_PARAM_OSC_LEVEL => b.params.osc_level.set_bipolar(value),
                BASS_PARAM_DETUNE_LEVEL => b.params.detune_level.set_bipolar(value),
                BASS_PARAM_DETUNE_AMOUNT => b.params.detune_amount.set_bipolar(value),
                BASS_PARAM_OSC_SHAPE => b.params.osc_shape.set_bipolar(value),
                BASS_PARAM_FILTER_CUTOFF => b.params.filter_cutoff.set_bipolar(value),
                BASS_PARAM_FILTER_RESONANCE => b.params.filter_resonance.set_bipolar(value),
                BASS_PARAM_FILTER_ENV_AMOUNT => b.params.filter_env_amount.set_bipolar(value),
                BASS_PARAM_FILTER_ENV_DECAY => b.params.filter_env_decay.set_bipolar(value),
                BASS_PARAM_FILTER_ENV_CURVE => b.params.filter_env_curve.set_bipolar(value),
                BASS_PARAM_AMP_DECAY => b.params.amp_decay.set_bipolar(value),
                BASS_PARAM_AMP_DECAY_CURVE => b.params.amp_decay_curve.set_bipolar(value),
                BASS_PARAM_OVERDRIVE => b.params.overdrive.set_bipolar(value),
                BASS_PARAM_VOLUME => b.params.volume.set_bipolar(value),
                BASS_PARAM_TUNING => b.params.tuning.set_bipolar(value),
                _ => {}
            },
            Self::Resonator(p) => {
                if let Some(name) = p.parameter_name(param as usize) {
                    if let Some(voice) = p.routing_matrix_mut() {
                        let _ = voice.apply_modulation(name, value);
                    }
                }
            }
            Self::TwinCore(p) => {
                if param < TWIN_CORE_PERC_PARAM_COUNT {
                    p.set_parameter_normalized(
                        param as usize,
                        (value.clamp(-1.0, 1.0) + 1.0) * 0.5,
                    );
                } else if param == TWIN_CORE_PARAM_BODY_MODE || param == TWIN_CORE_PARAM_NOISE_MODE
                {
                    let mode = (value.clamp(-1.0, 1.0) + 1.0).round();
                    if let Some(voice) = p.twin_core_mut() {
                        if param == TWIN_CORE_PARAM_BODY_MODE {
                            voice.set_body_mode(match mode as u32 {
                                0 => TwinCorePercBodyMode::Low,
                                1 => TwinCorePercBodyMode::Mid,
                                _ => TwinCorePercBodyMode::High,
                            });
                        } else {
                            voice.set_noise_mode(match mode as u32 {
                                0 => TwinCorePercNoiseMode::Lowpass,
                                1 => TwinCorePercNoiseMode::Highpass,
                                _ => TwinCorePercNoiseMode::Body,
                            });
                        }
                    }
                }
            }
        }
    }
}

/// A polymorphic preset blender matching the instrument type on a channel.
pub(crate) enum ChannelBlender {
    None,
    Kick(PresetBlender<KickConfig>),
    Snare(PresetBlender<SnareConfig>),
    HiHat(PresetBlender<HiHat2Config>),
    Tom(PresetBlender<Tom2Config>),
    Bass(PresetBlender<BassConfig>),
}

impl ChannelBlender {
    /// Blend at position (x,y) and apply the result to the instrument.
    fn blend_and_apply(&self, instrument: &mut ChannelInstrument, x: f32, y: f32) {
        match (self, instrument) {
            (Self::Kick(b), ChannelInstrument::Kick(k)) => k.set_config(b.blend(x, y)),
            (Self::Snare(b), ChannelInstrument::Snare(s)) => s.set_config(b.blend(x, y)),
            (Self::HiHat(b), ChannelInstrument::HiHat(h)) => h.set_config(b.blend(x, y)),
            (Self::Tom(b), ChannelInstrument::Tom(t)) => t.set_config(b.blend(x, y)),
            (Self::Bass(b), ChannelInstrument::Bass(bs)) => bs.set_config(b.blend(x, y)),
            _ => {} // type mismatch — should not happen if blender/instrument are kept in sync
        }
    }

    /// Set a corner preset by corner index and preset ID.
    fn set_corner_preset(&mut self, corner: u32, preset_id: u32) {
        match self {
            Self::None => {}
            Self::Kick(b) => {
                if let Some(config) = GooeyEngine::kick_preset_by_id(preset_id) {
                    match corner {
                        BLEND_CORNER_BOTTOM_LEFT => b.set_bottom_left(config),
                        BLEND_CORNER_BOTTOM_RIGHT => b.set_bottom_right(config),
                        BLEND_CORNER_TOP_LEFT => b.set_top_left(config),
                        BLEND_CORNER_TOP_RIGHT => b.set_top_right(config),
                        _ => {}
                    }
                }
            }
            Self::Snare(b) => {
                if let Some(config) = GooeyEngine::snare_preset_by_id(preset_id) {
                    match corner {
                        BLEND_CORNER_BOTTOM_LEFT => b.set_bottom_left(config),
                        BLEND_CORNER_BOTTOM_RIGHT => b.set_bottom_right(config),
                        BLEND_CORNER_TOP_LEFT => b.set_top_left(config),
                        BLEND_CORNER_TOP_RIGHT => b.set_top_right(config),
                        _ => {}
                    }
                }
            }
            Self::HiHat(b) => {
                if let Some(config) = GooeyEngine::hihat_preset_by_id(preset_id) {
                    match corner {
                        BLEND_CORNER_BOTTOM_LEFT => b.set_bottom_left(config),
                        BLEND_CORNER_BOTTOM_RIGHT => b.set_bottom_right(config),
                        BLEND_CORNER_TOP_LEFT => b.set_top_left(config),
                        BLEND_CORNER_TOP_RIGHT => b.set_top_right(config),
                        _ => {}
                    }
                }
            }
            Self::Tom(b) => {
                if let Some(config) = GooeyEngine::tom_preset_by_id(preset_id) {
                    match corner {
                        BLEND_CORNER_BOTTOM_LEFT => b.set_bottom_left(config),
                        BLEND_CORNER_BOTTOM_RIGHT => b.set_bottom_right(config),
                        BLEND_CORNER_TOP_LEFT => b.set_top_left(config),
                        BLEND_CORNER_TOP_RIGHT => b.set_top_right(config),
                        _ => {}
                    }
                }
            }
            Self::Bass(b) => {
                if let Some(config) = GooeyEngine::bass_preset_by_id(preset_id) {
                    match corner {
                        BLEND_CORNER_BOTTOM_LEFT => b.set_bottom_left(config),
                        BLEND_CORNER_BOTTOM_RIGHT => b.set_bottom_right(config),
                        BLEND_CORNER_TOP_LEFT => b.set_top_left(config),
                        BLEND_CORNER_TOP_RIGHT => b.set_top_right(config),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Create a default blender with standard corner presets for the given instrument type.
    fn default_for_type(instrument_type: u32) -> Self {
        match instrument_type {
            INSTRUMENT_RESONATOR | INSTRUMENT_TWIN_CORE => Self::None,
            INSTRUMENT_KICK => Self::Kick(PresetBlender::new(
                KickConfig::tight(),
                KickConfig::punch(),
                KickConfig::loose(),
                KickConfig::dirt(),
            )),
            INSTRUMENT_SNARE => Self::Snare(PresetBlender::new(
                SnareConfig::tight(),
                SnareConfig::loose(),
                SnareConfig::hiss(),
                SnareConfig::smack(),
            )),
            INSTRUMENT_HIHAT => Self::HiHat(PresetBlender::new(
                HiHat2Config::short(),
                HiHat2Config::loose(),
                HiHat2Config::dark(),
                HiHat2Config::soft(),
            )),
            INSTRUMENT_TOM => Self::Tom(PresetBlender::new(
                Tom2Config::derp(),
                Tom2Config::ring(),
                Tom2Config::brush(),
                Tom2Config::void_preset(),
            )),
            INSTRUMENT_BASS => Self::Bass(PresetBlender::new(
                BassConfig::acid(),
                BassConfig::sub(),
                BassConfig::reese(),
                BassConfig::stab(),
            )),
            _ => Self::Kick(PresetBlender::new(
                KickConfig::tight(),
                KickConfig::punch(),
                KickConfig::loose(),
                KickConfig::dirt(),
            )),
        }
    }

    /// Returns the default corner preset IDs for a given instrument type.
    fn default_corner_preset_ids(instrument_type: u32) -> [u32; 4] {
        match instrument_type {
            INSTRUMENT_RESONATOR | INSTRUMENT_TWIN_CORE => [u32::MAX; 4],
            INSTRUMENT_KICK => [
                KICK_PRESET_TIGHT,
                KICK_PRESET_PUNCH,
                KICK_PRESET_LOOSE,
                KICK_PRESET_DIRT,
            ],
            INSTRUMENT_SNARE => [
                SNARE_PRESET_TIGHT,
                SNARE_PRESET_LOOSE,
                SNARE_PRESET_HISS,
                SNARE_PRESET_SMACK,
            ],
            INSTRUMENT_HIHAT => [
                HIHAT_PRESET_SHORT,
                HIHAT_PRESET_LOOSE,
                HIHAT_PRESET_DARK,
                HIHAT_PRESET_SOFT,
            ],
            INSTRUMENT_TOM => [
                TOM_PRESET_DERP,
                TOM_PRESET_RING,
                TOM_PRESET_BRUSH,
                TOM_PRESET_VOID,
            ],
            INSTRUMENT_BASS => [
                BASS_PRESET_ACID,
                BASS_PRESET_SUB,
                BASS_PRESET_REESE,
                BASS_PRESET_STAB,
            ],
            _ => [0, 1, 2, 3],
        }
    }
}

/// Opaque wrapper around the audio engine for FFI
///
/// This struct provides a simplified C-compatible interface for iOS integration.
/// It manages 5 channels, each with an instrument and its own
/// 16-step sequencer with sample-accurate timing. Channels can be reassigned
/// to any instrument type at runtime.
///
/// Parameter smoothing is handled internally by each instrument,
/// so all parameter changes are automatically smoothed to prevent clicks/pops.
/// Number of drum voices in the kit (kick, snare, hihat, tom). Bass is a
/// separate top-level voice, so the addressable voice space
/// (`NUM_INSTRUMENTS` = 5) is the kit voices plus bass at index 4.
const KIT_VOICE_COUNT: usize = 4;
/// Parameter-lock slots per channel; covers the largest instrument param set.
const CHANNEL_PARAM_LOCK_CAPACITY: usize = 32;
/// Maximum independently routable sampler racks in one FFI engine.
pub const SAMPLER_RACK_MAX: u32 = 4;
/// PCM pads in each sampler rack and steps in its sequencer.
pub const SAMPLER_SLOT_COUNT: u32 = crate::instruments::sampler::SAMPLER_SLOT_COUNT as u32;
const SLOT_PITCH_RANGE: f32 = crate::instruments::sampler::SLOT_PITCH_RANGE;

/// One voice's complete per-channel state: the instrument plus its sequencer,
/// preset blender, mixer strip (fader / mute-solo / pan / peak), manual-trigger
/// latch, and per-step MIDI-note frequency save slot. This bundles what were
/// previously parallel `[_; NUM_INSTRUMENTS]` arrays into a single owned column
/// so voices can be grouped into a `DrumKit` collection and routed as sources.
struct VoiceStrip {
    instrument: ChannelInstrument,
    sequencer: Sequencer,
    blender: ChannelBlender,
    blend_enabled: bool,
    blend_x: f32,
    blend_y: f32,
    blend_corner_presets: [u32; 4],
    /// Mixer fader (0.0–1.0), applied after synthesis/blend; the blend system
    /// cannot override it. Was `instrument_channel_gains[i]`.
    channel_gain: SmoothedParam,
    /// Smoothed mute/solo multiplier for click-free transitions. Was
    /// `instrument_gains[i]`.
    mute_gain: SmoothedParam,
    /// Stereo pan (0.0 = left, 0.5 = center, 1.0 = right), equal-power. Was
    /// `instrument_pans[i]`.
    pan: SmoothedParam,
    muted: AtomicBool,
    soloed: AtomicBool,
    /// Peak amplitude since last read (f32 bits, read-and-reset by UI). Was
    /// `channel_peaks[i]`.
    peak: AtomicU32,
    trigger_pending: AtomicBool,
    trigger_velocity: AtomicU32, // f32 bits stored atomically
    /// Saved global frequency for restoring after per-step MIDI note overrides.
    saved_global_freq: Option<f32>,
    /// Per-parameter locks, indexed by the channel instrument's param index.
    /// A locked value is re-applied after every preset blend so the XY pad
    /// and per-step blends cannot overwrite it. LFOs still modulate on top.
    param_locks: [Option<f32>; CHANNEL_PARAM_LOCK_CAPACITY],
}

impl VoiceStrip {
    /// Build a voice from its instrument and a fresh sequencer. `instrument_type`
    /// selects the default preset blender and corner presets.
    fn new(
        instrument: ChannelInstrument,
        sequencer: Sequencer,
        instrument_type: u32,
        sample_rate: f32,
    ) -> Self {
        Self {
            instrument,
            sequencer,
            blender: ChannelBlender::default_for_type(instrument_type),
            blend_enabled: false,
            blend_x: 0.5,
            blend_y: 0.5,
            blend_corner_presets: ChannelBlender::default_corner_preset_ids(instrument_type),
            channel_gain: SmoothedParam::new(1.0, 0.0, 1.0, sample_rate, 10.0),
            mute_gain: SmoothedParam::new(1.0, 0.0, 1.0, sample_rate, 10.0),
            pan: SmoothedParam::new(0.5, 0.0, 1.0, sample_rate, 10.0),
            muted: AtomicBool::new(false),
            soloed: AtomicBool::new(false),
            peak: AtomicU32::new(0.0_f32.to_bits()),
            trigger_pending: AtomicBool::new(false),
            trigger_velocity: AtomicU32::new(1.0_f32.to_bits()),
            saved_global_freq: None,
            param_locks: [None; CHANNEL_PARAM_LOCK_CAPACITY],
        }
    }

    /// Blend the corner presets at (x,y) into the instrument, then re-apply
    /// any parameter locks so they win over the blended values.
    fn apply_blend(&mut self, x: f32, y: f32) {
        if matches!(self.blender, ChannelBlender::None) {
            return;
        }
        self.blender.blend_and_apply(&mut self.instrument, x, y);
        self.apply_param_locks();
    }

    /// Write every locked value back into the instrument. Allocation-free, so
    /// it is safe on the audio thread.
    fn apply_param_locks(&mut self) {
        for (param, lock) in self.param_locks.iter().enumerate() {
            if let Some(value) = *lock {
                self.instrument.set_param(param as u32, value);
            }
        }
    }

    /// Re-run the channel's blend (if enabled) so unlocked parameters return
    /// to their blended values. With blend disabled, values stay where they are.
    fn restore_blend(&mut self) {
        if self.blend_enabled {
            let (x, y) = (self.blend_x, self.blend_y);
            self.apply_blend(x, y);
        }
    }

    /// Record a new peak (read-and-reset by the UI). `level` is a pre-pan mono
    /// magnitude. Uses the same compare-and-store pattern as the old
    /// `channel_peaks` array.
    fn record_peak(&self, level: f32) {
        let prev = f32::from_bits(self.peak.load(Ordering::Relaxed));
        if level > prev {
            self.peak.store(level.to_bits(), Ordering::Relaxed);
        }
    }
}

/// A submixable collection of drum voices (kick, snare, hihat, tom). Each voice
/// keeps its own sequencer, blender, and mixer strip; the whole kit is routed as
/// one source (`SourceId::DrumKit`) in the mixer graph. Bass is intentionally not
/// a member — it is a melodic voice routed as its own source.
struct DrumKit {
    voices: [VoiceStrip; KIT_VOICE_COUNT],
}

pub struct GooeyEngine {
    track_tape: Option<crate::track_tape::Renderer>,
    /// Installed once, before rendering, by `gooey_engine_live_control_new`.
    live_control: Option<Arc<LiveControlShared>>,

    // Drum voices (kick, snare, hihat, tom) grouped as one submixable kit.
    kit: DrumKit,

    // Bass voice — a melodic instrument routed as its own source, sibling to the
    // kit. Addressed as legacy instrument index 4.
    bass: VoiceStrip,

    /// Global effects. Applied in the order described by `effect_order`,
    /// followed by the optional limiter which is always last.
    /// Processing order when enabled: saturation -> lowpass filter -> tilt filter -> delay -> compressor -> reverb -> limiter.
    delay: DelayEffect,
    delay_enabled: bool,
    lowpass_filter: LowpassFilterEffect,
    lowpass_filter_enabled: bool,
    tilt_filter: TiltFilterEffect,
    tilt_filter_enabled: bool,
    saturation: TubeSaturation,
    saturation_enabled: bool,
    compressor: TubeCompressor,
    compressor_enabled: bool,
    compressor_sidechain: u32,
    reverb: SpringReverbEffect,
    reverb_enabled: bool,
    plate_reverb: PlateReverbEffect,
    plate_reverb_enabled: bool,
    waveshaper: Waveshaper,
    waveshaper_enabled: bool,
    feedback_waveshaper: FeedbackWaveshaper,
    feedback_waveshaper_enabled: bool,
    limiter: SoftLimiter,
    /// Smoothed dry/wet switch around the existing stateless limiter DSP.
    limiter_mix: SmoothedParam,
    /// Smoothed threshold written into `limiter` once per rendered frame.
    limiter_threshold: SmoothedParam,

    /// Order in which the reorderable effects are applied. Stores `EFFECT_*`
    /// IDs (excluding `EFFECT_LIMITER`, which is pinned at the end of the chain).
    effect_order: [u32; REORDERABLE_EFFECT_COUNT as usize],

    // Engine state
    sample_rate: f32,
    bpm: f32,
    swing: f32,
    current_time: f64,
    /// Smoothed gain applied to the complete instrument sum before global effects.
    master_gain: SmoothedParam,
    /// Smoothed opt-in topology switch. Zero is the historical output order;
    /// one places metronome and gain before the optional limiter.
    final_output_mix: SmoothedParam,
    /// Linear gain for the opt-in final output stage.
    final_output_gain: SmoothedParam,
    /// Read-and-reset peak of frames emitted to the host.
    final_output_peak: AtomicU32,
    /// Each LFO's latest output (f32 bits), published after every rendered
    /// buffer so hosts can read it without racing `render`.
    lfo_values: [AtomicU32; LFO_COUNT],
    /// Read-and-reset count of frames whose selected pre-limiter path exceeded
    /// full scale on either channel.
    final_output_overload_frames: AtomicU64,
    /// Lock-free min/max bins of the post-limiter output, readable from any
    /// thread via `gooey_engine_read_output_scope`.
    output_scope: OutputScopeBuffer,
    /// Render-thread accumulator for the scope bin currently being filled.
    output_scope_capture: OutputScopeCapture,

    // LFO pool (8 LFOs with multi-target routing)
    lfos: [Lfo; LFO_COUNT],
    lfo_enabled: [bool; LFO_COUNT],
    lfo_routes: [Vec<LfoRoute>; LFO_COUNT],
    lfo_next_route_id: [u32; LFO_COUNT],

    // Pending MIDI events from the most recent render pass (pre-allocated, no audio-thread alloc)
    pending_midi_events: Vec<GooeyMidiEvent>,

    // When false, sequencers still advance position but don't trigger instruments or emit MIDI events.
    // Used to let host MIDI input drive instruments instead of the internal sequencer.
    // Atomic so the host thread (FFI setter) and audio thread (render read) don't race;
    // mirrors the `instrument_muted` thread-safety pattern.
    sequencer_triggers_enabled: AtomicBool,

    // Polyphonic synthesizer for chord playback
    poly_synth: PolySynth,
    // Each engine owns editable copies of the five factory sounds. Chord
    // retriggers load these copies, so host edits are never replaced by a
    // freshly constructed factory config.
    poly_presets: [PolySynthConfig; POLY_PRESET_COUNT as usize],
    poly_current_preset: u32,
    /// Host-side projected preset bank and coalesced render-boundary handoff.
    poly_control: PolySynthControl,
    poly_pending: PolySynthPending,

    // Independent monophonic-control synth for chord-aware live melody.
    melody: MelodyVoice,

    // Host-registered melodic parts, each with its own transport-locked loop.
    note_synths: [Option<NoteSynth>; NOTE_SYNTH_MAX as usize],

    // Mono granular instrument (sample buffer loaded by the host)
    granulator: Granulator,

    // Multi-channel stereo loop mixer (4 channels, per-channel effects). Summed
    // into the master bus before the global effects chain. The `gooey_engine_loop_*`
    // FFI functions expose control over this.
    mixer: Mixer,
    /// Separately shared control endpoint. Loop/clip FFI calls only touch this
    /// object; realtime rendering owns and mutates `mixer`.
    mixer_control: MixerControl,

    // Host-defined mixer graph: named submix tracks, each with a strip
    // (gain / balance / mute-solo / peak) and its own effect rack. Sources
    // (drum kit, bass, poly, granulator, loop mixer) route into tracks, which
    // sum to the master bus. Controlled via `gooey_engine_mixer_*` and
    // `gooey_engine_track_effect_*`.
    graph: MixerGraph,

    // When true, an external source (e.g. Ableton Link) owns the tempo.
    // The host should check this flag to decide whether local BPM changes
    // should be applied directly or routed through the external sync source.
    link_enabled: AtomicBool,

    // Error state (set after a panic in render, checked on every render call)
    error_occurred: AtomicBool,
    error_message: Option<CString>,
    error_callback: Option<extern "C" fn(*mut c_void, *const c_char)>,
    error_callback_context: *mut c_void,

    // Host-clock state for scheduled (Link-synced) sequencer start.
    // `host_clock_anchor` is set by `gooey_engine_set_render_host_time` once
    // per buffer in the audio callback. `pending_arm_host_time` is staged by
    // `gooey_engine_sequencer_start_at_host_time` and resolved at the top of
    // each render call against `host_clock_anchor`.
    host_clock_anchor: Option<HostClockAnchor>,
    pending_arm_host_time: Option<PendingArm>,

    // Live performance clip recorder/player (Stage 1: chord pad events).
    performance: PerformanceRecorder,
    chord_control: ChordControl,
    chord_control_scratch: ChordControlScratch,
    chord_retired: Vec<std::sync::Arc<ChordLoopSnapshot>>,
    controlled_chord: Option<ControlledChord>,
    /// A live pad strike is waiting for its recorded clip event to take over.
    pending_live_chord_handoff: bool,
    // Config-time registered sample-pad instruments. Empty entries are not graph sources.
    samplers: [Option<SamplerRack>; SAMPLER_RACK_MAX as usize],
    /// Control-side sampler replacement endpoint. Producers never mutate
    /// `samplers`; the render thread commits this queue at buffer boundaries.
    sampler_control: SamplerControl,
    sampler_command_scratch: std::collections::VecDeque<SamplerCommand>,
    sampler_retired: Vec<SamplerBuffer>,
    /// Config-time registered multi-sample instruments (pianos). Empty entries
    /// are not graph sources.
    pianos: [Option<MultiSampleInstrument>; MULTISAMPLE_INSTRUMENT_COUNT],
    /// Zones staged by the control thread, one builder per instrument, until
    /// `gooey_engine_piano_zone_commit` turns them into a map.
    piano_builders: [Option<SampleMap>; MULTISAMPLE_INSTRUMENT_COUNT],
    /// Control-side map replacement endpoint. Producers never mutate `pianos`;
    /// the render thread commits this queue at buffer boundaries.
    piano_control: MultiSampleControl,
    piano_command_scratch: std::collections::VecDeque<MultiSampleCommand>,
    piano_retired: Vec<std::sync::Arc<SampleMap>>,

    // Optional monitor click, disabled by default. Summed after the limiter so
    // it never feeds an effect, is never scaled by the master fader, and is
    // never captured by track metering. See `src/metronome.rs`.
    metronome: Metronome,
    // True only while `bounce_to_buffer` drives `render` offline. The metronome
    // consults it so a monitoring aid can never land in an exported file.
    offline_bounce: bool,

    // Macros (one 0-1 control driving many parameters), motions (one-shot
    // automation of a macro), and macro LFOs (continuous cycling of a macro).
    // Hosts edit through `automation_control`; the render thread owns
    // `macros`, `motions`, and `macro_lfos` and applies queued commands at
    // buffer boundaries. See `src/automation/`.
    automation_control: AutomationControl,
    automation_scratch: std::collections::VecDeque<AutomationCommand>,
    macros: MacroBank,
    motions: MotionRunner,
    macro_lfos: MacroLfoRunner,
    /// Frames rendered since the last control-rate automation tick.
    automation_frames: u32,
    /// Host-side snapshot taken by `gooey_engine_macro_capture_begin`;
    /// `None` when no capture is in progress.
    macro_capture: Option<Vec<(ParamTarget, f32)>>,
}

#[derive(Clone, Copy)]
struct ControlledChord {
    target: u32,
    target_id: u32,
    notes: [u8; 6],
    note_count: u8,
    loop_owned: bool,
    trigger_beat: f64,
}

/// Host-clock reference for the next render buffer. The audio callback sets
/// this just before calling `gooey_engine_render` so the engine can convert
/// absolute host times into per-buffer sample offsets.
#[derive(Clone, Copy, Debug)]
struct HostClockAnchor {
    /// Host time (e.g. mach_absolute_time) of sample 0 of the buffer.
    host_time_first_sample: u64,
    /// Host-clock ticks per audio sample (host_ticks_per_second / sample_rate).
    host_ticks_per_sample: f64,
}

/// A pending scheduled start. Resolved at render time using the current
/// `HostClockAnchor`; if the buffer ends before the start time, the arm
/// stays staged for the next render.
#[derive(Clone, Copy, Debug)]
struct PendingArm {
    /// Absolute host time at which the sequencer should start.
    start_host_time: u64,
    /// Cursor position (in quarter notes) at the moment the arm fires.
    beat_position: f64,
}

/// Outcome of resolving `pending_arm_host_time` against `host_clock_anchor`
/// at the start of a render call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArmResolution {
    /// No arm pending — render normally.
    NotPending,
    /// Arm fires at this sample offset within the buffer (0-based).
    FiresAt(u32),
    /// Arm fires later than this buffer — emit silence for the whole buffer
    /// and leave the arm staged for the next render.
    SilentBuffer,
}

#[inline]
fn blend_stereo(a: StereoFrame, b: StereoFrame, mix: f32) -> StereoFrame {
    if mix <= 0.0 {
        return a;
    }
    if mix >= 1.0 {
        return b;
    }
    StereoFrame {
        l: a.l + (b.l - a.l) * mix,
        r: a.r + (b.r - a.r) * mix,
    }
}

/// Crossfade around the existing limiter. Keeping exact zero/one branches
/// preserves the old transfer function in settled states and avoids running
/// unnecessary nonlinear work while bypassed.
#[inline]
fn apply_limiter_mix(limiter: &SoftLimiter, input: StereoFrame, mix: f32) -> StereoFrame {
    if mix <= 0.0 {
        input
    } else if mix >= 1.0 {
        limiter.process_stereo(input)
    } else {
        blend_stereo(input, limiter.process_stereo(input), mix)
    }
}

impl GooeyEngine {
    #[inline]
    fn record_final_output_telemetry(&self, pre_limiter: StereoFrame, output: StereoFrame) {
        if pre_limiter.l.abs() > 1.0 || pre_limiter.r.abs() > 1.0 {
            self.final_output_overload_frames
                .fetch_add(1, Ordering::Relaxed);
        }

        let peak = output.l.abs().max(output.r.abs());
        if !peak.is_finite() {
            return;
        }
        let peak_bits = peak.to_bits();
        let mut current = self.final_output_peak.load(Ordering::Relaxed);
        while peak_bits > current {
            match self.final_output_peak.compare_exchange_weak(
                current,
                peak_bits,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(observed) => current = observed,
            }
        }
    }

    /// Feed one emitted frame to the output scope. Offline bounce renders
    /// faster than real time, so it is kept out of the live display.
    #[inline]
    fn capture_output_scope(&mut self, output: StereoFrame) {
        if !self.offline_bounce {
            self.output_scope_capture
                .push_stereo(&self.output_scope, output.l, output.r);
        }
    }

    fn new(sample_rate: f32) -> Self {
        let bpm = 120.0;

        // Drum kit: four voices (kick, snare, hihat, tom), each with its own
        // 16-step sequencer, blender, and mixer strip.
        let kit = DrumKit {
            voices: [
                VoiceStrip::new(
                    ChannelInstrument::Kick(KickDrum::new(sample_rate)),
                    Sequencer::with_pattern(bpm, sample_rate, vec![false; 16], "kick"),
                    INSTRUMENT_KICK,
                    sample_rate,
                ),
                VoiceStrip::new(
                    ChannelInstrument::Snare(SnareDrum::new(sample_rate)),
                    Sequencer::with_pattern(bpm, sample_rate, vec![false; 16], "snare"),
                    INSTRUMENT_SNARE,
                    sample_rate,
                ),
                VoiceStrip::new(
                    ChannelInstrument::HiHat(HiHat2::new(sample_rate)),
                    Sequencer::with_pattern(bpm, sample_rate, vec![false; 16], "hihat"),
                    INSTRUMENT_HIHAT,
                    sample_rate,
                ),
                VoiceStrip::new(
                    ChannelInstrument::Tom(Tom2::new(sample_rate)),
                    Sequencer::with_pattern(bpm, sample_rate, vec![false; 16], "tom"),
                    INSTRUMENT_TOM,
                    sample_rate,
                ),
            ],
        };

        // Bass voice — routed as its own source (legacy instrument index 4).
        let bass = VoiceStrip::new(
            ChannelInstrument::Bass(BassSynth::new(sample_rate)),
            Sequencer::with_pattern(bpm, sample_rate, vec![false; 16], "bass"),
            INSTRUMENT_BASS,
            sample_rate,
        );

        // Create delay with default settings (quarter note timing, no feedback, no mix, filter open)
        let delay = DelayEffect::new(sample_rate, DelayTiming::Quarter, bpm, 0.0, 0.0, 20000.0);

        // Create lowpass filter with default settings (fully open, no resonance)
        let lowpass_filter = LowpassFilterEffect::new(sample_rate, 20000.0, 0.0);

        // Create tilt filter with default settings (center = passthrough)
        let tilt_filter = TiltFilterEffect::new(sample_rate);

        // Create saturation with default light warmth settings
        let saturation = TubeSaturation::new(sample_rate, 0.3, 0.4, 0.5);

        // Create compressor with drum-friendly defaults
        // threshold: -12 dB, ratio: 4:1, attack: 5ms, release: 100ms, mix: 0.5
        let compressor = TubeCompressor::new(sample_rate, -12.0, 4.0, 5.0, 100.0, 0.5);

        // Create spring reverb with default settings (decay: 0.5, mix: 0.0 = dry, damping: 0.5)
        let reverb = SpringReverbEffect::new(sample_rate, 0.5, 0.0, 0.5);

        // Create plate reverb with default settings (decay: 0.5, mix: 0.0 = dry, damping: 0.5)
        let plate_reverb = PlateReverbEffect::new(sample_rate, 0.5, 0.0, 0.5);

        // Create waveshaper with default bypass settings (drive: 1.0, mix: 0.0)
        let waveshaper = Waveshaper::new(1.0, 0.0);

        // Create feedback waveshaper with default bypass settings
        let feedback_waveshaper = FeedbackWaveshaper::new(sample_rate, 1.0, 0.0, 2000.0, 0.0);

        // Create LFO pool (8 LFOs, all disabled by default with quarter note timing)
        let lfos = std::array::from_fn(|index| {
            let mut lfo = Lfo::with_sample_rate(sample_rate);
            lfo.set_random_seed(0x9E37_79B9 ^ (index as u32 + 1).wrapping_mul(0x85EB_CA6B));
            lfo
        });
        let lfo_routes: [Vec<LfoRoute>; LFO_COUNT] =
            std::array::from_fn(|_| Vec::with_capacity(16));
        let mixer = Mixer::new(sample_rate);
        let mixer_control = mixer.control();
        let sampler_control = SamplerControl::new();
        let piano_control = MultiSampleControl::new();
        let poly_presets = factory_poly_presets();
        let poly_control = PolySynthControl::new(poly_presets, POLY_PRESET_DEFAULT);
        let chord_control = ChordControl::new();

        Self {
            track_tape: None,
            live_control: None,
            kit,
            bass,
            delay,
            delay_enabled: false,
            lowpass_filter,
            lowpass_filter_enabled: false,
            tilt_filter,
            tilt_filter_enabled: false,
            saturation,
            saturation_enabled: false,
            compressor,
            compressor_enabled: false,
            compressor_sidechain: COMPRESSOR_SIDECHAIN_NONE,
            reverb,
            reverb_enabled: false,
            plate_reverb,
            plate_reverb_enabled: false,
            waveshaper,
            waveshaper_enabled: false,
            feedback_waveshaper,
            feedback_waveshaper_enabled: false,
            limiter: SoftLimiter::new(1.0),
            limiter_mix: SmoothedParam::new(0.0, 0.0, 1.0, sample_rate, 15.0),
            limiter_threshold: SmoothedParam::new(1.0, 0.001, 1.0, sample_rate, 15.0),
            effect_order: DEFAULT_EFFECT_ORDER,
            sample_rate,
            bpm,
            swing: 0.5,
            current_time: 0.0,
            // Match the native Engine's default summing headroom.
            master_gain: SmoothedParam::new(DEFAULT_MASTER_GAIN, 0.0, 2.0, sample_rate, 30.0),
            final_output_mix: SmoothedParam::new(0.0, 0.0, 1.0, sample_rate, 15.0),
            final_output_gain: SmoothedParam::new(1.0, 0.0, 4.0, sample_rate, 15.0),
            final_output_peak: AtomicU32::new(0.0_f32.to_bits()),
            lfo_values: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            final_output_overload_frames: AtomicU64::new(0),
            output_scope: OutputScopeBuffer::new(),
            output_scope_capture: OutputScopeCapture::new(sample_rate),
            // LFO pool
            lfos,
            lfo_enabled: [false; LFO_COUNT],
            lfo_routes,
            lfo_next_route_id: [0; LFO_COUNT],
            // MIDI event buffer (pre-allocated for audio thread safety)
            pending_midi_events: Vec::with_capacity(MIDI_EVENT_CAPACITY),
            // Sequencer triggers enabled by default (internal sequencer drives instruments)
            sequencer_triggers_enabled: AtomicBool::new(true),
            // Polyphonic synthesizer for chord playback
            poly_synth: PolySynth::new(sample_rate),
            poly_presets,
            poly_current_preset: POLY_PRESET_DEFAULT,
            poly_control,
            poly_pending: PolySynthPending::default(),
            melody: MelodyVoice::new(sample_rate),
            note_synths: std::array::from_fn(|_| None),
            // Granulator with a silent placeholder buffer until the host loads samples.
            // The placeholder uses a hardcoded sample rate so this constructor cannot
            // fail on a non-finite or non-positive `sample_rate` argument — `gooey_engine_new`
            // is an `extern "C"` entry point and must never panic on user input.
            granulator: Granulator::new(
                sample_rate,
                SampleBuffer::from_mono(vec![0.0_f32], 44_100.0)
                    .unwrap_or_else(|_| unreachable!("constant placeholder buffer is valid")),
            ),
            // Multi-channel stereo loop mixer (empty until the host loads loops).
            mixer,
            mixer_control,
            // Host-defined mixer graph, seeded with the default 4-track layout
            // (Drums / Bass / Synth / Loops). Bit-identical to the flat mix until
            // the host adjusts a track strip, rack, or routing.
            graph: MixerGraph::with_default_layout(sample_rate, bpm),
            // External sync (e.g. Ableton Link)
            link_enabled: AtomicBool::new(false),
            // Error state
            error_occurred: AtomicBool::new(false),
            error_message: None,
            error_callback: None,
            error_callback_context: std::ptr::null_mut(),
            // Scheduled-start state (used for Ableton Link Sync Start/Stop)
            host_clock_anchor: None,
            pending_arm_host_time: None,
            // Chord performance clip (disarmed by default)
            performance: PerformanceRecorder::new(),
            chord_control,
            chord_control_scratch: ChordControlScratch::default(),
            chord_retired: Vec::with_capacity(32),
            controlled_chord: None,
            pending_live_chord_handoff: false,
            samplers: std::array::from_fn(|_| None),
            sampler_control,
            sampler_command_scratch: std::collections::VecDeque::with_capacity(16),
            sampler_retired: Vec::with_capacity(1024),
            pianos: std::array::from_fn(|_| None),
            piano_builders: std::array::from_fn(|_| None),
            piano_control,
            piano_command_scratch: std::collections::VecDeque::with_capacity(
                MULTISAMPLE_INSTRUMENT_COUNT,
            ),
            piano_retired: Vec::with_capacity(MULTISAMPLE_INSTRUMENT_COUNT * 4),
            // Monitor click, off until the host asks for it.
            metronome: Metronome::new(sample_rate, bpm),
            offline_bounce: false,
            automation_control: AutomationControl::new(),
            automation_scratch: std::collections::VecDeque::with_capacity(
                AUTOMATION_QUEUE_CAPACITY,
            ),
            macros: MacroBank::new(),
            motions: MotionRunner::new(),
            macro_lfos: MacroLfoRunner::new(),
            automation_frames: 0,
            macro_capture: None,
        }
    }

    /// Install any control-thread-staged maps. Called once per render buffer,
    /// before any audio is generated, so a map never changes mid-buffer.
    fn apply_piano_control_commands(&mut self) {
        let control = self.piano_control.clone();
        control.reclaim_from_audio(&mut self.piano_retired);
        control.drain_into(&mut self.piano_command_scratch);
        while let Some(command) = self.piano_command_scratch.pop_front() {
            match command {
                MultiSampleCommand::SetMap { instrument, map } => {
                    match self.pianos.get_mut(instrument).and_then(Option::as_mut) {
                        Some(piano) => {
                            // Retire the outgoing map instead of dropping it
                            // here: freeing a large map on the audio thread
                            // would block the callback.
                            self.piano_retired.push(std::sync::Arc::clone(piano.map()));
                            let zones = map.zone_count();
                            piano.set_map(map);
                            control.publish_zone_count(instrument, zones);
                            control.mark_committed(instrument);
                        }
                        None => self.piano_retired.push(map),
                    }
                }
            }
        }
        control.reclaim_from_audio(&mut self.piano_retired);
    }

    fn apply_poly_control_commands(&mut self) {
        self.poly_control.drain_into(&mut self.poly_pending);
        for (index, pending) in self.poly_pending.presets.iter_mut().enumerate() {
            if let Some(config) = pending.take() {
                self.poly_presets[index] = config;
                if self.poly_current_preset == index as u32 {
                    self.poly_synth.set_config(config);
                }
            }
        }
        if let Some(preset) = self.poly_pending.active_preset.take() {
            let _ = self.apply_live_poly_preset(preset);
        }
    }

    fn apply_chord_control_commands(&mut self) -> bool {
        let control = self.chord_control.clone();
        let _ = control.reclaim_from_audio(&mut self.chord_retired);
        control.drain_into(&mut self.chord_control_scratch);
        let mut installed_replace = false;

        if self.chord_retired.capacity() - self.chord_retired.len() >= 2 {
            if let Some(edit) = self.chord_control_scratch.edit.take() {
                let is_replace = matches!(&edit, crate::performance::ChordClipEdit::Replace(_));
                if let Some(generation) = self.performance.apply_clip_edit(
                    edit,
                    self.mixer.transport_running(),
                    &mut self.chord_retired,
                ) {
                    self.release_loop_owned_chord();
                    control.mark_applied(generation);
                    installed_replace = is_replace;
                }
            }
        }

        while let Some(action) = self.chord_control_scratch.actions.pop_front() {
            match action {
                ChordCommandAction::Trigger(event) => {
                    self.trigger_controlled_chord(event, false);
                }
                ChordCommandAction::ReleaseAll => self.release_controlled_chord(),
            }
        }
        if installed_replace {
            self.arm_live_chord_handoff();
        }
        let _ = control.reclaim_from_audio(&mut self.chord_retired);
        installed_replace
    }

    fn apply_sampler_control_commands(&mut self) {
        let control = self.sampler_control.clone();
        control.reclaim_from_audio(&mut self.sampler_retired);
        control.drain_into(&mut self.sampler_command_scratch);
        while let Some(command) = self.sampler_command_scratch.pop_front() {
            match command {
                SamplerCommand::Replace { rack, slot, buffer } => {
                    let committed = if let Some(sampler) =
                        self.samplers.get_mut(rack).and_then(Option::as_mut)
                    {
                        sampler.replace_buffer_retained(slot, buffer, &mut self.sampler_retired)
                    } else {
                        self.sampler_retired.push(buffer);
                        false
                    };
                    if committed {
                        control.mark_committed(rack, slot);
                    }
                }
            }
        }
        control.reclaim_from_audio(&mut self.sampler_retired);
    }

    /// Apply every command that was fully published before this render
    /// boundary. Queue capacity is the hard work bound, so an accepted drum
    /// snapshot always lands atomically at the next boundary.
    fn apply_live_control_commands(&mut self) {
        let Some(shared) = self.live_control.as_ref().cloned() else {
            return;
        };
        for _ in 0..LIVE_QUEUE_CAPACITY {
            let Some(command) = shared.pop_command() else {
                break;
            };
            let generation = command.generation();
            match command {
                LiveCommand::MasterOrder { order, .. } => {
                    self.effect_order = order;
                    self.reset_effect_states();
                }
                LiveCommand::Edit {
                    op, a, b, c, x, y, ..
                } => unsafe {
                    let e = self as *mut GooeyEngine;
                    match op {
                        0 => gooey_engine_mixer_set_track_pan(e, a, x),
                        1 => gooey_engine_mixer_set_track_mute(e, a, x > 0.),
                        2 => gooey_engine_mixer_set_track_solo(e, a, x > 0.),
                        3 => gooey_engine_set_master_gain(e, x),
                        4 => gooey_engine_set_global_effect_enabled(e, a, x > 0.),
                        5 => gooey_engine_set_global_effect_param(e, a, b, x),
                        6 => {
                            gooey_engine_sequencer_set_instrument_step_with_velocity(
                                e,
                                a,
                                b,
                                x > 0.,
                                y,
                            );
                        }
                        7 => gooey_engine_sequencer_set_instrument_step_blend(e, a, b, x, y),
                        8 => gooey_engine_sequencer_clear_instrument_step_blend(e, a, b),
                        9 => {
                            gooey_engine_blend_enable(e, a);
                            gooey_engine_blend_set_position(e, a, x, y);
                        }
                        10 => gooey_engine_set_instrument_gain(e, a, x),
                        11 => gooey_engine_set_instrument_mute(e, a, x > 0.),
                        12 => gooey_engine_set_instrument_solo(e, a, x > 0.),
                        13 => gooey_engine_set_channel_tuning(e, a, x),
                        14 => {
                            if x < 0. {
                                gooey_engine_clear_channel_param_lock(e, a, b);
                            } else {
                                gooey_engine_set_channel_param_lock(e, a, b, x);
                            }
                        }
                        15 => {
                            gooey_engine_clear_channel_param_locks(e, a);
                        }
                        17 => gooey_engine_set_lfo_enabled(e, a, x > 0.),
                        18 => gooey_engine_set_lfo_timing(e, a, b),
                        19 => gooey_engine_set_lfo_amount(e, a, x),
                        20 => gooey_engine_set_lfo_offset(e, a, x),
                        21 => {
                            gooey_engine_clear_lfo_routes(e, a);
                            gooey_engine_add_lfo_route(e, a, b, c, x);
                        }
                        22 => {
                            self.bpm = x;
                            for seq in self.sequencers_iter_mut() {
                                seq.set_bpm(x);
                            }
                            for rack in self.samplers.iter_mut().flatten() {
                                rack.sequencer_mut().set_bpm(x);
                            }
                            self.delay.set_bpm(x);
                            for lfo in &mut self.lfos {
                                lfo.set_bpm(x);
                            }
                            self.mixer.set_bpm(x);
                            self.metronome.set_bpm(x);
                            self.graph.set_bpm(x);
                        }
                        23 => gooey_engine_set_swing(e, x),
                        24 => {
                            self.pending_arm_host_time = None;
                            // Step sequencers can only start on a sixteenth.
                            let beat = (f64::from(x.max(0.)) * 4.).round() / 4.;
                            for seq in self.sequencers_iter_mut() {
                                seq.reset();
                                if beat > 0. {
                                    seq.set_beat_position(beat);
                                }
                                seq.start();
                            }
                            for rack in self.samplers.iter_mut().flatten() {
                                rack.transport_reset();
                            }
                            self.mixer.transport_reset();
                            if beat > 0. {
                                self.mixer.transport_seek(beat);
                            }
                            self.mixer.transport_start();
                        }
                        25 => {
                            self.pending_arm_host_time = None;
                            for seq in self.sequencers_iter_mut() {
                                seq.stop();
                            }
                            for rack in self.samplers.iter_mut().flatten() {
                                rack.transport_stop();
                            }
                            self.mixer.transport_stop();
                        }
                        26 => gooey_engine_set_sequencer_triggers_enabled(e, x > 0.),
                        27 => {
                            if c == 128 {
                                gooey_engine_sequencer_clear_instrument_step_note(e, a, b);
                            } else {
                                gooey_engine_sequencer_set_instrument_step_note(e, a, b, c as u8);
                            };
                            gooey_engine_sequencer_set_instrument_step(e, a, b, c != 128);
                        }
                        29 => gooey_engine_set_metronome_enabled(e, x > 0.),
                        30 => {
                            gooey_engine_piano_set_param(e, a, b, x);
                        }
                        31 => {
                            gooey_engine_piano_set_velocity_mode(e, a, x);
                        }
                        32 => {
                            gooey_engine_chord_loop_set_piano_velocity(e, x);
                        }
                        33 => gooey_engine_load_bass_preset(e, a),
                        _ => {}
                    }
                },
                LiveCommand::SynthLoop { synth, pattern, .. } => {
                    let old = match self.note_synths.get_mut(synth).and_then(Option::as_mut) {
                        Some(synth) => synth.swap_loop(pattern),
                        None => pattern,
                    };
                    shared.retire_note_loop(old);
                }
                LiveCommand::SynthNote { synth, gesture, .. } => {
                    let time = self.current_time;
                    if let Some(synth) = self.note_synths.get_mut(synth).and_then(Option::as_mut) {
                        match gesture {
                            SynthGesture::On { note, velocity } => {
                                synth.note_on(note, velocity, time)
                            }
                            SynthGesture::Off { note } => synth.note_off(note),
                            SynthGesture::ReleaseAll => synth.release_all(),
                        }
                    }
                }
                LiveCommand::SynthConfig { synth, config, .. } => {
                    if let Some(synth) = self.note_synths.get_mut(synth).and_then(Option::as_mut) {
                        synth.set_config(config);
                    }
                }
                LiveCommand::SynthParam {
                    synth,
                    param,
                    value,
                    ..
                } => {
                    if let Some(synth) = self.note_synths.get_mut(synth).and_then(Option::as_mut) {
                        let _ = synth.set_param(param, value);
                    }
                }
                LiveCommand::ReplaceVoice {
                    channel,
                    mut prepared,
                    ..
                } => {
                    if let Some(voice) = self.voice_mut(channel) {
                        let tuning = voice.instrument.tuning_target();
                        prepared.0.set_tuning(tuning);
                        std::mem::swap(&mut voice.instrument, &mut prepared.0);
                        std::mem::swap(&mut voice.blender, &mut prepared.1);
                        let kind = voice.instrument.instrument_type();
                        voice.blend_corner_presets =
                            ChannelBlender::default_corner_preset_ids(kind);
                        voice.param_locks = [None; CHANNEL_PARAM_LOCK_CAPACITY];
                        voice.saved_global_freq = None;
                        voice.blend_enabled = kind <= INSTRUMENT_TOM;
                        voice.restore_blend();
                    }
                    shared.retire_voice(prepared);
                }
                LiveCommand::SetTrackGain { track, gain, .. } => {
                    self.graph.set_track_gain(track, gain);
                }
                LiveCommand::SetSourceTrim { source, trim, .. } => {
                    self.graph.set_source_trim(source, trim);
                }
                LiveCommand::ReplaceDrumPattern { lanes, .. } => {
                    for (voice, lane) in self.kit.voices.iter_mut().zip(lanes) {
                        let pattern = lane.map(|step| (step.enabled, step.velocity));
                        let replaced = voice.sequencer.replace_live_drum_pattern(&pattern);
                        debug_assert!(replaced);
                    }
                }
                LiveCommand::ReplaceTrackRack { track, rack, .. } => {
                    // Layout mutation after control attachment is forbidden, so
                    // validation on the producer guarantees this succeeds.
                    assert!(self.graph.replace_rack(track, rack));
                }
                LiveCommand::SetTrackEffectParam {
                    track,
                    slot,
                    param,
                    value,
                    ..
                } => self.graph.effect_set_param(track, slot, param, value),
            }
            shared.mark_applied(generation);
        }
        for channel in 0..4 {
            for param in 0..32 {
                let value =
                    unsafe { gooey_engine_get_channel_param(self, channel as u32, param as u32) };
                shared.publish_param(channel, param, value);
            }
        }
    }

    fn retire_live_control_racks(&mut self) {
        let Some(shared) = self.live_control.as_ref().cloned() else {
            return;
        };
        self.graph
            .retire_completed_racks(|track, rack| shared.retire_rack(track, rack));
    }

    /// Resolve any `pending_arm_host_time` against the current
    /// `host_clock_anchor` for a buffer of `frames` samples. Called once at
    /// the top of `render`; the result drives whether (and at which sample
    /// offset within this buffer) the arm fires.
    fn resolve_pending_arm(&self, frames: usize) -> ArmResolution {
        let pending = match self.pending_arm_host_time {
            Some(p) => p,
            None => return ArmResolution::NotPending,
        };

        let anchor = match self.host_clock_anchor {
            Some(a) if a.host_ticks_per_sample > 0.0 => a,
            // No host-clock reference — fail-safe to immediate fire so
            // callers that arm but forget to set the host clock get a
            // working sequencer rather than silence forever.
            _ => return ArmResolution::FiresAt(0),
        };

        // Use i128 to safely express the (signed) delta between two u64
        // host times when the start time may be earlier than the anchor.
        let delta_ticks = pending.start_host_time as i128 - anchor.host_time_first_sample as i128;
        if delta_ticks <= 0 {
            return ArmResolution::FiresAt(0);
        }

        let samples_until = (delta_ticks as f64 / anchor.host_ticks_per_sample).ceil();
        if !samples_until.is_finite() || samples_until <= 0.0 {
            return ArmResolution::FiresAt(0);
        }

        let samples_until = samples_until as u64;
        if (samples_until as usize) < frames {
            ArmResolution::FiresAt(samples_until as u32)
        } else {
            ArmResolution::SilentBuffer
        }
    }

    /// Push a MIDI event without growing the buffer. Drops the event if at capacity.
    #[inline]
    fn push_midi_event(&mut self, instrument_index: u32, velocity: f32, sample_offset: u32) {
        if self.pending_midi_events.len() < MIDI_EVENT_CAPACITY {
            self.pending_midi_events.push(GooeyMidiEvent {
                instrument_index,
                velocity,
                sample_offset,
            });
        }
    }

    /// Render audio into an interleaved stereo `buffer` of `buffer.len() / 2`
    /// frames. Each frame occupies two consecutive slots: `[left, right]`. The
    /// signal path is mono, so left and right are currently identical (see the
    /// "stereo seam" near the end of the per-frame loop), but the engine writes
    /// two-channel output so hosts (and future stereo features) consume stereo.
    /// Borrow a voice by legacy instrument index: 0..=3 are the kit drum voices
    /// (kick, snare, hihat, tom), 4 is bass. Returns `None` for out-of-range.
    fn voice(&self, idx: usize) -> Option<&VoiceStrip> {
        match idx {
            i if i < KIT_VOICE_COUNT => self.kit.voices.get(i),
            i if i == KIT_VOICE_COUNT => Some(&self.bass),
            _ => None,
        }
    }

    /// Mutable counterpart to [`voice`](Self::voice).
    fn voice_mut(&mut self, idx: usize) -> Option<&mut VoiceStrip> {
        match idx {
            i if i < KIT_VOICE_COUNT => self.kit.voices.get_mut(i),
            i if i == KIT_VOICE_COUNT => Some(&mut self.bass),
            _ => None,
        }
    }

    /// Iterate all addressable voices in index order (kit drums then bass).
    fn voices_iter(&self) -> impl Iterator<Item = &VoiceStrip> {
        self.kit.voices.iter().chain(std::iter::once(&self.bass))
    }

    /// Mutable counterpart to [`voices_iter`](Self::voices_iter).
    fn voices_iter_mut(&mut self) -> impl Iterator<Item = &mut VoiceStrip> {
        self.kit
            .voices
            .iter_mut()
            .chain(std::iter::once(&mut self.bass))
    }

    fn render(&mut self, buffer: &mut [f32]) {
        // A zero-frame host call is not an audio render boundary. In
        // particular, it must not acknowledge live-control commands that have
        // never been observed by a real callback buffer.
        if buffer.is_empty() {
            return;
        }
        self.apply_live_control_commands();
        self.retire_live_control_racks();
        // Clear pending MIDI events from previous render pass
        self.pending_midi_events.clear();
        // Commands are applied at buffer boundaries, including buffers that
        // are temporarily silent while a host-time arm is pending.
        self.mixer.apply_control_commands();
        let beat = self.mixer.transport_beat();
        if let Some(tape) = &mut self.track_tape {
            tape.begin_buffer(beat);
        }
        self.apply_poly_control_commands();
        self.apply_sampler_control_commands();
        self.apply_piano_control_commands();
        let immediate_chord_install = self.apply_chord_control_commands();
        self.apply_automation_commands();

        // Number of stereo frames this buffer holds (two slots per frame).
        let frame_count = buffer.len() / 2;

        // Resolve any host-time-armed start against this buffer's host clock.
        // Possible outcomes:
        //   `Some(0)`  → arm fires on sample 0 of this buffer.
        //   `Some(N)`  → samples 0..N produce silence; arm fires on sample N.
        //   `None`     → no arm pending OR arm fires later than this buffer.
        // When the arm fires later than this buffer, we zero the whole
        // buffer below and leave `pending_arm_host_time` staged so the next
        // render re-evaluates against its own host time.
        let arm_state = self.resolve_pending_arm(frame_count);
        let mut arm_fires_at: Option<u32> = match arm_state {
            ArmResolution::FiresAt(n) => Some(n),
            ArmResolution::SilentBuffer => {
                // Whole buffer is silent — pre-fire countdown spans this entire buffer.
                // Drain any pending manual triggers so they don't latch and fire
                // late once the arm resolves; the trigger API contract is "fires
                // on the next render call", and this render produced silence.
                for voice in self.voices_iter() {
                    voice.trigger_pending.store(false, Ordering::Release);
                }
                for sample in buffer.iter_mut() {
                    *sample = 0.0;
                }
                // The silence is still live output, so the scope keeps scrolling.
                for _ in 0..frame_count {
                    self.capture_output_scope(StereoFrame::default());
                }
                return;
            }
            ArmResolution::NotPending => None,
        };

        // Check for pending manual triggers with velocity (all channels)
        // Manual triggers fire at sample_offset 0 (start of buffer)
        for ch in 0..NUM_INSTRUMENTS {
            let fired = self.voice(ch).and_then(|v| {
                if v.trigger_pending.swap(false, Ordering::Acquire) {
                    Some(f32::from_bits(v.trigger_velocity.load(Ordering::Acquire)))
                } else {
                    None
                }
            });
            if let Some(velocity) = fired {
                self.push_midi_event(ch as u32, velocity, 0);
                let time = self.current_time;
                if let Some(voice) = self.voice_mut(ch) {
                    voice.instrument.trigger_with_velocity(time, velocity);
                }
            }
        }

        let sample_period = 1.0 / self.sample_rate as f64;

        // Update mute/solo gain targets (check once per buffer for efficiency)
        let any_soloed = self.voices_iter().any(|v| v.soloed.load(Ordering::Relaxed));
        for voice in self.voices_iter_mut() {
            let target = Self::calculate_instrument_gain(
                voice.muted.load(Ordering::Relaxed),
                voice.soloed.load(Ordering::Relaxed),
                any_soloed,
            );
            voice.mute_gain.set_target(target);
        }
        // Recompute per-track mute/solo targets (scoped across tracks) once per buffer.
        self.graph.update_mute_solo_targets();

        let mut sample_offset: u32 = 0;
        for frame in buffer.chunks_mut(2) {
            // Pre-fire portion of an armed start: emit silence and skip all
            // per-sample work (no sequencer ticks, no instrument ticks, no
            // LFO ticks, no time advance) so the engine stays exactly where
            // it was at arm time.
            if let Some(fire_at) = arm_fires_at {
                if sample_offset < fire_at {
                    frame.fill(0.0);
                    self.capture_output_scope(StereoFrame::default());
                    sample_offset += 1;
                    continue;
                }
                // sample_offset == fire_at — arm fires this sample. Apply
                // the staged seek+start to all sequencers so they begin
                // running at the requested beat position. Clearing
                // arm_fires_at locally and pending_arm_host_time on the
                // engine ensures we only fire once per render.
                if let Some(pending) = self.pending_arm_host_time.take() {
                    for sequencer in self.sequencers_iter_mut() {
                        sequencer.set_beat_position(pending.beat_position);
                        sequencer.start();
                    }
                    self.mixer.transport_seek(pending.beat_position);
                    self.mixer.transport_start();
                }
                arm_fires_at = None;
            }

            // One transport read per frame, taken before `self.mixer.tick(..)`
            // below advances the beat. The sampler racks and the monitor click
            // must both see this same pre-tick value: reading the beat again
            // after the tick would place the click one sample later than a clip
            // launch scheduled at the same grid position.
            //
            // A rack start is owned by the render clock, not by the host UI
            // timer. Applying it before sequencer ticks makes step zero fire on
            // the same sample as a clip launch at this shared bar boundary.
            let transport_running = self.mixer.transport_running();
            let transport_beat = self.mixer.transport_beat();
            let transport_generation = self.mixer.transport_generation();
            if transport_running {
                for rack in self.samplers.iter_mut().flatten() {
                    rack.activate_start_if_due(transport_beat);
                }
            }

            // Tick ALL sequencers first to ensure sample-accurate synchronization
            let mut seq_triggers: [Option<(f32, Option<SequencerBlendSetting>, Option<u8>)>;
                NUM_INSTRUMENTS] = [None; NUM_INSTRUMENTS];
            for ch in 0..NUM_INSTRUMENTS {
                if let Some(voice) = self.voice_mut(ch) {
                    seq_triggers[ch] = voice
                        .sequencer
                        .tick_with_settings()
                        .map(|trigger| (trigger.velocity, trigger.blend, trigger.note));
                }
            }

            // Apply triggers with velocity after all sequencers have been ticked.
            if self.sequencer_triggers_enabled.load(Ordering::Relaxed) {
                let time = self.current_time;
                for ch in 0..NUM_INSTRUMENTS {
                    if let Some((velocity, blend, note)) = seq_triggers[ch] {
                        self.apply_sequencer_blend_setting(ch as u32, blend);
                        if let Some(voice) = self.voice_mut(ch) {
                            // Snap params only when a blend was actually applied,
                            // so we don't clobber in-flight UI/LFO smoothing.
                            if blend.is_some() || voice.blend_enabled {
                                voice.instrument.snap_params();
                            }
                            // Apply per-step MIDI note frequency override (sample-accurate).
                            // When a step has a note, save the global freq and override.
                            // When a step has no note, restore the saved global freq.
                            if let Some(midi_note) = note {
                                let instr_type = voice.instrument.instrument_type();
                                if let Some((freq_min, freq_max)) =
                                    Self::freq_range_for_instrument(instr_type)
                                {
                                    if voice.saved_global_freq.is_none() {
                                        voice.saved_global_freq = voice.instrument.get_freq_param();
                                    }
                                    let normalized = Self::midi_note_to_normalized_freq(
                                        midi_note, freq_min, freq_max,
                                    );
                                    voice.instrument.set_param(0, normalized);
                                    voice.instrument.snap_params();
                                }
                            } else if let Some(saved) = voice.saved_global_freq.take() {
                                voice.instrument.set_param(0, saved);
                                voice.instrument.snap_params();
                            }
                            voice.instrument.trigger_with_velocity(time, velocity);
                        }
                        self.push_midi_event(ch as u32, velocity, sample_offset);
                    }
                }
                // Sampler patterns share the transport, but their slot hits are
                // intentionally not performance-recorded.
                for rack in self.samplers.iter_mut().flatten() {
                    if let Some((slot, velocity)) = rack.tick_sequencer() {
                        rack.trigger(slot, velocity);
                    }
                }
            } else {
                // Keep sampler playheads aligned when internal triggering is disabled.
                for rack in self.samplers.iter_mut().flatten() {
                    let _ = rack.tick_sequencer();
                }
            }

            // Advance the performance clip from the mixer's monotonic pre-tick
            // transport. Playback is independent of UI polling and does not
            // re-enter the recorder.
            {
                let update = self.performance.update_clock_with_transport(
                    transport_beat,
                    transport_running,
                    transport_generation,
                    &mut self.chord_retired,
                );
                if let Some(generation) = update.installed_generation {
                    self.release_loop_owned_chord();
                    self.chord_control.mark_applied(generation);
                    self.arm_live_chord_handoff();
                }
                if let Some(action) = update.action {
                    self.apply_performance_action(
                        action,
                        update.installed_generation.is_some()
                            || (immediate_chord_install && sample_offset == 0),
                    );
                }
                let sampler_hits = self.performance.take_sampler_hits();
                for hit in sampler_hits {
                    if let Some(rack) = self
                        .samplers
                        .get_mut(hit.rack as usize)
                        .and_then(Option::as_mut)
                    {
                        rack.trigger(hit.slot as usize, hit.velocity);
                    }
                }
                self.performance.clear_pending_sampler_hits();
            }

            // Macros and motions run at control rate, before the LFOs so an
            // LFO routed to the same parameter still wins.
            self.automation_frames += 1;
            if self.automation_frames >= AUTOMATION_CONTROL_INTERVAL {
                self.tick_automation(transport_running, transport_beat);
            }

            // Process LFOs and apply modulation to routed parameters
            for lfo_idx in 0..LFO_COUNT {
                if self.lfo_enabled[lfo_idx] {
                    let lfo_value = self.lfos[lfo_idx].tick();
                    let route_count = self.lfo_routes[lfo_idx].len();

                    for route_idx in 0..route_count {
                        let channel = self.lfo_routes[lfo_idx][route_idx].instrument;
                        let param = self.lfo_routes[lfo_idx][route_idx].param;
                        let depth = self.lfo_routes[lfo_idx][route_idx].depth;
                        let modulation = lfo_value * depth;
                        self.apply_modulation_by_index(channel, param, modulation);
                    }
                }
            }

            // Generate audio from each channel with gains and mute/solo, then
            // spread it across the stereo field via the per-channel pan.
            // Stereo seam: each instrument's mono output is panned (equal-power,
            // default center) and summed here — BEFORE the effects chain — so
            // each effect can process true left/right. Effects are stereo-aware
            // (per-channel state); with every channel centered and no stereo
            // effect engaged the two channels stay identical.
            // Sum each voice into its source frame: kit voices (0..KIT_VOICE_COUNT)
            // form the DrumKit source, bass forms the Bass source. Per-voice gain,
            // mute/solo, pan, and peak metering are unchanged; only the routing
            // target differs. `channel_outs` still feeds the compressor sidechain.
            let mut channel_outs = [0.0_f32; NUM_INSTRUMENTS];
            let mut kit_frame = StereoFrame::default();
            let mut bass_frame = StereoFrame::default();
            let time = self.current_time;
            for (ch, voice) in self.voices_iter_mut().enumerate() {
                let ch_out = voice.instrument.tick(time)
                    * voice.channel_gain.tick()
                    * voice.mute_gain.tick();
                channel_outs[ch] = ch_out;

                let panned = StereoFrame::panned(ch_out, voice.pan.tick());
                if ch < KIT_VOICE_COUNT {
                    kit_frame += panned;
                } else {
                    bass_frame += panned;
                }

                // Track per-voice peak for UI metering (pre-pan mono level)
                voice.record_peak(ch_out.abs());
            }

            // The poly synth now owns a native stereo image (two oscillators
            // spread by its width control). Feed that image into the graph
            // unchanged; the track strip can still balance it later.
            let poly_frame = self.poly_synth.tick_frame(time);
            let melody_frame = self.melody.tick_frame(time);
            // Granulator remains mono and enters through the equal-power seam.
            let gran_frame = StereoFrame::panned(self.granulator.tick(time), 0.5);
            let sampler_frames: [StereoFrame; SAMPLER_RACK_MAX as usize] =
                std::array::from_fn(|index| {
                    self.samplers[index]
                        .as_mut()
                        .map_or(StereoFrame::default(), SamplerRack::tick)
                });
            // Loop mixer is already stereo, with its own per-channel effects.
            let loop_channels = self.mixer.tick_channels(self.sample_rate);

            // Scatter each source into its routed track, then apply per-track
            // strip (gain × mute/solo, balance) + effect rack and sum to master.
            self.graph.clear_scratch();
            self.graph.scatter(SOURCE_DRUMKIT, kit_frame);
            self.graph.scatter(SOURCE_BASS, bass_frame);
            self.graph.scatter(SOURCE_POLYSYNTH, poly_frame);
            self.graph.scatter(SOURCE_MELODY, melody_frame);
            self.graph.scatter(SOURCE_GRANULATOR, gran_frame);
            let mut loop_frame = StereoFrame::default();
            for (channel, frame) in loop_channels.into_iter().enumerate() {
                let source = SOURCE_LOOP_CHANNEL_BASE + channel as u32;
                if self.graph.source_is_active_for_control(source) {
                    self.graph.scatter(source, frame);
                } else {
                    loop_frame += frame;
                }
            }
            self.graph.scatter(SOURCE_LOOPMIXER, loop_frame);
            for (index, synth) in self.note_synths.iter_mut().enumerate() {
                if let Some(synth) = synth {
                    let frame = synth.tick_frame(
                        time,
                        transport_running,
                        transport_beat,
                        transport_generation,
                    );
                    self.graph
                        .scatter(SOURCE_NOTE_SYNTH_BASE + index as u32, frame);
                }
            }
            for (rack, frame) in sampler_frames.into_iter().enumerate() {
                self.graph.scatter(SOURCE_SAMPLER_BASE + rack as u32, frame);
            }
            // Multi-sample instruments are stereo-native; scatter their frames
            // unchanged so the recorded image reaches the track balance intact.
            for index in 0..MULTISAMPLE_INSTRUMENT_COUNT {
                let frame = self.pianos[index]
                    .as_mut()
                    .map_or(StereoFrame::default(), MultiSampleInstrument::tick_frame);
                self.graph.scatter(SOURCE_PIANO_BASE + index as u32, frame);
            }
            if let Some(tape) = &mut self.track_tape {
                let dry = tape.tracks.map(|t| self.graph.dry_frame(t));
                if let Some(playback) = tape.frame(transport_beat, transport_running, dry) {
                    self.graph.clear_scratch();
                    for (track, frame) in tape
                        .tracks
                        .into_iter()
                        .zip(playback)
                        .take(tape.shared.channels / 2)
                    {
                        self.graph.replace_dry_frame(track, frame);
                    }
                }
            }
            let mut stereo = self.graph.mix_down();

            // Apply master headroom to the full mix (instruments + loops) before
            // the optional global effects + limiter, so the master fader scales
            // loops too.
            stereo = stereo.scaled(self.master_gain.tick());

            // Apply global effects chain (order is user-configurable; limiter is always last)
            for &effect_id in &self.effect_order {
                match effect_id {
                    EFFECT_SATURATION if self.saturation_enabled => {
                        stereo = self.saturation.process_stereo(stereo);
                    }
                    EFFECT_LOWPASS_FILTER if self.lowpass_filter_enabled => {
                        stereo = self.lowpass_filter.process_stereo(stereo);
                    }
                    EFFECT_TILT_FILTER if self.tilt_filter_enabled => {
                        stereo = self.tilt_filter.process_stereo(stereo);
                    }
                    EFFECT_DELAY if self.delay_enabled => {
                        stereo = self.delay.process_stereo(stereo);
                    }
                    EFFECT_COMPRESSOR if self.compressor_enabled => {
                        let sc = self.compressor_sidechain as usize;
                        stereo = if sc < NUM_INSTRUMENTS {
                            // The sidechain source is a mono per-instrument
                            // sample; feed it to both detectors equally.
                            self.compressor.process_stereo_with_sidechain(
                                stereo,
                                StereoFrame::mono(channel_outs[sc]),
                            )
                        } else {
                            self.compressor.process_stereo(stereo)
                        };
                    }
                    EFFECT_WAVESHAPER if self.waveshaper_enabled => {
                        stereo = StereoFrame {
                            l: self.waveshaper.process(stereo.l),
                            r: self.waveshaper.process(stereo.r),
                        };
                    }
                    EFFECT_FEEDBACK_WAVESHAPER if self.feedback_waveshaper_enabled => {
                        stereo = StereoFrame {
                            l: self.feedback_waveshaper.process(stereo.l),
                            r: self.feedback_waveshaper.process(stereo.r),
                        };
                    }
                    EFFECT_REVERB if self.reverb_enabled => {
                        stereo = self.reverb.process_stereo(stereo);
                    }
                    EFFECT_PLATE_REVERB if self.plate_reverb_enabled => {
                        stereo = self.plate_reverb.process_stereo(stereo);
                    }
                    _ => {}
                }
            }

            // The monitoring click is never generated during an offline
            // bounce. It stays after the limiter in the historical topology,
            // while the opt-in final topology deliberately includes it before
            // final gain and limiting.
            let click = if self.offline_bounce {
                StereoFrame::default()
            } else {
                self.metronome.tick(
                    transport_running,
                    transport_beat,
                    transport_generation,
                    self.current_time,
                )
            };

            // Smooth threshold and bypass without replacing SoftLimiter's DSP.
            // SoftLimiter is stateless, so evaluating both routes during a
            // short topology crossfade cannot alter either settled result.
            self.limiter.set_threshold(self.limiter_threshold.tick());
            let limiter_mix = self.limiter_mix.tick();
            let final_gain = self.final_output_gain.tick();
            let final_mix = self.final_output_mix.tick();

            let final_pre_limiter = (stereo + click).scaled(final_gain);
            let (output, telemetry_pre_limiter) = if final_mix <= 0.0 {
                // Historical default: effects -> optional limiter -> metronome.
                (
                    apply_limiter_mix(&self.limiter, stereo, limiter_mix) + click,
                    stereo,
                )
            } else if final_mix >= 1.0 {
                // Opt-in: effects -> metronome -> final gain -> limiter.
                (
                    apply_limiter_mix(&self.limiter, final_pre_limiter, limiter_mix),
                    final_pre_limiter,
                )
            } else {
                // Crossfade complete output topologies only while enable state
                // changes. This keeps either settled path exact.
                let legacy_output = apply_limiter_mix(&self.limiter, stereo, limiter_mix) + click;
                let final_output = apply_limiter_mix(&self.limiter, final_pre_limiter, limiter_mix);
                (
                    blend_stereo(legacy_output, final_output, final_mix),
                    blend_stereo(stereo, final_pre_limiter, final_mix),
                )
            };
            self.record_final_output_telemetry(telemetry_pre_limiter, output);
            self.capture_output_scope(output);

            // Write the frame interleaved as [left, right].
            frame[0] = output.l;
            if let Some(right) = frame.get_mut(1) {
                *right = output.r;
            }

            self.current_time += sample_period;
            sample_offset += 1;
        }
        // Publish once after the completed buffer instead of once per mixer
        // sample. Silent buffers publish from `apply_control_commands` above.
        self.mixer.publish_control_snapshot();
        self.publish_piano_meters();
        self.publish_automation_status();
        self.publish_lfo_values();
        self.retire_live_control_racks();
    }

    fn publish_lfo_values(&self) {
        for (index, slot) in self.lfo_values.iter().enumerate() {
            let value = if self.lfo_enabled[index] {
                self.lfos[index].value()
            } else {
                0.0
            };
            slot.store(value.to_bits(), Ordering::Release);
        }
    }

    /// Set one global effect parameter (see `gooey_engine_set_global_effect_param`).
    fn set_global_effect_param(&mut self, effect: u32, param: u32, value: f32) {
        match effect {
            EFFECT_LOWPASS_FILTER => match param {
                FILTER_PARAM_CUTOFF => self.lowpass_filter.set_cutoff_freq(value),
                FILTER_PARAM_RESONANCE => self.lowpass_filter.set_resonance(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_DELAY => match param {
                DELAY_PARAM_TIMING => {
                    if let Some(timing) = DelayTiming::from_timing_constant(value as u32) {
                        self.delay.set_timing(timing);
                    }
                }
                DELAY_PARAM_FEEDBACK => self.delay.set_feedback(value),
                DELAY_PARAM_MIX => self.delay.set_mix(value),
                DELAY_PARAM_FILTER_CUTOFF => self.delay.set_filter_cutoff(value),
                DELAY_PARAM_PINGPONG => self.delay.set_pingpong(value >= 0.5),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_SATURATION => match param {
                SATURATION_PARAM_DRIVE => self.saturation.set_drive(value),
                SATURATION_PARAM_WARMTH => self.saturation.set_warmth(value),
                SATURATION_PARAM_MIX => self.saturation.set_mix(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_COMPRESSOR => match param {
                COMPRESSOR_PARAM_THRESHOLD => self.compressor.set_threshold(value),
                COMPRESSOR_PARAM_RATIO => self.compressor.set_ratio(value),
                COMPRESSOR_PARAM_ATTACK => self.compressor.set_attack(value),
                COMPRESSOR_PARAM_RELEASE => self.compressor.set_release(value),
                COMPRESSOR_PARAM_MIX => self.compressor.set_mix(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_TILT_FILTER => match param {
                TILT_PARAM_CUTOFF => self.tilt_filter.set_cutoff(value),
                TILT_PARAM_RESONANCE => self.tilt_filter.set_resonance(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_WAVESHAPER => match param {
                WAVESHAPER_PARAM_DRIVE => self.waveshaper.set_drive(value),
                WAVESHAPER_PARAM_MIX => self.waveshaper.set_mix(value),
                _ => {}
            },
            EFFECT_FEEDBACK_WAVESHAPER => match param {
                FEEDBACK_WAVESHAPER_PARAM_DRIVE => self.feedback_waveshaper.set_drive(value),
                FEEDBACK_WAVESHAPER_PARAM_FEEDBACK => self.feedback_waveshaper.set_feedback(value),
                FEEDBACK_WAVESHAPER_PARAM_FILTER_CUTOFF => {
                    self.feedback_waveshaper.set_filter_cutoff(value)
                }
                FEEDBACK_WAVESHAPER_PARAM_MIX => self.feedback_waveshaper.set_mix(value),
                _ => {}
            },
            EFFECT_REVERB => match param {
                REVERB_PARAM_DECAY => self.reverb.set_decay(value),
                REVERB_PARAM_MIX => self.reverb.set_mix(value),
                REVERB_PARAM_DAMPING => self.reverb.set_damping(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_PLATE_REVERB => match param {
                PLATE_PARAM_DECAY => self.plate_reverb.set_decay(value),
                PLATE_PARAM_MIX => self.plate_reverb.set_mix(value),
                PLATE_PARAM_DAMPING => self.plate_reverb.set_damping(value),
                PLATE_PARAM_PREDELAY => self.plate_reverb.set_predelay(value),
                PLATE_PARAM_WIDTH => self.plate_reverb.set_width(value),
                PLATE_PARAM_SIZE => self.plate_reverb.set_size(value),
                _ => {} // Unknown parameter, ignore
            },
            EFFECT_LIMITER => match param {
                LIMITER_PARAM_THRESHOLD if value.is_finite() => {
                    self.limiter_threshold.set_target(value)
                }
                _ => {} // Unknown parameter, ignore
            },
            _ => {} // Unknown effect, ignore
        }
    }

    /// Read one global effect parameter, or -1.0 when unknown (see
    /// `gooey_engine_get_global_effect_param`).
    fn global_effect_param(&self, effect: u32, param: u32) -> f32 {
        match effect {
            EFFECT_LOWPASS_FILTER => match param {
                FILTER_PARAM_CUTOFF => self.lowpass_filter.get_cutoff_freq(),
                FILTER_PARAM_RESONANCE => self.lowpass_filter.get_resonance(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_DELAY => match param {
                DELAY_PARAM_TIMING => self.delay.get_timing() as f32,
                DELAY_PARAM_FEEDBACK => self.delay.get_feedback(),
                DELAY_PARAM_MIX => self.delay.get_mix(),
                DELAY_PARAM_FILTER_CUTOFF => self.delay.get_filter_cutoff(),
                DELAY_PARAM_PINGPONG => {
                    if self.delay.get_pingpong() {
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => -1.0, // Unknown parameter
            },
            EFFECT_SATURATION => match param {
                SATURATION_PARAM_DRIVE => self.saturation.get_drive(),
                SATURATION_PARAM_WARMTH => self.saturation.get_warmth(),
                SATURATION_PARAM_MIX => self.saturation.get_mix(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_COMPRESSOR => match param {
                COMPRESSOR_PARAM_THRESHOLD => self.compressor.get_threshold(),
                COMPRESSOR_PARAM_RATIO => self.compressor.get_ratio(),
                COMPRESSOR_PARAM_ATTACK => self.compressor.get_attack(),
                COMPRESSOR_PARAM_RELEASE => self.compressor.get_release(),
                COMPRESSOR_PARAM_MIX => self.compressor.get_mix(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_TILT_FILTER => match param {
                TILT_PARAM_CUTOFF => self.tilt_filter.get_cutoff(),
                TILT_PARAM_RESONANCE => self.tilt_filter.get_resonance(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_REVERB => match param {
                REVERB_PARAM_DECAY => self.reverb.get_decay(),
                REVERB_PARAM_MIX => self.reverb.get_mix(),
                REVERB_PARAM_DAMPING => self.reverb.get_damping(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_PLATE_REVERB => match param {
                PLATE_PARAM_DECAY => self.plate_reverb.get_decay(),
                PLATE_PARAM_MIX => self.plate_reverb.get_mix(),
                PLATE_PARAM_DAMPING => self.plate_reverb.get_damping(),
                PLATE_PARAM_PREDELAY => self.plate_reverb.get_predelay(),
                PLATE_PARAM_WIDTH => self.plate_reverb.get_width(),
                PLATE_PARAM_SIZE => self.plate_reverb.get_size(),
                _ => -1.0, // Unknown parameter
            },
            EFFECT_LIMITER => match param {
                LIMITER_PARAM_THRESHOLD => self.limiter_threshold.target(),
                _ => -1.0, // Unknown parameter
            },
            _ => -1.0, // Unknown effect
        }
    }

    // -------------------------------------------------------------------------
    // Macros and motions
    // -------------------------------------------------------------------------

    fn motion_clock(&self, transport_running: bool, transport_beat: f64) -> MotionClock {
        MotionClock {
            bpm: self.bpm,
            sample_rate: self.sample_rate,
            transport_running,
            transport_beat,
            transport_generation: self.mixer.transport_generation(),
        }
    }

    /// Apply queued macro/motion/LFO commands at the buffer boundary. A macro
    /// has one owner: starting a motion or an LFO, or a manual value, stops
    /// whichever other driver held it.
    fn apply_automation_commands(&mut self) {
        self.automation_control
            .drain_into(&mut self.automation_scratch);
        if self.automation_scratch.is_empty() {
            return;
        }
        let clock = self.motion_clock(self.mixer.transport_running(), self.mixer.transport_beat());
        while let Some(command) = self.automation_scratch.pop_front() {
            match command {
                AutomationCommand::ReplaceMacro { index, definition } => {
                    self.macros.replace(index, definition)
                }
                AutomationCommand::SetMacroValue { index, value } => {
                    self.motions.stop_macro(index);
                    self.macro_lfos.stop_macro(index);
                    self.macros.set_value(index, value);
                }
                AutomationCommand::StartMotion { slot, definition } => {
                    self.macro_lfos.stop_macro(definition.macro_index);
                    self.motions
                        .start(slot, definition, &clock, &mut self.macros)
                }
                AutomationCommand::StopMotion { slot } => self.motions.stop(slot),
                AutomationCommand::StopAll => self.motions.stop_all(),
                AutomationCommand::StartLfo { index, settings } => {
                    self.motions.stop_macro(index);
                    self.macro_lfos.start(index, settings, &mut self.macros);
                }
                AutomationCommand::ConfigureLfo { index, settings } => {
                    self.macro_lfos.configure(index, settings)
                }
                AutomationCommand::StopLfo { index, hold } => {
                    self.macro_lfos.stop(index, hold, &mut self.macros)
                }
                AutomationCommand::ResetLfoPhase { index } => {
                    self.macro_lfos.reset_phase(index, &mut self.macros)
                }
            }
        }
    }

    /// Advance motions and LFOs, then write every macro whose value changed.
    fn tick_automation(&mut self, transport_running: bool, transport_beat: f64) {
        let frames = std::mem::take(&mut self.automation_frames);
        let clock = self.motion_clock(transport_running, transport_beat);
        self.motions.advance(frames, &clock, &mut self.macros);
        self.macro_lfos.advance(frames, &clock, &mut self.macros);
        for index in 0..crate::automation::MACRO_COUNT {
            if let Some((definition, value)) = self.macros.take_dirty(index) {
                for mapping in definition.mappings() {
                    self.automation_param_write(mapping.target, mapping.value_at(value));
                }
            }
        }
    }

    fn publish_automation_status(&self) {
        for index in 0..crate::automation::MACRO_COUNT {
            self.automation_control
                .publish_macro_value(index, self.macros.value(index));
            self.automation_control.publish_lfo(
                index,
                self.macro_lfos.phase(index),
                self.macro_lfos.value(index),
            );
        }
        for slot in 0..crate::automation::MOTION_SLOT_COUNT {
            self.automation_control.publish_motion(
                slot,
                self.motions.phase(slot),
                self.motions.progress(slot),
            );
        }
    }

    /// Value range of a macro-mappable parameter, or `None` when the target
    /// does not exist or is discrete (waveform selectors, filter types, delay
    /// timing, ping-pong) and therefore cannot be swept.
    fn automation_param_range(&self, target: ParamTarget) -> Option<(f32, f32)> {
        let ParamTarget { kind, index, param } = target;
        match kind {
            PARAM_TARGET_POLY => (index == 0
                && param < POLY_PARAM_COUNT
                && param != POLY_PARAM_OSC_A_WAVEFORM
                && param != POLY_PARAM_OSC_B_WAVEFORM)
                .then_some((0.0, 1.0)),
            PARAM_TARGET_DRUM => {
                let voice = self.voice(index as usize)?;
                let continuous = match &voice.instrument {
                    ChannelInstrument::Kick(_) => param <= KICK_PARAM_AMP_DECAY_CURVE,
                    ChannelInstrument::Snare(_) => {
                        param <= SNARE_PARAM_TUNING && param != SNARE_PARAM_FILTER_TYPE
                    }
                    ChannelInstrument::HiHat(_) => param <= HIHAT_PARAM_TUNING,
                    ChannelInstrument::Tom(_) => param <= TOM_PARAM_TUNING,
                    ChannelInstrument::Resonator(_) => param < RESONATOR_PARAM_COUNT,
                    ChannelInstrument::TwinCore(_) => param < TWIN_CORE_PARAM_BODY_MODE,
                    // Bass is not exposed as a macro target.
                    ChannelInstrument::Bass(_) => false,
                };
                continuous.then_some((0.0, 1.0))
            }
            PARAM_TARGET_GLOBAL_EFFECT => match (index, param) {
                (EFFECT_LOWPASS_FILTER, FILTER_PARAM_CUTOFF) => Some((20.0, 20_000.0)),
                (EFFECT_LOWPASS_FILTER, FILTER_PARAM_RESONANCE) => Some((0.0, 0.95)),
                (EFFECT_DELAY, DELAY_PARAM_FEEDBACK) => Some((0.0, 0.95)),
                (EFFECT_DELAY, DELAY_PARAM_MIX) => Some((0.0, 1.0)),
                (EFFECT_DELAY, DELAY_PARAM_FILTER_CUTOFF) => Some((20.0, 20_000.0)),
                (
                    EFFECT_SATURATION,
                    SATURATION_PARAM_DRIVE | SATURATION_PARAM_WARMTH | SATURATION_PARAM_MIX,
                ) => Some((0.0, 1.0)),
                (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_THRESHOLD) => Some((-60.0, 0.0)),
                (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_RATIO) => Some((1.0, 20.0)),
                (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_ATTACK) => Some((0.1, 100.0)),
                (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_RELEASE) => Some((5.0, 1000.0)),
                (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_MIX) => Some((0.0, 1.0)),
                (EFFECT_TILT_FILTER, TILT_PARAM_CUTOFF | TILT_PARAM_RESONANCE) => Some((0.0, 1.0)),
                (EFFECT_REVERB, REVERB_PARAM_DECAY | REVERB_PARAM_MIX | REVERB_PARAM_DAMPING) => {
                    Some((0.0, 1.0))
                }
                (EFFECT_PLATE_REVERB, PLATE_PARAM_DECAY..=PLATE_PARAM_SIZE) => Some((0.0, 1.0)),
                (EFFECT_LIMITER, LIMITER_PARAM_THRESHOLD) => Some((0.001, 1.0)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Every macro-mappable parameter, in a stable order. Host thread only.
    fn automation_targets(&self) -> Vec<ParamTarget> {
        let poly = (0..POLY_PARAM_COUNT).map(|param| ParamTarget::new(PARAM_TARGET_POLY, 0, param));
        let drums = (0..NUM_INSTRUMENTS as u32).flat_map(|channel| {
            (0..32).map(move |param| ParamTarget::new(PARAM_TARGET_DRUM, channel, param))
        });
        let effects = (0..EFFECT_COUNT).flat_map(|effect| {
            (0..8).map(move |param| ParamTarget::new(PARAM_TARGET_GLOBAL_EFFECT, effect, param))
        });
        poly.chain(drums)
            .chain(effects)
            .filter(|target| self.automation_param_range(*target).is_some())
            .collect()
    }

    /// Host-visible value of a mappable parameter (poly reads the projected
    /// preset, matching `gooey_engine_poly_get_param`).
    fn automation_param_read(&self, target: ParamTarget) -> Option<f32> {
        self.automation_param_range(target)?;
        let value = match target.kind {
            PARAM_TARGET_POLY => self.poly_control.active_param(target.param)?,
            PARAM_TARGET_DRUM => self
                .voice(target.index as usize)?
                .instrument
                .get_param(target.param),
            PARAM_TARGET_GLOBAL_EFFECT => self.global_effect_param(target.index, target.param),
            _ => return None,
        };
        value.is_finite().then_some(value)
    }

    /// Render-side parameter write used by macros. Re-validates the target
    /// because a drum channel's instrument can be swapped after mapping.
    fn automation_param_write(&mut self, target: ParamTarget, value: f32) {
        let Some((min, max)) = self.automation_param_range(target) else {
            return;
        };
        let value = value.clamp(min, max);
        match target.kind {
            PARAM_TARGET_POLY => {
                self.poly_synth.set_param(target.param, value);
            }
            PARAM_TARGET_DRUM => {
                if let Some(voice) = self.voice_mut(target.index as usize) {
                    voice.instrument.set_param(target.param, value);
                }
            }
            PARAM_TARGET_GLOBAL_EFFECT => {
                self.set_global_effect_param(target.index, target.param, value)
            }
            _ => {}
        }
    }

    /// Host-side parameter write used by capture revert. Poly goes through the
    /// preset projection so getters and later preset edits stay coherent;
    /// other targets use the same direct path as the legacy setters.
    fn automation_param_host_write(&mut self, target: ParamTarget, value: f32) {
        if target.kind == PARAM_TARGET_POLY {
            let preset = self.poly_control.active_preset();
            self.poly_control.set_param(preset, target.param, value);
        } else {
            self.automation_param_write(target, value);
        }
    }

    /// Mirror a macro position into the poly preset projection, so poly
    /// getters report macro-driven values and a later unrelated preset edit
    /// does not snap those parameters back. Host thread only.
    fn project_poly_macro(&self, index: usize, value: f32) {
        self.automation_control
            .read(|state| self.project_poly_macro_locked(state, index, value));
    }

    /// `project_poly_macro` for callers already holding the automation lock.
    /// Projecting under that lock (automation, then poly; never the reverse)
    /// keeps concurrent host calls' projections in command order.
    fn project_poly_macro_locked(&self, state: &AutomationState, index: usize, value: f32) {
        let definition = active_definition(&state.macros, index);
        for mapping in definition.mappings() {
            if mapping.target.kind == PARAM_TARGET_POLY {
                self.poly_control
                    .set_projected_param(mapping.target.param, mapping.value_at(value));
            }
        }
    }

    /// Hand piano metering to the control side once per buffer.
    ///
    /// A UI polls voice counts from its own thread, so it must read published
    /// atomics rather than the live instrument, which the render thread holds
    /// exclusively.
    fn publish_piano_meters(&self) {
        for (index, piano) in self.pianos.iter().enumerate() {
            let voices = piano.as_ref().map_or(0, |p| p.active_voice_count());
            self.piano_control.publish_active_voices(index, voices);
        }
    }

    fn apply_sequencer_blend_setting(
        &mut self,
        channel: u32,
        blend: Option<SequencerBlendSetting>,
    ) {
        if self
            .voice(channel as usize)
            .is_some_and(|v| matches!(v.blender, ChannelBlender::None))
        {
            return;
        }
        if let Some(blend_setting) = blend {
            self.apply_blend_position(channel, blend_setting.x, blend_setting.y);
            return;
        }

        let idx = channel as usize;
        if let Some((x, y)) = self
            .voice(idx)
            .filter(|v| v.blend_enabled)
            .map(|v| (v.blend_x, v.blend_y))
        {
            self.apply_blend_position(channel, x, y);
        }
    }

    fn apply_blend_position(&mut self, channel: u32, x: f32, y: f32) {
        let x = x.clamp(0.0, 1.0);
        let y = y.clamp(0.0, 1.0);
        let idx = channel as usize;
        if let Some(voice) = self.voice_mut(idx) {
            voice.apply_blend(x, y);
        }
    }

    /// Clear internal state of all reorderable effects so a new chain order
    /// does not inherit stale buffers/envelopes from the previous routing.
    /// Limiter is intentionally skipped — keeping its gain-reduction state
    /// stable avoids transients if the optional final stage is enabled.
    fn reset_effect_states(&self) {
        self.saturation.reset();
        self.lowpass_filter.reset();
        self.tilt_filter.reset();
        self.delay.reset();
        self.compressor.reset();
        self.reverb.reset();
        self.plate_reverb.reset();
    }

    /// Apply LFO modulation to a channel's instrument parameter by index
    fn apply_modulation_by_index(&mut self, channel: u32, param: u32, value: f32) {
        if let Some(voice) = self.voice_mut(channel as usize) {
            voice.instrument.apply_modulation(param, value);
        }
    }

    /// Calculate the target gain for an instrument based on mute/solo state
    /// Returns 1.0 (full volume) or 0.0 (silent)
    #[inline]
    fn calculate_instrument_gain(muted: bool, soloed: bool, any_soloed: bool) -> f32 {
        // Solo takes precedence: if this instrument is soloed, it plays
        if soloed {
            return 1.0;
        }

        // If any instrument is soloed but this one isn't, silence it
        if any_soloed {
            return 0.0;
        }

        // No solo active: check mute state
        if muted {
            return 0.0;
        }

        // Not muted, not affected by solo: full volume
        1.0
    }

    /// Borrow the first voice's instrument matching the given type.
    fn instrument_by_type(&self, instrument_type: u32) -> Option<&ChannelInstrument> {
        self.voices_iter()
            .map(|v| &v.instrument)
            .find(|i| i.instrument_type() == instrument_type)
    }

    /// Mutable counterpart to [`instrument_by_type`](Self::instrument_by_type).
    fn instrument_by_type_mut(&mut self, instrument_type: u32) -> Option<&mut ChannelInstrument> {
        self.voices_iter_mut()
            .map(|v| &mut v.instrument)
            .find(|i| i.instrument_type() == instrument_type)
    }

    /// Get a KickConfig preset by ID
    fn kick_preset_by_id(id: u32) -> Option<KickConfig> {
        match id {
            KICK_PRESET_TIGHT => Some(KickConfig::tight()),
            KICK_PRESET_PUNCH => Some(KickConfig::punch()),
            KICK_PRESET_LOOSE => Some(KickConfig::loose()),
            KICK_PRESET_DIRT => Some(KickConfig::dirt()),
            _ => None,
        }
    }

    /// Get a Tom2Config preset by ID
    fn tom_preset_by_id(id: u32) -> Option<Tom2Config> {
        match id {
            TOM_PRESET_DERP => Some(Tom2Config::derp()),
            TOM_PRESET_RING => Some(Tom2Config::ring()),
            TOM_PRESET_BRUSH => Some(Tom2Config::brush()),
            TOM_PRESET_VOID => Some(Tom2Config::void_preset()),
            _ => None,
        }
    }

    /// Get a BassConfig preset by ID
    fn bass_preset_by_id(id: u32) -> Option<BassConfig> {
        match id {
            BASS_PRESET_ACID => Some(BassConfig::acid()),
            BASS_PRESET_SUB => Some(BassConfig::sub()),
            BASS_PRESET_REESE => Some(BassConfig::reese()),
            BASS_PRESET_STAB => Some(BassConfig::stab()),
            _ => None,
        }
    }

    /// Convert a MIDI note number to a normalized frequency value for an instrument's range.
    fn midi_note_to_normalized_freq(note: u8, freq_min: f32, freq_max: f32) -> f32 {
        let hz = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
        ((hz - freq_min) / (freq_max - freq_min)).clamp(0.0, 1.0)
    }

    /// Get the frequency range (min, max) for a pitched instrument type.
    fn freq_range_for_instrument(instrument_type: u32) -> Option<(f32, f32)> {
        match instrument_type {
            INSTRUMENT_BASS => Some((30.0, 200.0)),
            INSTRUMENT_KICK => Some((30.0, 120.0)),
            INSTRUMENT_TOM => Some((40.0, 600.0)),
            _ => None,
        }
    }

    /// Get a SnareConfig preset by ID
    fn snare_preset_by_id(id: u32) -> Option<SnareConfig> {
        match id {
            SNARE_PRESET_TIGHT => Some(SnareConfig::tight()),
            SNARE_PRESET_LOOSE => Some(SnareConfig::loose()),
            SNARE_PRESET_HISS => Some(SnareConfig::hiss()),
            SNARE_PRESET_SMACK => Some(SnareConfig::smack()),
            _ => None,
        }
    }

    /// Get a HiHat2Config preset by ID
    fn hihat_preset_by_id(id: u32) -> Option<HiHat2Config> {
        match id {
            HIHAT_PRESET_SHORT => Some(HiHat2Config::short()),
            HIHAT_PRESET_LOOSE => Some(HiHat2Config::loose()),
            HIHAT_PRESET_DARK => Some(HiHat2Config::dark()),
            HIHAT_PRESET_SOFT => Some(HiHat2Config::soft()),
            _ => None,
        }
    }
}

// =============================================================================
// Global effect IDs (must match Swift GlobalEffect enum)
// =============================================================================

/// Global effect: Lowpass filter
pub const EFFECT_LOWPASS_FILTER: u32 = 0;
/// Global effect: Delay
pub const EFFECT_DELAY: u32 = 1;
/// Global effect: Saturation
pub const EFFECT_SATURATION: u32 = 2;
/// Global effect: Compressor
pub const EFFECT_COMPRESSOR: u32 = 3;
/// Global effect: Tilt filter (unified lowpass/highpass)
pub const EFFECT_TILT_FILTER: u32 = 4;
/// Global effect: Optional soft limiter
pub const EFFECT_LIMITER: u32 = 5;

// =============================================================================
// Limiter parameter indices (must match Swift LimiterParam enum)
// =============================================================================

/// Limiter parameter: threshold (0.001-1.0)
pub const LIMITER_PARAM_THRESHOLD: u32 = 0;
/// Global effect: Spring reverb
pub const EFFECT_REVERB: u32 = 6;
/// Global effect: Waveshaper (tanh soft-clip distortion)
pub const EFFECT_WAVESHAPER: u32 = 7;
/// Global effect: Feedback waveshaper (self-exciting distortion)
pub const EFFECT_FEEDBACK_WAVESHAPER: u32 = 8;
/// Global effect: Plate reverb (Dattorro figure-eight tank)
pub const EFFECT_PLATE_REVERB: u32 = 9;
/// Total number of global effects
pub const EFFECT_COUNT: u32 = 10;

/// Number of reorderable effects in the chain. Excludes the optional limiter,
/// which is pinned at the end of the chain when enabled.
pub const REORDERABLE_EFFECT_COUNT: u32 = 9;

/// Default order for the reorderable effects, matching the historical
/// hardcoded chain (saturation -> lowpass -> tilt -> delay -> compressor -> reverb).
const DEFAULT_EFFECT_ORDER: [u32; REORDERABLE_EFFECT_COUNT as usize] = [
    EFFECT_WAVESHAPER,
    EFFECT_SATURATION,
    EFFECT_LOWPASS_FILTER,
    EFFECT_TILT_FILTER,
    EFFECT_DELAY,
    EFFECT_COMPRESSOR,
    EFFECT_FEEDBACK_WAVESHAPER,
    EFFECT_REVERB,
    EFFECT_PLATE_REVERB,
];

// =============================================================================
// Lowpass filter parameter indices (must match Swift FilterParam enum)
// =============================================================================

/// Filter parameter: cutoff frequency (20-20000 Hz)
pub const FILTER_PARAM_CUTOFF: u32 = 0;
/// Filter parameter: resonance (0.0-0.95)
pub const FILTER_PARAM_RESONANCE: u32 = 1;

// =============================================================================
// Delay parameter indices (must match Swift DelayParam enum)
// =============================================================================

/// Delay parameter: timing division (see DELAY_TIMING_* constants)
pub const DELAY_PARAM_TIMING: u32 = 0;
/// Delay parameter: feedback amount (0.0-0.95)
pub const DELAY_PARAM_FEEDBACK: u32 = 1;
/// Delay parameter: wet/dry mix (0.0-1.0)
pub const DELAY_PARAM_MIX: u32 = 2;
/// Delay parameter: filter cutoff in Hz (20-20000)
pub const DELAY_PARAM_FILTER_CUTOFF: u32 = 3;
/// Delay parameter: ping-pong mode (0.0 = off, >= 0.5 = on). When on, the delay
/// feedback crosses channels so echoes bounce between left and right.
pub const DELAY_PARAM_PINGPONG: u32 = 4;

// =============================================================================
// Delay timing constants (must match Swift DelayTiming enum)
// =============================================================================

/// Delay timing: whole note (4 beats)
pub const DELAY_TIMING_WHOLE: u32 = 0;
/// Delay timing: half note (2 beats)
pub const DELAY_TIMING_HALF: u32 = 1;
/// Delay timing: quarter note (1 beat)
pub const DELAY_TIMING_QUARTER: u32 = 2;
/// Delay timing: eighth note (1/2 beat)
pub const DELAY_TIMING_EIGHTH: u32 = 3;
/// Delay timing: sixteenth note (1/4 beat)
pub const DELAY_TIMING_SIXTEENTH: u32 = 4;
/// Delay timing: half note triplet (4/3 beats)
pub const DELAY_TIMING_HALF_TRIPLET: u32 = 5;
/// Delay timing: quarter note triplet (2/3 beat)
pub const DELAY_TIMING_QUARTER_TRIPLET: u32 = 6;
/// Delay timing: eighth note triplet (1/3 beat)
pub const DELAY_TIMING_EIGHTH_TRIPLET: u32 = 7;
/// Delay timing: sixteenth note triplet (1/6 beat)
pub const DELAY_TIMING_SIXTEENTH_TRIPLET: u32 = 8;

// =============================================================================
// Saturation parameter indices (must match Swift SaturationParam enum)
// =============================================================================

/// Saturation parameter: drive amount (0.0-1.0)
pub const SATURATION_PARAM_DRIVE: u32 = 0;
/// Saturation parameter: warmth/even harmonics (0.0-1.0)
pub const SATURATION_PARAM_WARMTH: u32 = 1;
/// Saturation parameter: wet/dry mix (0.0-1.0)
pub const SATURATION_PARAM_MIX: u32 = 2;

// =============================================================================
// Compressor parameter indices (must match Swift CompressorParam enum)
// =============================================================================

/// Compressor parameter: threshold in dB (-60.0 to 0.0)
pub const COMPRESSOR_PARAM_THRESHOLD: u32 = 0;
/// Compressor parameter: ratio (1.0 to 20.0)
pub const COMPRESSOR_PARAM_RATIO: u32 = 1;
/// Compressor parameter: attack time in ms (0.1 to 100.0)
pub const COMPRESSOR_PARAM_ATTACK: u32 = 2;
/// Compressor parameter: release time in ms (5.0 to 1000.0)
pub const COMPRESSOR_PARAM_RELEASE: u32 = 3;
/// Compressor parameter: wet/dry mix (0.0 to 1.0)
pub const COMPRESSOR_PARAM_MIX: u32 = 4;

/// No sidechain — compressor uses main mix as input (default)
pub const COMPRESSOR_SIDECHAIN_NONE: u32 = 0xFFFFFFFF;

// =============================================================================
// Tilt filter parameter indices
// =============================================================================

/// Tilt filter parameter: cutoff position (0.0-1.0, 0.5 = center/passthrough)
pub const TILT_PARAM_CUTOFF: u32 = 0;
/// Tilt filter parameter: resonance (0.0-1.0)
pub const TILT_PARAM_RESONANCE: u32 = 1;

// =============================================================================
// Reverb parameter indices
// =============================================================================

/// Reverb parameter: decay amount (0.0-1.0)
pub const REVERB_PARAM_DECAY: u32 = 0;
/// Reverb parameter: wet/dry mix (0.0-1.0)
pub const REVERB_PARAM_MIX: u32 = 1;
/// Reverb parameter: high-frequency damping (0.0-1.0)
pub const REVERB_PARAM_DAMPING: u32 = 2;

// =============================================================================
// Plate reverb parameter indices (must match Swift PlateParam enum)
// =============================================================================

/// Plate reverb parameter: decay amount (0.0-1.0)
pub const PLATE_PARAM_DECAY: u32 = 0;
/// Plate reverb parameter: wet/dry mix (0.0-1.0)
pub const PLATE_PARAM_MIX: u32 = 1;
/// Plate reverb parameter: high-frequency damping (0.0-1.0)
pub const PLATE_PARAM_DAMPING: u32 = 2;
/// Plate reverb parameter: predelay (0.0-1.0, maps linearly to 0-200 ms)
pub const PLATE_PARAM_PREDELAY: u32 = 3;
/// Plate reverb parameter: stereo width of the wet signal (0.0 = mono, 1.0 = full)
pub const PLATE_PARAM_WIDTH: u32 = 4;
/// Plate reverb parameter: tank size (0.0-1.0; 0.5 = the published Dattorro
/// plate, endpoints scale the tank from 0.25x to 2.0x)
pub const PLATE_PARAM_SIZE: u32 = 5;

// =============================================================================
// Waveshaper parameter indices
// =============================================================================

/// Waveshaper parameter: drive amount (1.0-10.0)
pub const WAVESHAPER_PARAM_DRIVE: u32 = 0;
/// Waveshaper parameter: dry/wet mix (0.0-1.0)
pub const WAVESHAPER_PARAM_MIX: u32 = 1;

// =============================================================================
// Feedback waveshaper parameter indices
// =============================================================================

/// Feedback waveshaper parameter: drive amount (1.0-100.0)
pub const FEEDBACK_WAVESHAPER_PARAM_DRIVE: u32 = 0;
/// Feedback waveshaper parameter: feedback gain (0.0-0.98)
pub const FEEDBACK_WAVESHAPER_PARAM_FEEDBACK: u32 = 1;
/// Feedback waveshaper parameter: feedback lowpass cutoff (200-20000 Hz)
pub const FEEDBACK_WAVESHAPER_PARAM_FILTER_CUTOFF: u32 = 2;
/// Feedback waveshaper parameter: dry/wet mix (0.0-1.0)
pub const FEEDBACK_WAVESHAPER_PARAM_MIX: u32 = 3;

// =============================================================================
// Kick drum parameter indices (must match Swift KickParam enum)
// =============================================================================

/// Kick parameter: base frequency (0-1 → 30-120 Hz)
pub const KICK_PARAM_FREQUENCY: u32 = 0;
/// Kick parameter: punch/mid presence (0-1)
pub const KICK_PARAM_PUNCH: u32 = 1;
/// Kick parameter: sub bass presence (0-1)
pub const KICK_PARAM_SUB: u32 = 2;
/// Kick parameter: click/transient amount (0-1)
pub const KICK_PARAM_CLICK: u32 = 3;
/// Kick parameter: decay time (0-1 → 0.01-4.0 seconds)
pub const KICK_PARAM_DECAY: u32 = 4;
/// Kick parameter: pitch envelope amount (0-1)
pub const KICK_PARAM_PITCH_ENVELOPE: u32 = 5;
/// Kick parameter: overall volume (0-1)
pub const KICK_PARAM_VOLUME: u32 = 6;
/// Kick parameter: tuning offset (0=−12 semitones, 0.5=neutral, 1=+12 semitones)
pub const KICK_PARAM_TUNING: u32 = 7;
/// Kick parameter: pitch envelope curve (0-1 → 0.1-4.0; 0 = fast drop, 1 = slow)
pub const KICK_PARAM_PITCH_ENVELOPE_CURVE: u32 = 8;
/// Kick parameter: starting pitch multiplier (0-1 → 1.0-10.0x)
pub const KICK_PARAM_PITCH_START_RATIO: u32 = 9;
/// Kick parameter: phase modulation depth (0-1, 0 = disabled)
pub const KICK_PARAM_PHASE_MOD_AMOUNT: u32 = 10;
/// Kick parameter: pink noise layer amount (0-1)
pub const KICK_PARAM_NOISE_AMOUNT: u32 = 11;
/// Kick parameter: noise lowpass cutoff (0-1 → 20-10000 Hz)
pub const KICK_PARAM_NOISE_CUTOFF: u32 = 12;
/// Kick parameter: noise lowpass resonance (0-1 → 0.0-5.0)
pub const KICK_PARAM_NOISE_RESONANCE: u32 = 13;
/// Kick parameter: overdrive/saturation amount (0-1, 0 = bypass)
pub const KICK_PARAM_OVERDRIVE: u32 = 14;
/// Kick parameter: feedback waveshaper amount (0-1)
pub const KICK_PARAM_FEEDBACK_AMOUNT: u32 = 15;
/// Kick parameter: feedback filter cutoff (0-1 → 200-4000 Hz)
pub const KICK_PARAM_FEEDBACK_CUTOFF: u32 = 16;
/// Kick parameter: amplitude envelope decay (0-1 → 0.0-4.0 seconds)
pub const KICK_PARAM_AMP_DECAY: u32 = 17;
/// Kick parameter: amplitude decay curve (0-1 → 0.1-10.0; <0.5 = natural decay)
pub const KICK_PARAM_AMP_DECAY_CURVE: u32 = 18;

// =============================================================================
// Hi-hat parameter indices (must match Swift HiHatParam enum)
// =============================================================================

/// Hi-hat parameter: pitch (0-1 normalized)
pub const HIHAT_PARAM_PITCH: u32 = 0;
/// Hi-hat parameter: decay (0-1 normalized)
pub const HIHAT_PARAM_DECAY: u32 = 1;
/// Hi-hat parameter: attack (0-1 normalized)
pub const HIHAT_PARAM_ATTACK: u32 = 2;
/// Hi-hat parameter: tone (0-1 normalized)
pub const HIHAT_PARAM_TONE: u32 = 3;
/// Hi-hat parameter: volume (0-1 normalized)
pub const HIHAT_PARAM_VOLUME: u32 = 4;
/// Hi-hat parameter: tuning offset (0=−12 semitones, 0.5=neutral, 1=+12 semitones)
pub const HIHAT_PARAM_TUNING: u32 = 5;
/// Hi-hat parameter: noise color (discrete, rounded: 0 = white, 1 = pink)
pub const HIHAT_PARAM_NOISE_COLOR: u32 = 6;
/// Hi-hat parameter: filter slope (discrete, rounded: 0 = 12 dB/oct, 1 = 24 dB/oct)
pub const HIHAT_PARAM_FILTER_SLOPE: u32 = 7;

// =============================================================================
// Snare drum parameter indices (must match Swift SnareParam enum)
// =============================================================================

/// Snare parameter: base frequency (0-1 → 100-600 Hz)
pub const SNARE_PARAM_FREQUENCY: u32 = 0;
/// Snare parameter: decay time (0-1 → 0.05-3.5 seconds)
pub const SNARE_PARAM_DECAY: u32 = 1;
/// Snare parameter: brightness/snap amount (0-1)
pub const SNARE_PARAM_BRIGHTNESS: u32 = 2;
/// Snare parameter: overall volume (0-1)
pub const SNARE_PARAM_VOLUME: u32 = 3;
/// Snare parameter: tonal body amount (0-1)
pub const SNARE_PARAM_TONAL: u32 = 4;
/// Snare parameter: noise amount (0-1)
pub const SNARE_PARAM_NOISE: u32 = 5;
/// Snare parameter: pitch drop amount (0-1)
pub const SNARE_PARAM_PITCH_DROP: u32 = 6;
/// Snare parameter: tonal decay (0-1 → 0-3.5s)
pub const SNARE_PARAM_TONAL_DECAY: u32 = 7;
/// Snare parameter: noise decay (0-1 → 0-3.5s)
pub const SNARE_PARAM_NOISE_DECAY: u32 = 8;
/// Snare parameter: noise tail decay (0-1 → 0-3.5s)
pub const SNARE_PARAM_NOISE_TAIL_DECAY: u32 = 9;
/// Snare parameter: filter cutoff (0-1 → 100-10000 Hz)
pub const SNARE_PARAM_FILTER_CUTOFF: u32 = 10;
/// Snare parameter: filter resonance (0-1 → 0.5-10.0)
pub const SNARE_PARAM_FILTER_RESONANCE: u32 = 11;
/// Snare parameter: filter type (0=LP, 1=BP, 2=HP, 3=notch)
pub const SNARE_PARAM_FILTER_TYPE: u32 = 12;
/// Snare parameter: tonal/noise crossfade (0-1)
pub const SNARE_PARAM_XFADE: u32 = 13;
/// Snare parameter: phase modulation amount (0-1, 0 = disabled)
pub const SNARE_PARAM_PHASE_MOD_AMOUNT: u32 = 14;
/// Snare parameter: overdrive/saturation (0-1, 0 = bypass)
pub const SNARE_PARAM_OVERDRIVE: u32 = 15;
/// Snare parameter: master amplitude decay (0-1 → 0-4.0s)
pub const SNARE_PARAM_AMP_DECAY: u32 = 16;
/// Snare parameter: amplitude decay curve (0-1 → 0.1-10.0)
pub const SNARE_PARAM_AMP_DECAY_CURVE: u32 = 17;
/// Snare parameter: tonal decay curve (0-1 → 0.1-10.0)
pub const SNARE_PARAM_TONAL_DECAY_CURVE: u32 = 18;
/// Snare parameter: tuning offset (0=−12 semitones, 0.5=neutral, 1=+12 semitones)
pub const SNARE_PARAM_TUNING: u32 = 19;

// =============================================================================
// Tom drum parameter indices (Tom2 - must match Swift TomParam enum)
// =============================================================================

/// Tom parameter: tune (0-1 → 0-100, maps to 40-600 Hz)
pub const TOM_PARAM_TUNE: u32 = 0;
/// Tom parameter: bend (0-1 → 0-100, pitch envelope depth)
pub const TOM_PARAM_BEND: u32 = 1;
/// Tom parameter: tone (0-1 → 0-100, mix control)
pub const TOM_PARAM_TONE: u32 = 2;
/// Tom parameter: color (0-1 → 0-100, noise rate / filter cutoff)
pub const TOM_PARAM_COLOR: u32 = 3;
/// Tom parameter: decay (0-1 → 0-100, maps to 0.5-4000ms)
pub const TOM_PARAM_DECAY: u32 = 4;
/// Tom parameter: membrane mix (0-1 → 0-100, resonator mix amount)
pub const TOM_PARAM_MEMBRANE: u32 = 5;
/// Tom parameter: membrane Q (0-1 → 0-100, resonator Q scale)
pub const TOM_PARAM_MEMBRANE_Q: u32 = 6;
/// Tom parameter: volume (0-1 → 0-100, overall volume)
pub const TOM_PARAM_VOLUME: u32 = 7;
/// Tom parameter: tuning offset (0=−12 semitones, 0.5=neutral, 1=+12 semitones)
pub const TOM_PARAM_TUNING: u32 = 8;

// =============================================================================
// Instrument IDs (must match Swift/C enum if used)
// =============================================================================

/// Instrument ID: kick drum
pub const INSTRUMENT_KICK: u32 = 0;
/// Instrument ID: snare drum
pub const INSTRUMENT_SNARE: u32 = 1;
/// Instrument ID: hi-hat
pub const INSTRUMENT_HIHAT: u32 = 2;
/// Instrument ID: tom drum
pub const INSTRUMENT_TOM: u32 = 3;
/// Instrument ID: bass synth
pub const INSTRUMENT_BASS: u32 = 4;
/// Instrument ID: routing-matrix resonator percussion.
pub const INSTRUMENT_RESONATOR: u32 = 5;
/// Instrument ID: twin-core percussion.
pub const INSTRUMENT_TWIN_CORE: u32 = 6;
/// Number of selectable instrument types, not the number of channel slots.
pub const INSTRUMENT_COUNT: u32 = 7;
/// The engine retains four drum strips and one bass strip.
const NUM_INSTRUMENTS: usize = 5;

/// Shared factory percussion preset IDs for both new channel types.
pub const PERC_PRESET_KICK: u32 = 0;
pub const PERC_PRESET_TOM: u32 = 1;
pub const PERC_PRESET_SNARE: u32 = 2;
pub const PERC_PRESET_CLAP: u32 = 3;
pub const PERC_PRESET_METALLIC: u32 = 4;

/// Resonator pitch macro (0–1, exponential 20–400 Hz before preset base-frequency blending).
pub const RESONATOR_PARAM_PITCH: u32 = 0;
/// Resonator pitch-sweep multiplier (0–1 scales the preset sweep by 0.25–1.75).
pub const RESONATOR_PARAM_PITCH_SWEEP: u32 = 1;
/// Resonator sweep time (0–1 maps exponentially to 0.002–2 s, blended with the preset).
pub const RESONATOR_PARAM_SWEEP_TIME: u32 = 2;
/// Resonator decay multiplier (0–1 scales preset decay by 0.15–1.85).
pub const RESONATOR_PARAM_DECAY: u32 = 3;
/// Resonator body-character balance (0–1).
pub const RESONATOR_PARAM_BODY_CHARACTER: u32 = 4;
/// Resonator noise level macro (0–1).
pub const RESONATOR_PARAM_NOISE: u32 = 5;
/// Resonator mode coupling (0–1).
pub const RESONATOR_PARAM_COUPLING: u32 = 6;
/// Resonator drive multiplier (0–1 scales preset drive by 0.5–3.5).
pub const RESONATOR_PARAM_DRIVE: u32 = 7;
/// Resonator output volume macro (0–1, multiplied by preset output volume).
pub const RESONATOR_PARAM_VOLUME: u32 = 8;
const RESONATOR_PARAM_COUNT: u32 = 9;

/// Twin Core tune (0–1, exponential 20–2000 Hz).
pub const TWIN_CORE_PARAM_TUNE: u32 = 0;
/// Twin Core detune (0–1, linear 0–2.5 octaves down for core two).
pub const TWIN_CORE_PARAM_DETUNE: u32 = 1;
/// Twin Core body length (0–1, exponential 0.002–20 s).
pub const TWIN_CORE_PARAM_LENGTH: u32 = 2;
/// Twin Core body bias (0–1, linear −1–1).
pub const TWIN_CORE_PARAM_BODY_BIAS: u32 = 3;
/// Twin Core FM decay (0–1, exponential 0.002–8 s).
pub const TWIN_CORE_PARAM_FM_DECAY: u32 = 4;
/// Twin Core FM depth (0–1, linear −5–5 octaves).
pub const TWIN_CORE_PARAM_FM_DEPTH: u32 = 5;
/// Twin Core trigger delay (0–1, linear 0–0.075 s).
pub const TWIN_CORE_PARAM_TRIGGER_DELAY: u32 = 6;
/// Twin Core wavefold harmonics (0–1).
pub const TWIN_CORE_PARAM_HARMONICS: u32 = 7;
/// Twin Core noise filter (0–1, exponential 20 Hz–0.45 × sample rate).
pub const TWIN_CORE_PARAM_NOISE_FILTER: u32 = 8;
/// Twin Core noise decay (0–1, exponential 0.002–20 s).
pub const TWIN_CORE_PARAM_NOISE_DECAY: u32 = 9;
/// Twin Core noise bias (0–1, linear −1–1).
pub const TWIN_CORE_PARAM_NOISE_BIAS: u32 = 10;
/// Twin Core output volume (0–1, linear 0–2).
pub const TWIN_CORE_PARAM_VOLUME: u32 = 11;
/// Twin Core body mode (float 0–2 rounded: low, mid, high; next trigger).
pub const TWIN_CORE_PARAM_BODY_MODE: u32 = 12;
/// Twin Core noise mode (float 0–2 rounded: lowpass, highpass, body; next trigger).
pub const TWIN_CORE_PARAM_NOISE_MODE: u32 = 13;
const TWIN_CORE_PARAM_COUNT: u32 = 14;
const DEFAULT_MASTER_GAIN: f32 = 0.25;

/// Number of stereo loop-mixer channels (see `gooey_engine_loop_*`).
pub const LOOP_CHANNEL_COUNT: u32 = crate::mixer::LOOP_CHANNEL_COUNT as u32;

/// Mixer graph source: the drum kit (kick/snare/hihat/tom summed).
pub const SOURCE_DRUMKIT: u32 = crate::mixer::graph::SOURCE_DRUMKIT;
/// Mixer graph source: the bass voice.
pub const SOURCE_BASS: u32 = crate::mixer::graph::SOURCE_BASS;
/// Mixer graph source: the polyphonic synth.
pub const SOURCE_POLYSYNTH: u32 = crate::mixer::graph::SOURCE_POLYSYNTH;
/// Mixer graph source: the granulator.
pub const SOURCE_GRANULATOR: u32 = crate::mixer::graph::SOURCE_GRANULATOR;
/// Mixer graph source: the stereo loop mixer.
pub const SOURCE_LOOPMIXER: u32 = crate::mixer::graph::SOURCE_LOOPMIXER;
/// First source ID reserved for registered sampler racks. Rack `n` uses
/// `SOURCE_SAMPLER_BASE + n`; only registered racks are routable.
pub const SOURCE_SAMPLER_BASE: u32 = crate::mixer::graph::SOURCE_SAMPLER_BASE;
/// First source ID reserved for registered multi-sample instruments. Instrument
/// `n` uses `SOURCE_PIANO_BASE + n`; only registered instruments are routable.
pub const SOURCE_PIANO_BASE: u32 = crate::mixer::graph::SOURCE_PIANO_BASE;
/// Dedicated chord-aware melody synth. This is appended after every sampler
/// and piano slot so all pre-existing source IDs remain stable.
pub const SOURCE_MELODY: u32 = crate::mixer::graph::SOURCE_MELODY;
/// Number of routable mixer graph sources.
pub const SOURCE_COUNT: u32 = crate::mixer::graph::SOURCE_COUNT as u32;
/// First note-loop synth source. Synth `n` uses `SOURCE_NOTE_SYNTH_BASE + n`.
pub const SOURCE_NOTE_SYNTH_BASE: u32 = crate::mixer::graph::SOURCE_NOTE_SYNTH_BASE;
/// Maximum number of note-loop synths per engine.
pub const NOTE_SYNTH_MAX: u32 = crate::mixer::graph::NOTE_SYNTH_SOURCE_COUNT as u32;
/// Largest note loop accepted by `gooey_live_control_synth_replace_loop`.
pub const GOOEY_NOTE_LOOP_MAX_EVENTS: u32 =
    crate::instruments::note_synth::NOTE_LOOP_MAX_EVENTS as u32;
/// First individually routed loop channel (clip column). Channel `n` uses
/// `SOURCE_LOOP_CHANNEL_BASE + n` once registered.
pub const SOURCE_LOOP_CHANNEL_BASE: u32 = crate::mixer::graph::SOURCE_LOOP_CHANNEL_BASE;

/// Maximum multi-sample instruments a host may register.
pub const PIANO_INSTRUMENT_MAX: u32 = MULTISAMPLE_INSTRUMENT_COUNT as u32;

/// Piano preset: the default voicing.
pub const PIANO_PRESET_DEFAULT: u32 = 0;
/// Piano preset: slower damper, stronger velocity response.
pub const PIANO_PRESET_SOFT: u32 = 1;
/// Piano preset: tighter damper, wider image.
pub const PIANO_PRESET_BRIGHT: u32 = 2;

/// Piano parameter: output level.
pub const PIANO_PARAM_VOLUME: u32 = 0;
/// Piano parameter: how strongly velocity scales amplitude within a layer.
pub const PIANO_PARAM_VELOCITY_TRACK: u32 = 1;
/// Piano parameter: damper speed. 0.0 is 0.0625x, 0.5 is the pack's authored
/// release (1.0x), and 1.0 is 4.0x.
pub const PIANO_PARAM_RELEASE: u32 = 2;
/// Piano parameter: stereo width, 0.5 being the recorded image.
pub const PIANO_PARAM_STEREO_WIDTH: u32 = 3;
/// Piano parameter: how much of the pack's recorded loudness spread between
/// velocity layers to keep. 1.0 is as recorded; lower level-matches the layers
/// so velocity chooses timbre without also choosing a 40 dB loudness gap.
pub const PIANO_PARAM_DYNAMIC_RANGE: u32 = 4;
/// Piano parameter: the designed pp-to-ff span that replaces the recorded
/// spread, 0.0 = 6 dB to 1.0 = 24 dB. Audible only as
/// `PIANO_PARAM_DYNAMIC_RANGE` comes down.
pub const PIANO_PARAM_VELOCITY_SPAN: u32 = 5;

/// Zone loop mode: play once to the end of the region.
pub const PIANO_LOOP_NONE: u32 = 0;
/// Zone loop mode: play once, ignoring note-off.
pub const PIANO_LOOP_ONE_SHOT: u32 = 1;
/// Zone loop mode: loop for the life of the voice.
pub const PIANO_LOOP_CONTINUOUS: u32 = 2;
/// Zone loop mode: loop while held, then play out past the loop end.
pub const PIANO_LOOP_SUSTAIN: u32 = 3;

// =============================================================================
// Preset blend constants
// =============================================================================

/// Kick preset: Tight - short, punchy kick with strong pitch envelope
pub const KICK_PRESET_TIGHT: u32 = 0;
/// Kick preset: Punch - mid-focused with click and resonant noise
pub const KICK_PRESET_PUNCH: u32 = 1;
/// Kick preset: Loose - longer decay, more punch, subtle pitch envelope
pub const KICK_PRESET_LOOSE: u32 = 2;
/// Kick preset: Dirt - higher frequency, more noise with high resonance
pub const KICK_PRESET_DIRT: u32 = 3;

/// Tom preset: Derp - punchy mid tom
pub const TOM_PRESET_DERP: u32 = 0;
/// Tom preset: Ring - high, long decay
pub const TOM_PRESET_RING: u32 = 1;
/// Tom preset: Brush - low, textured
pub const TOM_PRESET_BRUSH: u32 = 2;
/// Tom preset: Void - atmospheric, long
pub const TOM_PRESET_VOID: u32 = 3;

// =============================================================================
// Bass synth parameter constants
// =============================================================================

/// Bass parameter: base frequency (0-1 -> 30-200 Hz)
pub const BASS_PARAM_FREQUENCY: u32 = 0;
/// Bass parameter: sub sine level (0-1)
pub const BASS_PARAM_SUB_LEVEL: u32 = 1;
/// Bass parameter: main saw/square level (0-1)
pub const BASS_PARAM_OSC_LEVEL: u32 = 2;
/// Bass parameter: detuned layer level (0-1)
pub const BASS_PARAM_DETUNE_LEVEL: u32 = 3;
/// Bass parameter: detune spread (0-1 -> 0-30 cents)
pub const BASS_PARAM_DETUNE_AMOUNT: u32 = 4;
/// Bass parameter: oscillator shape - saw(0) to square(1)
pub const BASS_PARAM_OSC_SHAPE: u32 = 5;
/// Bass parameter: filter cutoff (0-1 -> 20-18000 Hz exp)
pub const BASS_PARAM_FILTER_CUTOFF: u32 = 6;
/// Bass parameter: filter resonance (0-1 -> 0.5-15.0 Q)
pub const BASS_PARAM_FILTER_RESONANCE: u32 = 7;
/// Bass parameter: filter envelope depth (0-1)
pub const BASS_PARAM_FILTER_ENV_AMOUNT: u32 = 8;
/// Bass parameter: filter envelope decay (0-1 -> 0.01-2.0s)
pub const BASS_PARAM_FILTER_ENV_DECAY: u32 = 9;
/// Bass parameter: filter envelope curve (0-1 -> 0.1-8.0)
pub const BASS_PARAM_FILTER_ENV_CURVE: u32 = 10;
/// Bass parameter: amplitude decay (0-1 -> 0.05-4.0s)
pub const BASS_PARAM_AMP_DECAY: u32 = 11;
/// Bass parameter: amplitude decay curve (0-1 -> 0.1-10.0)
pub const BASS_PARAM_AMP_DECAY_CURVE: u32 = 12;
/// Bass parameter: pre-filter overdrive/saturation (0-1)
pub const BASS_PARAM_OVERDRIVE: u32 = 13;
/// Bass parameter: master volume (0-1)
pub const BASS_PARAM_VOLUME: u32 = 14;
/// Bass parameter: tuning offset (0=−12 semitones, 0.5=neutral, 1=+12 semitones)
pub const BASS_PARAM_TUNING: u32 = 15;

// =============================================================================
// Granulator parameter constants
// =============================================================================
//
// All values are normalized 0.0-1.0. Mapping to internal units (ms, Hz, ratio)
// happens inside `Granulator`; see `src/instruments/granulator.rs`.

/// Granulator parameter: scan position into the loaded buffer (0=start, 1=end)
pub const GRANULATOR_PARAM_SCAN_POSITION: u32 = 0;
/// Granulator parameter: grain length (0-1 -> 5-3000 ms, quadratic curve)
pub const GRANULATOR_PARAM_GRAIN_LENGTH: u32 = 1;
/// Granulator parameter: spray / randomization of grain start (0-1 -> 0-10 s, cubic)
pub const GRANULATOR_PARAM_SPRAY: u32 = 2;
/// Granulator parameter: playback pitch (0-1 -> 0.25x-4x, exponential)
pub const GRANULATOR_PARAM_PITCH: u32 = 3;
/// Granulator parameter: density of grains per second (0-1 -> 0-80 g/s)
pub const GRANULATOR_PARAM_DENSITY: u32 = 4;
/// Granulator parameter: window shape / texture (0=soft, 1=hard)
pub const GRANULATOR_PARAM_TEXTURE: u32 = 5;
/// Granulator parameter: probability a grain plays in reverse (0=forward only, 1=reverse only)
pub const GRANULATOR_PARAM_DIRECTION: u32 = 6;
/// Granulator parameter: cloud duration after a trigger (0-1 -> 50-8000 ms, quadratic)
pub const GRANULATOR_PARAM_CLOUD_DURATION: u32 = 7;
/// Granulator parameter: output volume (0-1)
pub const GRANULATOR_PARAM_VOLUME: u32 = 8;
/// Granulator parameter: per-grain spawn-time jitter (0=periodic, 1=±100% of interval)
pub const GRANULATOR_PARAM_RANDOM_TIMING: u32 = 9;
/// Granulator parameter: per-grain random amplitude (0=uniform, 1=full random duck to 0)
pub const GRANULATOR_PARAM_RANDOM_AMP: u32 = 10;
/// Granulator parameter: output soft-saturation drive (0=clean, 1=heavy tanh)
pub const GRANULATOR_PARAM_DRIVE: u32 = 11;
/// Total number of granulator parameters
pub const GRANULATOR_PARAM_COUNT: u32 = 12;

/// Bass preset: Acid - TB-303-style, high resonance, short filter sweep
pub const BASS_PRESET_ACID: u32 = 0;
/// Bass preset: Sub - clean sub-bass, sine dominant
pub const BASS_PRESET_SUB: u32 = 1;
/// Bass preset: Reese - detuned saws, heavy overdrive
pub const BASS_PRESET_REESE: u32 = 2;
/// Bass preset: Stab - square wave, sharp filter, short decay
pub const BASS_PRESET_STAB: u32 = 3;

/// Sentinel value indicating no MIDI note is set for a step (use instrument's global frequency)
pub const STEP_NOTE_NONE: u8 = 255;

/// Snare preset: Tight - short, punchy snare
pub const SNARE_PRESET_TIGHT: u32 = 0;
/// Snare preset: Loose - longer decay, more body
pub const SNARE_PRESET_LOOSE: u32 = 1;
/// Snare preset: Hiss - noise-focused with phase modulation
pub const SNARE_PRESET_HISS: u32 = 2;
/// Snare preset: Smack - DS-style transient with SVF noise
pub const SNARE_PRESET_SMACK: u32 = 3;

/// Hi-hat preset: Short
pub const HIHAT_PRESET_SHORT: u32 = 0;
/// Hi-hat preset: Loose
pub const HIHAT_PRESET_LOOSE: u32 = 1;
/// Hi-hat preset: Dark
pub const HIHAT_PRESET_DARK: u32 = 2;
/// Hi-hat preset: Soft
pub const HIHAT_PRESET_SOFT: u32 = 3;

/// Blend corner: bottom-left (x=0, y=0)
pub const BLEND_CORNER_BOTTOM_LEFT: u32 = 0;
/// Blend corner: bottom-right (x=1, y=0)
pub const BLEND_CORNER_BOTTOM_RIGHT: u32 = 1;
/// Blend corner: top-left (x=0, y=1)
pub const BLEND_CORNER_TOP_LEFT: u32 = 2;
/// Blend corner: top-right (x=1, y=1)
pub const BLEND_CORNER_TOP_RIGHT: u32 = 3;

// =============================================================================
// Engine lifecycle
// =============================================================================

/// Allocation prefix kept separate from render-owned mutable DSP state. The C
/// pointer addresses `engine`, but render/free recover this prefix so shutdown
/// never has to borrow the live DSP graph merely to inspect lifecycle state.
#[repr(C)]
struct GooeyEngineAllocation {
    lifecycle: Arc<EngineLifecycle>,
    engine: GooeyEngine,
}

/// Counts callbacks between FFI entry and acquisition of their per-engine
/// render guard. It is static, so a callback registers before dereferencing
/// engine-owned storage; free waits for this short entry window before dropping
/// the allocation. Hosts must still stop initiating new callbacks before free.
static ENGINE_RENDER_ENTRANTS: AtomicUsize = AtomicUsize::new(0);

struct EngineRenderEntryGuard;

impl EngineRenderEntryGuard {
    fn enter() -> Self {
        ENGINE_RENDER_ENTRANTS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for EngineRenderEntryGuard {
    fn drop(&mut self) {
        ENGINE_RENDER_ENTRANTS.fetch_sub(1, Ordering::AcqRel);
    }
}

unsafe fn engine_allocation(engine: *mut GooeyEngine) -> *mut GooeyEngineAllocation {
    engine
        .cast::<u8>()
        .sub(std::mem::offset_of!(GooeyEngineAllocation, engine))
        .cast()
}

unsafe fn clone_engine_lifecycle(engine: *mut GooeyEngine) -> Arc<EngineLifecycle> {
    Arc::clone(&(*engine_allocation(engine)).lifecycle)
}

/// Create a new gooey engine
///
/// # Arguments
/// * `sample_rate` - Audio sample rate (e.g., 44100.0 or 48000.0)
///
/// # Returns
/// Pointer to a new GooeyEngine instance. Must be freed with `gooey_engine_free`.
///
/// # Safety
/// The returned pointer must be freed with `gooey_engine_free` to avoid memory leaks.
#[no_mangle]
pub extern "C" fn gooey_engine_new(sample_rate: f32) -> *mut GooeyEngine {
    let allocation = Box::new(GooeyEngineAllocation {
        lifecycle: EngineLifecycle::new(),
        engine: GooeyEngine::new(sample_rate),
    });
    let allocation = Box::into_raw(allocation);
    // SAFETY: the Box is now pinned at a stable address and is recovered only
    // by `gooey_engine_free` using the inverse offset calculation above.
    unsafe { std::ptr::addr_of_mut!((*allocation).engine) }
}

/// Free a gooey engine
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// After calling this function, the pointer is invalid and must not be used.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_free(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }
    let allocation = engine_allocation(engine);
    let lifecycle = Arc::clone(&(*allocation).lifecycle);
    lifecycle.begin_shutdown();
    while ENGINE_RENDER_ENTRANTS.load(Ordering::Acquire) != 0 || lifecycle.has_users() {
        std::thread::yield_now();
    }
    drop(Box::from_raw(allocation));
}

// =============================================================================
// Audio rendering
// =============================================================================

/// Number of interleaved output channels produced by `gooey_engine_render`.
/// The render buffer must hold `frames * GOOEY_OUTPUT_CHANNELS` floats.
pub const GOOEY_OUTPUT_CHANNELS: u32 = 2;

/// Render interleaved stereo audio into the provided buffer
///
/// This is the main audio callback function. Call this from your audio thread
/// to generate audio samples. Output is two-channel: the buffer holds `frames`
/// stereo frames laid out as interleaved `[left, right]` pairs, so the caller
/// must provide `frames * GOOEY_OUTPUT_CHANNELS` (`frames * 2`) floats. The
/// signal path is currently mono, so left and right are identical, but callers
/// should always treat the buffer as stereo.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `buffer` - Pointer to a buffer of floats to fill with interleaved L/R audio
/// * `frames` - Number of stereo frames to render
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - `buffer` must point to at least `frames * 2` floats of allocated memory
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_render(
    engine: *mut GooeyEngine,
    buffer: *mut f32,
    frames: u32,
) {
    if engine.is_null() || buffer.is_null() {
        return;
    }

    // Register in static storage before the first engine-pointer dereference.
    // Once `begin_render` succeeds, the per-engine active count protects the
    // allocation and this short-lived global entry guard can be released.
    let entry_guard = EngineRenderEntryGuard::enter();
    let buffer_slice = slice::from_raw_parts_mut(buffer, frames as usize * 2);
    let lifecycle = clone_engine_lifecycle(engine);
    let Some(_render_guard) = lifecycle.begin_render() else {
        buffer_slice.fill(0.0);
        return;
    };
    drop(entry_guard);
    let engine_ref = &mut *engine;

    // If engine is already in error state, output silence
    if engine_ref.error_occurred.load(Ordering::Relaxed) {
        for sample in buffer_slice.iter_mut() {
            *sample = 0.0;
        }
        return;
    }

    // Wrap render in catch_unwind to prevent panics from crossing the FFI boundary.
    // AssertUnwindSafe is sound here: after a panic we mark the engine as permanently
    // errored and never call render() on it again.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine_ref.render(buffer_slice);
    }));

    if let Err(panic_payload) = result {
        let msg = if let Some(s) = panic_payload.downcast_ref::<&str>() {
            format!("gooey: render panic: {}", s)
        } else if let Some(s) = panic_payload.downcast_ref::<String>() {
            format!("gooey: render panic: {}", s)
        } else {
            "gooey: render panic (unknown cause)".to_string()
        };

        let c_msg = CString::new(msg).unwrap_or_else(|_| {
            CString::new("gooey: render panic (message contained null byte)").unwrap()
        });
        let msg_ptr = c_msg.as_ptr();

        engine_ref.error_message = Some(c_msg);
        engine_ref.error_occurred.store(true, Ordering::Release);

        // Zero the output buffer (interleaved stereo: frames * 2 floats)
        let buffer_slice = slice::from_raw_parts_mut(buffer, frames as usize * 2);
        for sample in buffer_slice.iter_mut() {
            *sample = 0.0;
        }

        // Invoke error callback if registered
        if let Some(callback) = engine_ref.error_callback {
            callback(engine_ref.error_callback_context, msg_ptr);
        }
    }
}

// =============================================================================
// MIDI event output
// =============================================================================

/// Copies pending MIDI events into `out_events` and returns how many were written.
///
/// Events are cleared after draining — the caller gets each event exactly once.
/// Must be called from the audio thread, immediately after `gooey_engine_render()`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `out_events` - Pointer to a caller-allocated array of GooeyMidiEvent
/// * `max_events` - Capacity of the `out_events` array
///
/// # Returns
/// Number of events written (0 if none pending or on null input)
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - `out_events` must point to at least `max_events` elements of allocated memory
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_drain_midi_events(
    engine: *mut GooeyEngine,
    out_events: *mut GooeyMidiEvent,
    max_events: u32,
) -> u32 {
    if engine.is_null() || out_events.is_null() || max_events == 0 {
        return 0;
    }

    let engine_ref = &mut *engine;
    let count = engine_ref
        .pending_midi_events
        .len()
        .min(max_events as usize);

    if count > 0 {
        std::ptr::copy_nonoverlapping(engine_ref.pending_midi_events.as_ptr(), out_events, count);
        // Remove only the events that were copied; retain any overflow
        engine_ref.pending_midi_events.drain(..count);
    }

    count as u32
}

// =============================================================================
// Sequencer trigger control
// =============================================================================

/// Enable or disable note triggering from the internal sequencer.
///
/// When disabled (`enabled = false`):
/// - The sequencer still advances its position each render cycle (step tracking works)
/// - But the sequencer does NOT call instrument trigger functions or emit MIDI events
///
/// When enabled (`enabled = true`, the default):
/// - Normal behavior — sequencer triggers instruments on active steps
///
/// Use this to let the host's MIDI input drive the instruments instead
/// of the internal sequencer, while keeping position tracking intact.
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_sequencer_triggers_enabled(
    engine: *mut GooeyEngine,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }
    (*engine)
        .sequencer_triggers_enabled
        .store(enabled, Ordering::Release);
}

/// Query whether sequencer triggers are currently enabled.
///
/// Returns `true` if the engine pointer is null (safe default).
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`, or null
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_sequencer_triggers_enabled(
    engine: *const GooeyEngine,
) -> bool {
    if engine.is_null() {
        return true;
    }
    (*engine).sequencer_triggers_enabled.load(Ordering::Acquire)
}

// =============================================================================
// Error handling
// =============================================================================

/// Register an error callback
///
/// The callback will be invoked if a fatal error (e.g., panic) occurs during rendering.
/// It is called at most once, from the audio thread, immediately after the error.
/// After the callback fires, the engine is in a terminal error state and must be freed
/// with `gooey_engine_free` and recreated with `gooey_engine_new`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `context` - Opaque user pointer passed back to the callback (can be null)
/// * `callback` - C function pointer, or null to unregister
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - `context` must remain valid for the lifetime of the engine
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_error_callback(
    engine: *mut GooeyEngine,
    context: *mut c_void,
    callback: Option<extern "C" fn(*mut c_void, *const c_char)>,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    engine.error_callback = callback;
    engine.error_callback_context = context;
}

/// Check if the engine is in an error state
///
/// Returns true if a fatal error has occurred during rendering.
/// Once in an error state, the engine outputs silence and must be freed and recreated.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_has_error(engine: *const GooeyEngine) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine).error_occurred.load(Ordering::Relaxed)
}

/// Get the error message if the engine is in an error state
///
/// Returns a pointer to a null-terminated C string describing the error,
/// or null if no error has occurred. The string is owned by the engine
/// and remains valid until `gooey_engine_free` is called.
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - The returned string must not be freed by the caller
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_error_message(
    engine: *const GooeyEngine,
) -> *const c_char {
    if engine.is_null() {
        return std::ptr::null();
    }
    match &(*engine).error_message {
        Some(msg) => msg.as_ptr(),
        None => std::ptr::null(),
    }
}

// =============================================================================
// Channel instrument type swap
// =============================================================================

/// Reassign which synthesizer type runs on a given channel.
///
/// After calling this, the channel produces the new instrument's sound.
/// Resets synth DSP state for that channel (new instrument starts fresh).
/// Preserves channel-level state: gain, mute, solo, sequencer pattern, blend position,
/// and tuning. Selecting Resonator or Twin Core disables XY blending.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel slot index (0–4)
/// * `instrument_type` - Selectable instrument type (0–6)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_channel_instrument_type(
    engine: *mut GooeyEngine,
    channel: u32,
    instrument_type: u32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let sample_rate = engine.sample_rate;
    let Some(voice) = engine.voice_mut(channel as usize) else {
        return;
    };

    // No-op if already the requested type
    if voice.instrument.instrument_type() == instrument_type {
        return;
    }

    let tuning = voice.instrument.tuning_target();
    let mut new_instrument = match instrument_type {
        INSTRUMENT_KICK => ChannelInstrument::Kick(KickDrum::new(sample_rate)),
        INSTRUMENT_SNARE => ChannelInstrument::Snare(SnareDrum::new(sample_rate)),
        INSTRUMENT_HIHAT => ChannelInstrument::HiHat(HiHat2::new(sample_rate)),
        INSTRUMENT_TOM => ChannelInstrument::Tom(Tom2::new(sample_rate)),
        INSTRUMENT_BASS => ChannelInstrument::Bass(BassSynth::new(sample_rate)),
        INSTRUMENT_RESONATOR => ChannelInstrument::Resonator(PercussionEngine::with_selection(
            sample_rate,
            PercussionEngineKind::RoutingMatrix,
            PercussionPreset::Kick,
        )),
        INSTRUMENT_TWIN_CORE => ChannelInstrument::TwinCore(PercussionEngine::with_selection(
            sample_rate,
            PercussionEngineKind::TwinCore,
            PercussionPreset::Kick,
        )),
        _ => return,
    };

    new_instrument.set_tuning(tuning);
    voice.instrument = new_instrument;
    voice.blender = ChannelBlender::default_for_type(instrument_type);
    voice.blend_corner_presets = ChannelBlender::default_corner_preset_ids(instrument_type);
    // Param indices mean different things per instrument type.
    voice.param_locks = [None; CHANNEL_PARAM_LOCK_CAPACITY];
    voice.saved_global_freq = None;
    if matches!(instrument_type, INSTRUMENT_RESONATOR | INSTRUMENT_TWIN_CORE) {
        voice.blend_enabled = false;
    }

    // If blend is enabled, re-apply position with the new blender
    voice.restore_blend();
    // channel gain, mute, solo, sequencer pattern all preserved on the voice
}

/// Returns the current instrument type for a channel.
///
/// Default mapping: channel N has instrument_type N.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel slot index (0–4)
///
/// # Returns
/// Instrument type (0–6),
/// or 0xFFFFFFFF if invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_channel_instrument_type(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    if engine.is_null() {
        return 0xFFFFFFFF;
    }
    let engine = &*engine;
    match engine.voice(channel as usize) {
        Some(voice) => voice.instrument.instrument_type(),
        None => 0xFFFFFFFF,
    }
}

/// Load one of the five factory percussion presets on a Resonator or Twin Core
/// channel. Clears parameter locks while preserving the strip and its tuning.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_channel_preset(
    engine: *mut GooeyEngine,
    channel: u32,
    preset: u32,
) -> bool {
    let Some(preset) = percussion_preset(preset) else {
        return false;
    };
    let Some(voice) = engine.as_mut().and_then(|e| e.voice_mut(channel as usize)) else {
        return false;
    };
    let tuning = voice.instrument.tuning_target();
    match &mut voice.instrument {
        ChannelInstrument::Resonator(p) | ChannelInstrument::TwinCore(p) => {
            p.select_preset(preset);
            voice.instrument.set_tuning(tuning);
            voice.param_locks = [None; CHANNEL_PARAM_LOCK_CAPACITY];
            voice.saved_global_freq = None;
            true
        }
        _ => false,
    }
}

/// Current factory preset ID, or `UINT32_MAX` for other types/invalid channels.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_channel_preset(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|e| e.voice(channel as usize))
        .and_then(|v| match &v.instrument {
            ChannelInstrument::Resonator(p) | ChannelInstrument::TwinCore(p) => {
                Some(p.preset() as u32)
            }
            _ => None,
        })
        .unwrap_or(u32::MAX)
}

/// Set a parameter on a channel's instrument, regardless of what synth type it holds.
///
/// Parameter index meaning depends on the channel's current instrument type.
/// For kick: param 0=frequency, 1=punch, etc. (same as `gooey_engine_set_kick_param`)
/// For snare: param 0=frequency, 1=decay, etc. (same as `gooey_engine_set_snare_param`)
/// For hihat: param 0=pitch, 1=decay, etc. (same as `gooey_engine_set_hihat_param`)
/// For tom: param 0=tune, 1=bend, etc. (same as `gooey_engine_set_tom_param`)
///
/// Values set here are overwritten by the next preset blend unless the
/// parameter is locked with `gooey_engine_set_channel_param_lock`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel index (0-3)
/// * `param` - Parameter index (meaning depends on instrument type)
/// * `value` - Parameter value (0-1 normalized)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_channel_param(
    engine: *mut GooeyEngine,
    channel: u32,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(voice) = engine.voice_mut(channel as usize) {
        voice.instrument.set_param(param, value);
    }
}

/// Read a parameter on a channel's instrument, in the same normalized form
/// used by `gooey_engine_set_channel_param`.
///
/// Returns the locked value if the parameter is locked, otherwise the current
/// target (e.g. the blended value). Unlike `gooey_engine_get_kick_param` and
/// friends, this reaches any channel, not just the first of a type.
///
/// # Returns
/// The parameter value, or `NaN` if `engine` is null, `channel` is out of
/// range, or `param` is not valid for the channel's instrument type.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_channel_param(
    engine: *const GooeyEngine,
    channel: u32,
    param: u32,
) -> f32 {
    let Some(voice) = engine.as_ref().and_then(|e| e.voice(channel as usize)) else {
        return f32::NAN;
    };
    voice
        .param_locks
        .get(param as usize)
        .copied()
        .flatten()
        .unwrap_or_else(|| voice.instrument.get_param(param))
}

/// Lock a channel parameter to `value` so preset blending cannot overwrite it.
///
/// The value is applied immediately (smoothed, like
/// `gooey_engine_set_channel_param`) and re-applied after every blend: XY
/// moves, per-step and channel blends on sequencer triggers, and bass preset
/// loads. LFO modulation still applies on top of a locked value. Changing the
/// channel's instrument type clears its locks. Invalid params are ignored.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel index
/// * `param` - Parameter index (meaning depends on instrument type)
/// * `value` - Parameter value (0-1 normalized)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_channel_param_lock(
    engine: *mut GooeyEngine,
    channel: u32,
    param: u32,
    value: f32,
) {
    let Some(voice) = engine.as_mut().and_then(|e| e.voice_mut(channel as usize)) else {
        return;
    };
    if !value.is_finite() || !voice.instrument.get_param(param).is_finite() {
        return;
    }
    let value = match voice.instrument.instrument_type() {
        INSTRUMENT_RESONATOR => value.clamp(0.0, 1.0),
        INSTRUMENT_TWIN_CORE if param >= TWIN_CORE_PARAM_BODY_MODE => value.round().clamp(0.0, 2.0),
        INSTRUMENT_TWIN_CORE => value.clamp(0.0, 1.0),
        _ => value,
    };
    let Some(lock) = voice.param_locks.get_mut(param as usize) else {
        return;
    };
    *lock = Some(value);
    voice.instrument.set_param(param, value);
}

/// Remove a channel parameter lock and restore the parameter to the current
/// blended value (other locks on the channel are respected). With blend
/// disabled the parameter keeps its current value.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clear_channel_param_lock(
    engine: *mut GooeyEngine,
    channel: u32,
    param: u32,
) {
    let Some(voice) = engine.as_mut().and_then(|e| e.voice_mut(channel as usize)) else {
        return;
    };
    let Some(lock) = voice.param_locks.get_mut(param as usize) else {
        return;
    };
    if lock.take().is_some() {
        voice.restore_blend();
    }
}

/// Remove every parameter lock on a channel and re-apply its blend.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clear_channel_param_locks(
    engine: *mut GooeyEngine,
    channel: u32,
) {
    let Some(voice) = engine.as_mut().and_then(|e| e.voice_mut(channel as usize)) else {
        return;
    };
    if voice.param_locks.iter().any(Option::is_some) {
        voice.param_locks = [None; CHANNEL_PARAM_LOCK_CAPACITY];
        voice.restore_blend();
    }
}

/// Returns whether a channel parameter is locked. `false` for a null engine
/// or out-of-range channel/param.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_channel_param_is_locked(
    engine: *const GooeyEngine,
    channel: u32,
    param: u32,
) -> bool {
    engine
        .as_ref()
        .and_then(|e| e.voice(channel as usize))
        .and_then(|v| v.param_locks.get(param as usize))
        .is_some_and(Option::is_some)
}

/// Set the tuning offset for a channel (0.0 = −12 semitones, 0.5 = neutral, 1.0 = +12 semitones).
///
/// This is a convenience function that dispatches to the correct tuning parameter
/// for whatever instrument type is currently loaded on the channel.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_channel_tuning(
    engine: *mut GooeyEngine,
    channel: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let Some(voice) = engine.voice_mut(channel as usize) else {
        return;
    };
    voice.instrument.set_tuning(value);
}

/// Get the current tuning value for a channel (0.0–1.0).
///
/// Returns 0.5 (neutral) if the channel index is out of range or engine is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_channel_tuning(
    engine: *const GooeyEngine,
    channel: u32,
) -> f32 {
    if engine.is_null() {
        return 0.5;
    }
    let engine = &*engine;
    match engine.voice(channel as usize) {
        Some(voice) => voice.instrument.get_tuning(),
        None => 0.5,
    }
}

/// Trigger a specific channel (regardless of what instrument type it holds).
///
/// The trigger will be processed on the next call to `gooey_engine_render`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel index (0-3)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_trigger_channel(engine: *mut GooeyEngine, channel: u32) {
    gooey_engine_trigger_channel_with_velocity(engine, channel, 1.0);
}

/// Trigger a specific channel with velocity.
///
/// The trigger will be processed on the next call to `gooey_engine_render`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `channel` - Channel index (0-3)
/// * `velocity` - Velocity from 0.0 (softest) to 1.0 (hardest)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_trigger_channel_with_velocity(
    engine: *mut GooeyEngine,
    channel: u32,
    velocity: f32,
) {
    if let Some(engine) = engine.as_ref() {
        if let Some(voice) = engine.voice(channel as usize) {
            let vel_clamped = velocity.clamp(0.0, 1.0);
            voice
                .trigger_velocity
                .store(vel_clamped.to_bits(), Ordering::Release);
            voice.trigger_pending.store(true, Ordering::Release);
        }
    }
}

// =============================================================================
// Instrument triggering
// =============================================================================

/// Trigger any instrument manually by ID with velocity
///
/// Use this for manual triggering with velocity sensitivity (e.g., velocity-sensitive pads, MIDI input).
/// The trigger will be processed on the next call to `gooey_engine_render`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `velocity` - Velocity from 0.0 (softest) to 1.0 (hardest)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_trigger_instrument_with_velocity(
    engine: *mut GooeyEngine,
    instrument: u32,
    velocity: f32,
) {
    if let Some(engine) = engine.as_ref() {
        if let Some(voice) = engine.voice(instrument as usize) {
            let vel_clamped = velocity.clamp(0.0, 1.0);
            voice
                .trigger_velocity
                .store(vel_clamped.to_bits(), Ordering::Release);
            voice.trigger_pending.store(true, Ordering::Release);
        }
    }
}

/// Trigger any instrument manually by ID at full velocity
///
/// Use this for manual triggering outside of the sequencer (e.g., user tap).
/// The trigger will be processed on the next call to `gooey_engine_render`.
/// For velocity-sensitive triggering, use `gooey_engine_trigger_instrument_with_velocity`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_trigger_instrument(
    engine: *mut GooeyEngine,
    instrument: u32,
) {
    gooey_engine_trigger_instrument_with_velocity(engine, instrument, 1.0);
}

// =============================================================================
// Per-channel peak metering
// =============================================================================

/// Read per-channel peak amplitudes since the last call and reset them to zero.
///
/// Each value represents the maximum absolute amplitude seen on that channel
/// since the previous call. Useful for driving UI level meters.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `out_peaks` - Pointer to a float buffer to receive peak values (0.0–1.0+)
/// * `count` - Number of channels to read (clamped to NUM_INSTRUMENTS)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
/// `out_peaks` must point to a buffer of at least `count` floats.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_channel_peaks(
    engine: *mut GooeyEngine,
    out_peaks: *mut f32,
    count: u32,
) {
    if let Some(engine) = engine.as_ref() {
        let n = (count as usize).min(NUM_INSTRUMENTS);
        for (i, voice) in engine.voices_iter().take(n).enumerate() {
            let bits = voice.peak.swap(0.0_f32.to_bits(), Ordering::Relaxed);
            *out_peaks.add(i) = f32::from_bits(bits);
        }
    }
}

/// Trigger the kick drum manually (legacy function, prefer `gooey_engine_trigger_instrument`)
///
/// Use this for manual triggering outside of the sequencer (e.g., user tap).
/// The trigger will be processed on the next call to `gooey_engine_render`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_trigger_kick(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_ref() {
        if let Some(voice) = engine.voice(INSTRUMENT_KICK as usize) {
            voice.trigger_pending.store(true, Ordering::Release);
        }
    }
}

/// Set a kick drum parameter
///
/// All parameters are automatically smoothed to prevent clicks/pops.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see KICK_PARAM_* constants)
/// * `value` - Parameter value (range depends on parameter)
///
/// # Parameter indices and ranges
/// All values are normalized 0-1; the mapped range is noted in parentheses.
/// - 0 (FREQUENCY): 30-120 Hz
/// - 1 (PUNCH)
/// - 2 (SUB)
/// - 3 (CLICK)
/// - 4 (DECAY): 0.01-4.0 seconds
/// - 5 (PITCH_ENVELOPE)
/// - 6 (VOLUME)
/// - 7 (TUNING): −12 to +12 semitones, 0.5 = neutral
/// - 8 (PITCH_ENVELOPE_CURVE): 0.1-4.0
/// - 9 (PITCH_START_RATIO): 1.0-10.0x
/// - 10 (PHASE_MOD_AMOUNT)
/// - 11 (NOISE_AMOUNT)
/// - 12 (NOISE_CUTOFF): 20-10000 Hz
/// - 13 (NOISE_RESONANCE): 0.0-5.0
/// - 14 (OVERDRIVE)
/// - 15 (FEEDBACK_AMOUNT)
/// - 16 (FEEDBACK_CUTOFF): 200-4000 Hz
/// - 17 (AMP_DECAY): 0.0-4.0 seconds
/// - 18 (AMP_DECAY_CURVE): 0.1-10.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_kick_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(instr) = engine.instrument_by_type_mut(INSTRUMENT_KICK) {
        instr.set_param(param, value);
    }
}

/// Read a kick drum parameter in the same normalized form used by
/// `gooey_engine_set_kick_param`.
///
/// Returns the most-recently-set target value (not the in-flight smoothed sample),
/// so set→get round-trips exactly. Use this to capture mutations applied by
/// randomize/mutate flows for snapshot/undo.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see KICK_PARAM_* constants)
///
/// # Returns
/// The current parameter value, or `f32::NAN` if `engine` is null, the kick
/// channel is missing, or `param` is unrecognized. Note that
/// `KICK_PARAM_PITCH_ENVELOPE` reports the value set via the setter; it only
/// takes audible effect at the next trigger.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_kick_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    if engine.is_null() {
        return f32::NAN;
    }
    let engine = &*engine;
    match engine.instrument_by_type(INSTRUMENT_KICK) {
        Some(instr) => instr.get_param(param),
        None => f32::NAN,
    }
}

/// Set a hi-hat parameter
///
/// All parameters are automatically smoothed to prevent clicks/pops.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see HIHAT_PARAM_* constants)
/// * `value` - Parameter value (range depends on parameter)
///
/// # Parameter indices and ranges
/// - 0 (PITCH): 0-1 normalized
/// - 1 (DECAY): 0-1 normalized
/// - 2 (ATTACK): 0-1 normalized
/// - 3 (TONE): 0-1 normalized
/// - 4 (VOLUME): 0-1 normalized
/// - 5 (TUNING): 0-1 (0.5 = neutral)
/// - 6 (NOISE_COLOR): discrete, rounded (0 = white, 1 = pink)
/// - 7 (FILTER_SLOPE): discrete, rounded (0 = 12 dB/oct, 1 = 24 dB/oct)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_hihat_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(instr) = engine.instrument_by_type_mut(INSTRUMENT_HIHAT) {
        instr.set_param(param, value);
    }
}

/// Read a hi-hat parameter in the same normalized form used by
/// `gooey_engine_set_hihat_param`.
///
/// Returns the most-recently-set target value (not the in-flight smoothed sample),
/// so set→get round-trips exactly.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see HIHAT_PARAM_* constants)
///
/// # Returns
/// The current parameter value, or `f32::NAN` if `engine` is null, the hi-hat
/// channel is missing, or `param` is unrecognized.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_hihat_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    if engine.is_null() {
        return f32::NAN;
    }
    let engine = &*engine;
    match engine.instrument_by_type(INSTRUMENT_HIHAT) {
        Some(instr) => instr.get_param(param),
        None => f32::NAN,
    }
}

/// Set a snare drum parameter
///
/// All parameters are automatically smoothed to prevent clicks/pops.
/// All parameters use normalized 0-1 range.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see SNARE_PARAM_* constants)
/// * `value` - Parameter value (0-1 normalized)
///
/// # Parameter indices and ranges (all 0-1 normalized)
/// - 0 (FREQUENCY): 0-1 → 100-600 Hz
/// - 1 (DECAY): 0-1 → 0.05-3.5 seconds
/// - 2 (BRIGHTNESS): 0-1
/// - 3 (VOLUME): 0-1
/// - 4 (TONAL): 0-1
/// - 5 (NOISE): 0-1
/// - 6 (PITCH_DROP): 0-1
/// - 7 (TONAL_DECAY): 0-1 → 0-3.5s
/// - 8 (NOISE_DECAY): 0-1 → 0-3.5s
/// - 9 (NOISE_TAIL_DECAY): 0-1 → 0-3.5s
/// - 10 (FILTER_CUTOFF): 0-1 → 100-10000 Hz
/// - 11 (FILTER_RESONANCE): 0-1 → 0.5-10.0
/// - 12 (FILTER_TYPE): 0-3 (LP/BP/HP/notch)
/// - 13 (XFADE): 0-1
/// - 14 (PHASE_MOD_AMOUNT): 0-1
/// - 15 (OVERDRIVE): 0-1
/// - 16 (AMP_DECAY): 0-1 → 0-4.0s
/// - 17 (AMP_DECAY_CURVE): 0-1 → 0.1-10.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_snare_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(instr) = engine.instrument_by_type_mut(INSTRUMENT_SNARE) {
        instr.set_param(param, value);
    }
}

/// Read a snare drum parameter in the same normalized form used by
/// `gooey_engine_set_snare_param`.
///
/// Returns the most-recently-set target value (not the in-flight smoothed sample),
/// so set→get round-trips exactly. `SNARE_PARAM_FILTER_TYPE` is reported as the
/// raw 0-3 enum value cast to `f32`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see SNARE_PARAM_* constants)
///
/// # Returns
/// The current parameter value, or `f32::NAN` if `engine` is null, the snare
/// channel is missing, or `param` is unrecognized.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_snare_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    if engine.is_null() {
        return f32::NAN;
    }
    let engine = &*engine;
    match engine.instrument_by_type(INSTRUMENT_SNARE) {
        Some(instr) => instr.get_param(param),
        None => f32::NAN,
    }
}

/// Set a tom drum parameter
///
/// All parameters use normalized 0-1 range. Values are internally scaled
/// to Tom2's 0-100 range.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see TOM_PARAM_* constants)
/// * `value` - Parameter value (0-1 normalized)
///
/// # Parameter indices and ranges (all 0-1 normalized → 0-100 internal)
/// - 0 (TUNE): 0-1 → 0-100 (maps to 40-600 Hz)
/// - 1 (BEND): 0-1 → 0-100 (pitch envelope depth)
/// - 2 (TONE): 0-1 → 0-100 (mix control)
/// - 3 (COLOR): 0-1 → 0-100 (noise rate / filter cutoff)
/// - 4 (DECAY): 0-1 → 0-100 (maps to 0.5-4000ms)
/// - 5 (MEMBRANE): 0-1 → 0-100 (resonator mix)
/// - 6 (MEMBRANE_Q): 0-1 → 0-100 (resonator Q scale)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_tom_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(instr) = engine.instrument_by_type_mut(INSTRUMENT_TOM) {
        instr.set_param(param, value);
    }
}

/// Read a tom drum parameter in the same normalized form used by
/// `gooey_engine_set_tom_param`.
///
/// Tom2 stores parameters 0-7 internally on a 0-100 scale; the getter
/// renormalizes back to 0-1 to match the setter contract. `TOM_PARAM_TUNING`
/// (param 8) is the exception: it's already 0-1 in both directions.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see TOM_PARAM_* constants)
///
/// # Returns
/// The current parameter value, or `f32::NAN` if `engine` is null, the tom
/// channel is missing, or `param` is unrecognized.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_tom_param(engine: *const GooeyEngine, param: u32) -> f32 {
    if engine.is_null() {
        return f32::NAN;
    }
    let engine = &*engine;
    match engine.instrument_by_type(INSTRUMENT_TOM) {
        Some(instr) => instr.get_param(param),
        None => f32::NAN,
    }
}

/// Set a bass synth parameter
///
/// All parameters use normalized 0-1 range. Values are internally scaled.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `param` - Parameter index (see BASS_PARAM_* constants)
/// * `value` - Parameter value (0.0-1.0 normalized)
///
/// # Parameter indices and ranges
/// - 0 (FREQUENCY): 0-1 → 30-200 Hz
/// - 1 (SUB_LEVEL): 0-1
/// - 2 (OSC_LEVEL): 0-1
/// - 3 (DETUNE_LEVEL): 0-1
/// - 4 (DETUNE_AMOUNT): 0-1 → 0-30 cents
/// - 5 (OSC_SHAPE): 0-1 (saw to square)
/// - 6 (FILTER_CUTOFF): 0-1 → 20-18000 Hz exp
/// - 7 (FILTER_RESONANCE): 0-1 → 0.5-15.0 Q
/// - 8 (FILTER_ENV_AMOUNT): 0-1
/// - 9 (FILTER_ENV_DECAY): 0-1 → 0.01-2.0s
/// - 10 (FILTER_ENV_CURVE): 0-1 → 0.1-8.0
/// - 11 (AMP_DECAY): 0-1 → 0.05-4.0s
/// - 12 (AMP_DECAY_CURVE): 0-1 → 0.1-10.0
/// - 13 (OVERDRIVE): 0-1
/// - 14 (VOLUME): 0-1
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_bass_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(instr) = engine.instrument_by_type_mut(INSTRUMENT_BASS) {
        instr.set_param(param, value);
    }
}

/// Load a bass preset, setting all bass parameters to the preset's values.
///
/// This directly applies the preset's parameter values to the bass instrument
/// without requiring the blend system.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `preset_id` - Preset ID (BASS_PRESET_ACID, BASS_PRESET_SUB, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_load_bass_preset(engine: *mut GooeyEngine, preset_id: u32) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(config) = GooeyEngine::bass_preset_by_id(preset_id) {
        if let Some(voice) = engine
            .voices_iter_mut()
            .find(|v| v.instrument.instrument_type() == INSTRUMENT_BASS)
        {
            if let ChannelInstrument::Bass(bass) = &mut voice.instrument {
                bass.set_config(config);
            }
            voice.apply_param_locks();
        }
    }
}

// =============================================================================
// Global effects control
// =============================================================================

/// Set a parameter on a global effect
///
/// This provides a generic interface for controlling any global effect's parameters.
/// Use effect ID constants (EFFECT_LOWPASS_FILTER, etc.) and corresponding parameter
/// constants (FILTER_PARAM_CUTOFF, FILTER_PARAM_RESONANCE, etc.).
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `effect` - Effect ID (see EFFECT_* constants)
/// * `param` - Parameter ID (depends on effect type, see *_PARAM_* constants)
/// * `value` - Parameter value (range depends on parameter)
///
/// # Effect and Parameter Reference
/// - EFFECT_LOWPASS_FILTER (0):
///   - FILTER_PARAM_CUTOFF (0): 20-20000 Hz
///   - FILTER_PARAM_RESONANCE (1): 0.0-0.95
/// - EFFECT_DELAY (1):
///   - DELAY_PARAM_TIMING (0): DELAY_TIMING_* constant (0-8)
///   - DELAY_PARAM_FEEDBACK (1): 0.0-0.95
///   - DELAY_PARAM_MIX (2): 0.0-1.0
///   - DELAY_PARAM_FILTER_CUTOFF (3): 20-20000 Hz
///   - DELAY_PARAM_PINGPONG (4): 0.0 = off, >= 0.5 = on
/// - EFFECT_SATURATION (2):
///   - SATURATION_PARAM_DRIVE (0): 0.0-1.0
///   - SATURATION_PARAM_WARMTH (1): 0.0-1.0
///   - SATURATION_PARAM_MIX (2): 0.0-1.0
/// - EFFECT_COMPRESSOR (3):
///   - COMPRESSOR_PARAM_THRESHOLD (0): -60.0 to 0.0 dB
///   - COMPRESSOR_PARAM_RATIO (1): 1.0-20.0
///   - COMPRESSOR_PARAM_ATTACK (2): 0.1-100.0 ms
///   - COMPRESSOR_PARAM_RELEASE (3): 5.0-1000.0 ms
///   - COMPRESSOR_PARAM_MIX (4): 0.0-1.0
/// - EFFECT_LIMITER (5):
///   - LIMITER_PARAM_THRESHOLD (0): 0.001-1.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_global_effect_param(
    engine: *mut GooeyEngine,
    effect: u32,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }

    (*engine).set_global_effect_param(effect, param, value);
}

/// Get a parameter value from a global effect
///
/// This provides a generic interface for reading any global effect's parameters.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `effect` - Effect ID (see EFFECT_* constants)
/// * `param` - Parameter ID (depends on effect type)
///
/// # Returns
/// The current parameter value, or -1.0 if the effect or parameter is invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_global_effect_param(
    engine: *mut GooeyEngine,
    effect: u32,
    param: u32,
) -> f32 {
    if engine.is_null() {
        return -1.0;
    }

    (*engine).global_effect_param(effect, param)
}

/// Enable or disable a global effect
///
/// When disabled, the effect is bypassed and does not process audio.
/// This is useful for A/B comparison or saving CPU when an effect is not needed.
/// Saturation, compressor, and limiter are disabled by default.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `effect` - Effect ID (see EFFECT_* constants)
/// * `enabled` - Whether the effect should be active
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_global_effect_enabled(
    engine: *mut GooeyEngine,
    effect: u32,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;

    match effect {
        EFFECT_LOWPASS_FILTER => engine.lowpass_filter_enabled = enabled,
        EFFECT_DELAY => engine.delay_enabled = enabled,
        EFFECT_SATURATION => engine.saturation_enabled = enabled,
        EFFECT_COMPRESSOR => engine.compressor_enabled = enabled,
        EFFECT_TILT_FILTER => engine.tilt_filter_enabled = enabled,
        EFFECT_LIMITER => engine
            .limiter_mix
            .set_target(if enabled { 1.0 } else { 0.0 }),
        EFFECT_REVERB => engine.reverb_enabled = enabled,
        EFFECT_PLATE_REVERB => engine.plate_reverb_enabled = enabled,
        EFFECT_WAVESHAPER => engine.waveshaper_enabled = enabled,
        EFFECT_FEEDBACK_WAVESHAPER => engine.feedback_waveshaper_enabled = enabled,
        _ => {} // Unknown effect, ignore
    }
}

/// Check if a global effect is enabled
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `effect` - Effect ID (see EFFECT_* constants)
///
/// # Returns
/// `true` if the effect is enabled, `false` if disabled or if the effect ID is invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_global_effect_enabled(
    engine: *mut GooeyEngine,
    effect: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }

    let engine = &*engine;

    match effect {
        EFFECT_LOWPASS_FILTER => engine.lowpass_filter_enabled,
        EFFECT_DELAY => engine.delay_enabled,
        EFFECT_SATURATION => engine.saturation_enabled,
        EFFECT_COMPRESSOR => engine.compressor_enabled,
        EFFECT_TILT_FILTER => engine.tilt_filter_enabled,
        EFFECT_LIMITER => engine.limiter_mix.target() >= 0.5,
        EFFECT_REVERB => engine.reverb_enabled,
        EFFECT_PLATE_REVERB => engine.plate_reverb_enabled,
        EFFECT_WAVESHAPER => engine.waveshaper_enabled,
        EFFECT_FEEDBACK_WAVESHAPER => engine.feedback_waveshaper_enabled,
        _ => false, // Unknown effect
    }
}

// =============================================================================
// Compressor sidechain control
// =============================================================================

/// Set the compressor sidechain source instrument
///
/// When set to an instrument (INSTRUMENT_KICK, INSTRUMENT_SNARE, INSTRUMENT_HIHAT,
/// INSTRUMENT_TOM), the compressor's envelope follower tracks that instrument's output
/// while gain reduction is applied to the full mix. This enables techniques like
/// kick-driven ducking.
///
/// Use COMPRESSOR_SIDECHAIN_NONE (0xFFFFFFFF) to use the main mix as input (default).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_compressor_sidechain(
    engine: *mut GooeyEngine,
    instrument: u32,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.compressor_sidechain = instrument;
}

/// Get the current compressor sidechain source
///
/// # Returns
/// An INSTRUMENT_* constant, or COMPRESSOR_SIDECHAIN_NONE if using the main mix
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_compressor_sidechain(engine: *mut GooeyEngine) -> u32 {
    if engine.is_null() {
        return COMPRESSOR_SIDECHAIN_NONE;
    }

    let engine = &*engine;
    engine.compressor_sidechain
}

// =============================================================================
// Master gain
// =============================================================================

/// Set the master output gain.
///
/// This gain is applied to the complete instrument sum before global effects.
/// It is smoothed over 30ms to prevent clicks.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `gain` - Linear gain, clamped to 0.0-2.0. The default is 0.25.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_master_gain(engine: *mut GooeyEngine, gain: f32) {
    if engine.is_null() || !gain.is_finite() {
        return;
    }
    (*engine).master_gain.set_target(gain);
}

/// Get the current master output gain target.
///
/// # Returns
/// The current linear gain target, or 0.25 if `engine` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_master_gain(engine: *const GooeyEngine) -> f32 {
    if engine.is_null() {
        return DEFAULT_MASTER_GAIN;
    }
    (*engine).master_gain.target()
}

// =============================================================================
// Opt-in final output stage and telemetry
// =============================================================================

/// Enable or disable the final output stage.
///
/// Disabled is the backward-compatible default. When enabled, the live
/// metronome is summed after tonal effects, then final gain is applied, and the
/// existing optional limiter runs last. Topology changes are smoothed.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_final_output_enabled(
    engine: *mut GooeyEngine,
    enabled: bool,
) {
    if let Some(engine) = engine.as_mut() {
        engine
            .final_output_mix
            .set_target(if enabled { 1.0 } else { 0.0 });
    }
}

/// Return the requested final-output enable state, or false for a null engine.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_final_output_enabled(engine: *const GooeyEngine) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.final_output_mix.target() >= 0.5)
}

/// Set opt-in final linear gain. Finite values clamp to 0.0–4.0 and are
/// smoothed; non-finite values are ignored. The default is unity.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_final_output_gain(engine: *mut GooeyEngine, gain: f32) {
    if !gain.is_finite() {
        return;
    }
    if let Some(engine) = engine.as_mut() {
        engine.final_output_gain.set_target(gain);
    }
}

/// Return the requested final linear gain, or 1.0 for a null engine.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_final_output_gain(engine: *const GooeyEngine) -> f32 {
    engine
        .as_ref()
        .map_or(1.0, |engine| engine.final_output_gain.target())
}

/// Atomically read and reset the largest absolute sample emitted since the
/// previous call. Returns zero for a null engine.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_take_final_output_peak(engine: *const GooeyEngine) -> f32 {
    engine.as_ref().map_or(0.0, |engine| {
        f32::from_bits(
            engine
                .final_output_peak
                .swap(0.0_f32.to_bits(), Ordering::Relaxed),
        )
    })
}

/// Atomically read and reset the number of rendered stereo frames whose
/// selected pre-limiter signal exceeded full scale on either channel. A frame
/// is counted once even when both channels overload. Returns zero for null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_take_final_output_overload_frames(
    engine: *const GooeyEngine,
) -> u64 {
    engine.as_ref().map_or(0, |engine| {
        engine
            .final_output_overload_frames
            .swap(0, Ordering::Relaxed)
    })
}

// =============================================================================
// Output scope
// =============================================================================

/// Number of min/max bins held by the output scope. Each bin spans
/// `round(sample_rate / OUTPUT_SCOPE_POINT_COUNT)` frames, so the full scope
/// covers about one second of audio.
pub const OUTPUT_SCOPE_POINT_COUNT: u32 = 1024;

/// Copy the newest min/max waveform bins of the post-limiter master output.
///
/// Each rendered frame is downmixed to mono (`(l + r) * 0.5`, clamped to ±1;
/// non-finite frames count as 0) and folded into a bin of
/// `round(sample_rate / OUTPUT_SCOPE_POINT_COUNT)` frames. Silence still
/// publishes `{0, 0}` bins so the display keeps scrolling. Offline bounce does
/// not feed the scope.
///
/// Writes the newest `min(count, OUTPUT_SCOPE_POINT_COUNT)` bins into
/// `out_min` / `out_max`, oldest first. If fewer bins have been published than
/// requested, the front is padded with 0.0.
///
/// Returns the total number of bins published so far — a monotonic write
/// position the caller can compare between reads to skip redraws. Returns 0
/// for a null engine; null output pointers write nothing but still return the
/// position.
///
/// Lock-free and safe to call from any thread while the engine renders.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// `out_min` and `out_max` must each point to at least `count` floats, or be
/// null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_read_output_scope(
    engine: *const GooeyEngine,
    out_min: *mut f32,
    out_max: *mut f32,
    count: u32,
) -> u64 {
    let Some(engine) = engine.as_ref() else {
        return 0;
    };
    let count = count.min(OUTPUT_SCOPE_POINT_COUNT) as usize;
    if out_min.is_null() || out_max.is_null() {
        return engine.output_scope.read(&mut [], &mut []);
    }
    let out_min = slice::from_raw_parts_mut(out_min, count);
    let out_max = slice::from_raw_parts_mut(out_max, count);
    engine.output_scope.read(out_min, out_max)
}

// =============================================================================
// BPM control
// =============================================================================

/// Set the global BPM (beats per minute)
///
/// This affects all sequencer timing (kick, snare, hihat, tom).
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `bpm` - Beats per minute (typically 60-200)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_bpm(engine: *mut GooeyEngine, bpm: f32) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.bpm = bpm;
    for seq in engine.sequencers_iter_mut() {
        seq.set_bpm(bpm);
    }
    for rack in engine.samplers.iter_mut().flatten() {
        rack.sequencer_mut().set_bpm(bpm);
    }

    // Update delay BPM for clocked timing
    engine.delay.set_bpm(bpm);

    // Update LFO BPM values for BPM-synced LFOs
    for lfo in &mut engine.lfos {
        lfo.set_bpm(bpm);
    }

    // Seed BPM for any future note-synced per-channel loop effects. Deferred to
    // the audio thread so it never races the loop mixer's render (the rest of
    // this function's engine mutation is a separate, pre-existing concern).
    engine.mixer_control.set_bpm(bpm);

    // The click derives its beat-boundary tolerance from beats-per-sample.
    engine.metronome.set_bpm(bpm);

    // Propagate BPM to note-synced effects in per-track racks.
    engine.graph.set_bpm(bpm);
}

/// Get the current BPM.
///
/// # Returns
/// The current beats per minute, or 120.0 if `engine` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_bpm(engine: *const GooeyEngine) -> f32 {
    if engine.is_null() {
        return 120.0;
    }
    let engine = &*engine;
    engine.bpm
}

/// Mark the engine as being driven by an external tempo source (e.g. Ableton Link).
///
/// When enabled, the host should route local BPM changes through the external
/// sync source instead of calling `gooey_engine_set_bpm` directly, to avoid
/// feedback loops.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_link_enabled(engine: *mut GooeyEngine, enabled: bool) {
    if engine.is_null() {
        return;
    }
    let engine = &*engine;
    engine.link_enabled.store(enabled, Ordering::Release);
}

/// Check whether the engine is being driven by an external tempo source.
///
/// # Returns
/// `true` if an external sync source (e.g. Ableton Link) is active.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_is_link_enabled(engine: *const GooeyEngine) -> bool {
    if engine.is_null() {
        return false;
    }
    let engine = &*engine;
    engine.link_enabled.load(Ordering::Acquire)
}

/// Get the current sequencer beat position in quarter notes.
///
/// Uses the kick sequencer as reference (all sequencers are synchronized).
/// Returns the fractional beat position, e.g. 0.0 = bar start, 1.25 = one
/// beat and one 16th note in.  The fraction within the current step is
/// derived from the actual swing-aware step boundaries, so the value
/// progresses monotonically even when swing shifts step durations.
///
/// This is useful for drift detection when syncing to an external clock
/// (e.g. Ableton Link): compare the returned value with the external
/// beat position and call `gooey_engine_sequencer_set_beat_position` if
/// the drift exceeds a threshold.
///
/// # Returns
/// Current position in quarter notes, or 0.0 if the engine pointer is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_beat_position(
    engine: *const GooeyEngine,
) -> f64 {
    if engine.is_null() {
        return 0.0;
    }
    let engine = &*engine;
    let Some(seq) = engine.reference_sequencer() else {
        return 0.0;
    };

    let step = seq.current_step() as f64;

    // Interpolate within the current step using swing-aware boundaries.
    // step_start_sample and next_trigger_sample define the true duration
    // of this step (which differs from samples_per_step when swing != 0.5).
    let step_start = seq.step_start_sample();
    let step_end = seq.next_trigger_sample();
    let step_duration = step_end.saturating_sub(step_start);
    let frac = if step_duration > 0 {
        let elapsed = seq.sample_count().saturating_sub(step_start);
        (elapsed as f64 / step_duration as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Each step is a 16th note; 4 steps = 1 quarter note
    (step + frac) / 4.0
}

/// Set the global swing amount for all sequencers (0.0-1.0, where 0.5 = no swing)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_swing(engine: *mut GooeyEngine, swing: f32) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    let clamped = swing.clamp(0.0, 1.0);
    engine.swing = clamped;
    for seq in engine.sequencers_iter_mut() {
        seq.set_swing(clamped);
    }
}

/// Get the current global swing amount
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_swing(engine: *mut GooeyEngine) -> f32 {
    if engine.is_null() {
        return 0.5;
    }

    let engine = &*engine;
    engine.swing
}

// =============================================================================
// Metronome (monitor click)
// =============================================================================
//
// An optional click track, disabled by default. It is locked to the engine's
// musical transport — the same monotonic quarter-note clock reported by
// `gooey_engine_transport_get_beat_position` and used to quantize clip launches
// — so a click always lands exactly where a clip could have launched. It sounds
// only while the transport is running, and it is summed AFTER the master fader,
// the global effects chain, and the limiter. Enabling it therefore cannot alter
// the sound of the material being auditioned, and it never appears in
// `gooey_engine_bounce_to_buffer`, `gooey_engine_bounce_to_wav`, or
// `gooey_engine_loop_render_to_wav` output.

/// Click on every 4/4 bar line only.
pub const METRONOME_DIVISION_BAR: u32 = crate::metronome::METRONOME_DIVISION_BAR;
/// Click on every quarter note (the default).
pub const METRONOME_DIVISION_QUARTER: u32 = crate::metronome::METRONOME_DIVISION_QUARTER;
/// Click on every eighth note.
pub const METRONOME_DIVISION_EIGHTH: u32 = crate::metronome::METRONOME_DIVISION_EIGHTH;
/// Click on every sixteenth note.
pub const METRONOME_DIVISION_SIXTEENTH: u32 = crate::metronome::METRONOME_DIVISION_SIXTEENTH;

/// Enable or disable the monitor click.
///
/// Disabled by default. While enabled, one click sounds on every boundary of
/// the configured division (quarter notes by default), and the first click of
/// each 4-beat bar is accented unless the accent has been turned off. Nothing
/// sounds while the transport is stopped — see `gooey_engine_sequencer_start`
/// and `gooey_engine_sequencer_stop`.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `enabled` - `true` to hear the click, `false` for exact silence
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_metronome_enabled(
    engine: *mut GooeyEngine,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }
    (*engine).metronome.set_enabled(enabled);
}

/// Query whether the monitor click is enabled.
///
/// # Returns
/// `true` if the click is enabled, or `false` if `engine` is null — the safe
/// default, matching the disabled-by-default behavior.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_metronome_enabled(engine: *const GooeyEngine) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine).metronome.is_enabled()
}

/// Set the monitor click level.
///
/// The click is summed after the limiter, so this level is independent of
/// `gooey_engine_set_master_gain` and of every track fader. Non-finite values
/// are ignored; finite values are clamped to `0.0..=1.0` and smoothed over
/// 10 ms so a fader move never zips.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `level` - Linear peak level for an accented click, clamped to 0.0-1.0.
///   Un-accented clicks sound at 70% of this. The default is 0.35.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_metronome_level(engine: *mut GooeyEngine, level: f32) {
    if engine.is_null() || !level.is_finite() {
        return;
    }
    (*engine).metronome.set_level(level);
}

/// Get the current monitor click level.
///
/// Returns the most-recently-set target (not the in-flight smoothed value), so
/// set→get round-trips exactly.
///
/// # Returns
/// The current linear level target, or 0.35 — the default — if `engine` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_metronome_level(engine: *const GooeyEngine) -> f32 {
    if engine.is_null() {
        return DEFAULT_METRONOME_LEVEL;
    }
    (*engine).metronome.level()
}

/// Set how often the click sounds.
///
/// Changing the division resyncs the click to the transport grid, so the new
/// rate takes effect from the next boundary rather than inheriting a position
/// measured in the old units.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `division` - One of `METRONOME_DIVISION_BAR` (0),
///   `METRONOME_DIVISION_QUARTER` (1, the default),
///   `METRONOME_DIVISION_EIGHTH` (2), or `METRONOME_DIVISION_SIXTEENTH` (3).
///   An unrecognized value is ignored and the current division is kept.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_metronome_division(
    engine: *mut GooeyEngine,
    division: u32,
) {
    if engine.is_null() {
        return;
    }
    let Some(division) = MetronomeDivision::from_id(division) else {
        return;
    };
    (*engine).metronome.set_division(division);
}

/// Get the current click division.
///
/// # Returns
/// One of the `METRONOME_DIVISION_*` values, or
/// `METRONOME_DIVISION_QUARTER` (1) — the default — if `engine` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_metronome_division(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return METRONOME_DIVISION_QUARTER;
    }
    (*engine).metronome.division().id()
}

/// Enable or disable the downbeat accent.
///
/// When enabled — the default — the first click of every 4-beat bar sounds
/// higher and louder than the rest, so the bar line is audible and not just the
/// pulse. The engine has no time-signature concept: a bar is always 4 quarter
/// notes, the same assumption clip launch quantization makes. Hosts working in
/// other meters should turn the accent off and hear a uniform click.
///
/// At `METRONOME_DIVISION_BAR` every click is a bar start, so the accent
/// applies to all of them and this toggle only changes the pitch and level.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_metronome_accent_enabled(
    engine: *mut GooeyEngine,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }
    (*engine).metronome.set_accent_enabled(enabled);
}

/// Query whether the downbeat accent is enabled.
///
/// # Returns
/// `true` if the accent is enabled, or `true` if `engine` is null — the safe
/// default, matching the accent-on-by-default behavior.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_metronome_accent_enabled(
    engine: *const GooeyEngine,
) -> bool {
    if engine.is_null() {
        return true;
    }
    (*engine).metronome.accent_enabled()
}

// =============================================================================
// Sequencer control (all instruments)
// =============================================================================

/// Start all sequencers.
///
/// Cancels any pending `gooey_engine_sequencer_start_at_host_time` arm.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_start(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.pending_arm_host_time = None;
    for seq in engine.sequencers_iter_mut() {
        seq.start();
    }
    // Deferred to the audio thread so it never races the loop mixer's render.
    engine.mixer_control.transport_start();
}

/// Stop all sequencers.
///
/// Cancels any pending `gooey_engine_sequencer_start_at_host_time` arm.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_stop(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.pending_arm_host_time = None;
    for seq in engine.sequencers_iter_mut() {
        seq.stop();
    }
    for rack in engine.samplers.iter_mut().flatten() {
        rack.transport_stop();
    }
    engine.mixer_control.transport_stop();
}

/// Reset all sequencers to step 0.
///
/// Cancels any pending `gooey_engine_sequencer_start_at_host_time` arm.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_reset(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.pending_arm_host_time = None;
    for seq in engine.sequencers_iter_mut() {
        seq.reset();
    }
    for rack in engine.samplers.iter_mut().flatten() {
        rack.transport_reset();
    }
    engine.mixer_control.transport_reset();
}

/// Set all sequencers to a specific beat position in quarter notes.
///
/// Silently teleports the cursor — no step is fired by this call, including
/// the step that the new position lands on. The step at the target position
/// fires when the cursor next crosses its boundary on the regular tick path.
/// Suitable for external phase locking (e.g. Ableton Link drift correction)
/// and for AUv3 host transport sync.
///
/// Each step is a 16th note (4 steps per quarter-note beat).
///
/// Cancels any pending `gooey_engine_sequencer_start_at_host_time` arm. Call
/// this before `sequencer_start()` when the host resumes transport.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `beat_position` - Position in quarter notes (e.g. 0.0 = bar start, 1.0 = second beat)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_beat_position(
    engine: *mut GooeyEngine,
    beat_position: f64,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    engine.pending_arm_host_time = None;
    for seq in engine.sequencers_iter_mut() {
        seq.set_beat_position(beat_position);
    }
    engine.mixer_control.transport_seek(beat_position);
}

/// Tell the engine the host time corresponding to sample 0 of the next
/// render call, plus the host-tick-to-sample conversion factor. The engine
/// uses this to evaluate any pending
/// `gooey_engine_sequencer_start_at_host_time` arm.
///
/// Call this once per buffer from the audio callback, immediately before
/// `gooey_engine_render`. Only required while a host-time arm is pending;
/// calling it otherwise is a cheap no-op that simply updates the host-clock
/// reference.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `host_time_first_sample` - mach_absolute_time of the first sample to be
///   rendered.
/// * `host_ticks_per_sample` - Host-clock ticks per audio sample
///   (e.g. host_ticks_per_second / sample_rate). Must be > 0 to take effect.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_render_host_time(
    engine: *mut GooeyEngine,
    host_time_first_sample: u64,
    host_ticks_per_sample: f64,
) {
    if engine.is_null() || !host_ticks_per_sample.is_finite() || host_ticks_per_sample <= 0.0 {
        return;
    }
    let engine = &mut *engine;
    engine.host_clock_anchor = Some(HostClockAnchor {
        host_time_first_sample,
        host_ticks_per_sample,
    });
}

/// Arm all sequencers to start playback at `start_host_time` (in
/// mach_absolute_time units) with the cursor at `beat_position` at that
/// instant. Until the host clock reaches `start_host_time`, render produces
/// silence and emits no step events. From `start_host_time` onward the
/// cursor advances normally starting at `beat_position`.
///
/// Requires the audio callback to call `gooey_engine_set_render_host_time`
/// before each `gooey_engine_render` while armed. Without a host clock
/// reference the arm fires immediately (fail-safe behaviour).
///
/// Safe to call from the main thread; takes effect on the next render call.
/// If `start_host_time` has already been crossed by the time render reaches
/// it, behaves like an immediate start at `beat_position`. Subsequent calls
/// to `sequencer_set_beat_position`, `sequencer_start`, `sequencer_stop`, or
/// `sequencer_reset` cancel the pending arm.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `start_host_time` - Absolute host time at which the sequencer should
///   start (mach_absolute_time units).
/// * `beat_position` - Cursor position in quarter notes at the moment the
///   arm fires (e.g. 0.0 = bar start).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_start_at_host_time(
    engine: *mut GooeyEngine,
    start_host_time: u64,
    beat_position: f64,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    // Stage the arm; it is resolved against the host clock at render time.
    // Stop the underlying sequencers so they emit nothing until the arm fires.
    engine.pending_arm_host_time = Some(PendingArm {
        start_host_time,
        beat_position,
    });
    engine.mixer_control.transport_stop();
    for seq in engine.sequencers_iter_mut() {
        seq.cancel_arm();
        seq.stop();
    }
}

/// Set a sequencer step on or off for the kick drum (legacy, prefer per-instrument functions)
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `enabled` - Whether the step should trigger
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_step(
    engine: *mut GooeyEngine,
    step: u32,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(seq) = engine.sequencer_for_instrument(INSTRUMENT_KICK) {
        seq.set_step(step as usize, enabled);
    }
}

/// Get the current sequencer step (uses kick sequencer, all are synchronized)
///
/// # Returns
/// The current step index (0-15), or -1 if the sequencer is not running
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_current_step(engine: *mut GooeyEngine) -> i32 {
    if engine.is_null() {
        return -1;
    }

    let engine = &*engine;
    match engine.reference_sequencer() {
        Some(seq) if seq.is_running() => seq.current_step() as i32,
        _ => -1,
    }
}

/// Get the sequencer step that will be playing after a lookahead period
///
/// This compensates for audio buffer latency by looking ahead.
/// Use this for UI display to sync visuals with audio output.
/// Uses first sequencer as reference (all sequencers are synchronized).
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lookahead_samples` - Number of samples to look ahead (typically audio buffer size)
///
/// # Returns
/// The step index that will be playing after the lookahead, or -1 if not running
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_step_with_lookahead(
    engine: *mut GooeyEngine,
    lookahead_samples: u32,
) -> i32 {
    if engine.is_null() {
        return -1;
    }

    let engine = &*engine;
    match engine.reference_sequencer() {
        Some(seq) if seq.is_running() => seq.step_at_lookahead(lookahead_samples as u64) as i32,
        _ => -1,
    }
}

// =============================================================================
// Per-instrument sequencer control
// =============================================================================

/// Helper to get a mutable reference to an instrument's sequencer
impl GooeyEngine {
    fn sequencer_for_instrument(&mut self, instrument: u32) -> Option<&mut Sequencer> {
        self.voice_mut(instrument as usize)
            .map(|v| &mut v.sequencer)
    }

    fn sequencer_for_instrument_ref(&self, instrument: u32) -> Option<&Sequencer> {
        self.voice(instrument as usize).map(|v| &v.sequencer)
    }

    /// Iterate all voice sequencers in index order (kit drums then bass).
    fn sequencers_iter_mut(&mut self) -> impl Iterator<Item = &mut Sequencer> {
        self.kit
            .voices
            .iter_mut()
            .map(|v| &mut v.sequencer)
            .chain(std::iter::once(&mut self.bass.sequencer))
            .chain(
                self.samplers
                    .iter_mut()
                    .filter_map(|rack| rack.as_mut().map(SamplerRack::sequencer_mut)),
            )
    }

    /// Borrow the reference sequencer (voice 0 / kick). All sequencers are kept
    /// sample-synchronized, so any voice can serve as the position reference.
    fn reference_sequencer(&self) -> Option<&Sequencer> {
        self.voice(0).map(|v| &v.sequencer)
    }

    /// Load the render-owned preset copy without touching the producer mutex.
    fn apply_live_poly_preset(&mut self, preset: u32) -> bool {
        let Some(index) = valid_poly_preset_index(preset) else {
            return false;
        };
        self.poly_current_preset = preset;
        self.poly_synth.set_config(self.poly_presets[index]);
        self.poly_control.publish_active_from_audio(preset);
        true
    }

    /// Legacy direct-trigger bridge. These APIs retain their existing
    /// single-thread contract and may copy projected state before mutating DSP.
    fn apply_legacy_poly_preset(&mut self, preset: u32) -> bool {
        let Some(index) = valid_poly_preset_index(preset) else {
            return false;
        };
        let Some(config) = self.poly_control.preset(preset) else {
            return false;
        };
        self.poly_presets[index] = config;
        self.apply_live_poly_preset(preset)
    }

    fn release_controlled_chord(&mut self) {
        self.pending_live_chord_handoff = false;
        let Some(active) = self.controlled_chord.take() else {
            return;
        };
        match active.target {
            CHORD_TARGET_POLY => self.poly_synth.release_all(),
            CHORD_TARGET_PIANO => {
                if let Some(piano) = self
                    .pianos
                    .get_mut(active.target_id as usize)
                    .and_then(Option::as_mut)
                {
                    for note in &active.notes[..active.note_count as usize] {
                        piano.note_off(*note);
                    }
                }
            }
            _ => {}
        }
    }

    fn release_loop_owned_chord(&mut self) {
        if self
            .controlled_chord
            .is_some_and(|active| active.loop_owned)
        {
            self.release_controlled_chord();
        }
    }

    fn trigger_controlled_chord(&mut self, event: PreparedChordEvent, loop_owned: bool) {
        self.release_controlled_chord();
        self.melody.set_harmony_in_key(
            event.chord,
            resolve_key(event.event.root, event.event.scale_type),
        );

        let mut sounding_notes = [0; 6];
        let mut sounding_count = 0usize;
        match event.target {
            CHORD_TARGET_POLY => {
                if !self.apply_live_poly_preset(event.event.preset) {
                    return;
                }
                self.poly_synth.release_all();
                for &note in event.notes() {
                    if event.event.gate == ChordGate::Struck {
                        self.poly_synth.strike_note(note, event.event.velocity);
                    } else {
                        self.poly_synth.trigger_note(note, event.event.velocity);
                    }
                    sounding_notes[sounding_count] = note;
                    sounding_count += 1;
                }
            }
            CHORD_TARGET_PIANO => {
                let Some(piano) = self
                    .pianos
                    .get_mut(event.target_id as usize)
                    .and_then(Option::as_mut)
                else {
                    return;
                };
                let note_count = event.notes().len();
                for (index, &note) in event.notes().iter().enumerate() {
                    let velocity = piano.chord_velocity_at(event.event.velocity, index, note_count);
                    let triggered = if event.event.gate == ChordGate::Struck {
                        piano.strike_note(note, velocity)
                    } else {
                        piano.note_on(note, velocity)
                    };
                    if triggered {
                        sounding_notes[sounding_count] = note;
                        sounding_count += 1;
                    }
                }
            }
            _ => return,
        }

        self.controlled_chord = Some(ControlledChord {
            target: event.target,
            target_id: event.target_id,
            notes: sounding_notes,
            note_count: sounding_count as u8,
            loop_owned,
            trigger_beat: self.mixer.transport_beat(),
        });
    }

    /// Let a just-recorded event take ownership of its live strike once.
    fn arm_live_chord_handoff(&mut self) {
        self.pending_live_chord_handoff = self
            .controlled_chord
            .is_some_and(|active| !active.loop_owned);
    }

    fn live_chord_matches_recorded_onset(
        &self,
        active: ControlledChord,
        event: PreparedChordEvent,
    ) -> bool {
        let length = f64::from(self.performance.length_ticks());
        let live_tick = (active.trigger_beat * f64::from(TICKS_PER_QUARTER)).rem_euclid(length);
        let distance = (live_tick - f64::from(event.event.start_tick)).abs();
        // A sixteenth-note recording can round by half a grid step. One
        // extra tick allows for the delay until the next render buffer.
        let near_onset =
            distance.min(length - distance) <= f64::from(TICKS_PER_QUARTER) / 8.0 + 1.0;
        active.target == event.target
            && active.target_id == event.target_id
            && active.note_count as usize == event.notes().len()
            && active.notes[..active.note_count as usize] == *event.notes()
            && near_onset
    }

    fn apply_performance_action(&mut self, action: PlayerAction, install_rescan: bool) {
        self.performance.set_applying_playback(true);
        match action {
            PlayerAction::Trigger(event) => {
                if self.pending_live_chord_handoff {
                    if let Some(active) = self.controlled_chord.filter(|active| !active.loop_owned)
                    {
                        if self.live_chord_matches_recorded_onset(active, event) {
                            self.controlled_chord.as_mut().unwrap().loop_owned = true;
                            self.pending_live_chord_handoff = false;
                            self.performance.set_applying_playback(false);
                            return;
                        }
                        if install_rescan {
                            self.performance.set_applying_playback(false);
                            return;
                        }
                    }
                }
                self.pending_live_chord_handoff = false;
                self.trigger_controlled_chord(
                    self.chord_control.with_loop_piano_velocity(event),
                    true,
                );
            }
            PlayerAction::Release => self.release_loop_owned_chord(),
        }
        self.performance.set_applying_playback(false);
    }
}

/// Set a sequencer step on or off for a specific instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `enabled` - Whether the step should trigger
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    enabled: bool,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_step(step as usize, enabled);
    }
}

/// Set the velocity for a specific step in an instrument's sequencer
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `velocity` - Velocity from 0.0 to 1.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_velocity(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    velocity: f32,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_step_velocity(step as usize, velocity);
    }
}

/// Set both enabled state and velocity for a sequencer step
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `enabled` - Whether the step should trigger
/// * `velocity` - Velocity from 0.0 to 1.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_with_velocity(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    enabled: bool,
    velocity: f32,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_step_with_velocity(step as usize, enabled, velocity);
    }
}

/// Set a step with optional velocity, optional blend setting, and optional MIDI note.
///
/// Omitted settings are left unchanged.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `enabled` - Whether the step should trigger
/// * `set_velocity` - Whether to apply the `velocity` value
/// * `velocity` - Velocity from 0.0 to 1.0 (used only when `set_velocity` is true)
/// * `set_blend` - Whether to apply blend X/Y
/// * `blend_x` - Blend X position (0.0-1.0, used only when `set_blend` is true)
/// * `blend_y` - Blend Y position (0.0-1.0, used only when `set_blend` is true)
/// * `set_note` - Whether to apply the `midi_note` value
/// * `midi_note` - MIDI note number (0-127, or STEP_NOTE_NONE); only applied when `set_note` is true
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_settings(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    enabled: bool,
    set_velocity: bool,
    velocity: f32,
    set_blend: bool,
    blend_x: f32,
    blend_y: f32,
    set_note: bool,
    midi_note: u8,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        let settings = SequencerStepSettings {
            velocity: if set_velocity { Some(velocity) } else { None },
            blend: if set_blend {
                Some(SequencerBlendSetting::new(blend_x, blend_y))
            } else {
                None
            },
            note: None,
        };
        sequencer.set_step_with_settings(step as usize, enabled, settings);
        // Handle note separately: set_note=true with STEP_NOTE_NONE clears the note
        if set_note {
            let step_idx = step as usize;
            if midi_note == STEP_NOTE_NONE {
                sequencer.clear_step_note(step_idx);
            } else {
                sequencer.set_step_note(step_idx, midi_note);
            }
        }
    }
}

/// Set an absolute blend setting for a specific step (0.0-1.0 X/Y)
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
/// * `x` - Blend X position (0.0-1.0)
/// * `y` - Blend Y position (0.0-1.0)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_blend(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    x: f32,
    y: f32,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_step_blend(step as usize, x, y);
    }
}

/// Legacy alias for `gooey_engine_sequencer_set_instrument_step_blend`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_blend_override(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    x: f32,
    y: f32,
) {
    gooey_engine_sequencer_set_instrument_step_blend(engine, instrument, step, x, y);
}

/// Clear the blend setting for a specific step
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_clear_instrument_step_blend(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) {
    if engine.is_null() {
        return;
    }

    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.clear_step_blend(step as usize);
    }
}

/// Legacy alias for `gooey_engine_sequencer_clear_instrument_step_blend`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_clear_instrument_step_blend_override(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) {
    gooey_engine_sequencer_clear_instrument_step_blend(engine, instrument, step);
}

/// Set the MIDI note for a specific step in an instrument's sequencer.
///
/// When a step with a note triggers, the engine sets the instrument's
/// frequency parameter to the note's frequency at the exact trigger sample.
/// Steps without a note (STEP_NOTE_NONE) use the instrument's global
/// frequency parameter as before (backward compatible).
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_BASS, etc.)
/// * `step` - Step index (0-15)
/// * `midi_note` - MIDI note number (0-127), or STEP_NOTE_NONE to clear
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_step_note(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
    midi_note: u8,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        if midi_note == STEP_NOTE_NONE {
            sequencer.clear_step_note(step as usize);
        } else {
            sequencer.set_step_note(step as usize, midi_note);
        }
    }
}

/// Get the MIDI note for a specific step.
///
/// # Returns
/// The MIDI note number (0-127), or STEP_NOTE_NONE (255) if no note is set.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_note(
    engine: *const GooeyEngine,
    instrument: u32,
    step: u32,
) -> u8 {
    if engine.is_null() {
        return STEP_NOTE_NONE;
    }
    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        sequencer
            .get_step_note(step as usize)
            .unwrap_or(STEP_NOTE_NONE)
    } else {
        STEP_NOTE_NONE
    }
}

/// Clear the MIDI note for a step (reverts to global frequency).
/// Equivalent to set_step_note(..., STEP_NOTE_NONE).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_clear_instrument_step_note(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.clear_step_note(step as usize);
    }
}

/// Set MIDI notes for all 16 steps of an instrument's sequencer.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID
/// * `notes` - Pointer to 16 uint8_t values (MIDI notes, or STEP_NOTE_NONE)
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - `notes` must point to at least 16 bytes of allocated memory
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_note_pattern(
    engine: *mut GooeyEngine,
    instrument: u32,
    notes: *const u8,
) {
    if engine.is_null() || notes.is_null() {
        return;
    }
    let engine = &mut *engine;
    let notes_slice = slice::from_raw_parts(notes, 16);
    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_note_pattern(notes_slice);
    }
}

/// Set the entire 16-step pattern for an instrument's sequencer
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `pattern` - Pointer to 16 bools representing step states
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`
/// - `pattern` must point to at least 16 bools of allocated memory
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_set_instrument_pattern(
    engine: *mut GooeyEngine,
    instrument: u32,
    pattern: *const bool,
) {
    if engine.is_null() || pattern.is_null() {
        return;
    }

    let engine = &mut *engine;
    let pattern_slice = slice::from_raw_parts(pattern, 16);
    let pattern_vec: Vec<bool> = pattern_slice.to_vec();

    if let Some(sequencer) = engine.sequencer_for_instrument(instrument) {
        sequencer.set_pattern(pattern_vec);
    }
}

/// Get the current step for an instrument's sequencer
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Returns
/// The current step index (0-15), or -1 if the sequencer is not running or invalid instrument
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step(
    engine: *mut GooeyEngine,
    instrument: u32,
) -> i32 {
    if engine.is_null() {
        return -1;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        if sequencer.is_running() {
            return sequencer.current_step() as i32;
        }
    }
    -1
}

/// Get the step that will be playing after a lookahead period for an instrument
///
/// This compensates for audio buffer latency by looking ahead.
/// Use this for UI display to sync visuals with audio output.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `lookahead_samples` - Number of samples to look ahead (typically audio buffer size)
///
/// # Returns
/// The step index that will be playing after the lookahead, or -1 if not running
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_with_lookahead(
    engine: *mut GooeyEngine,
    instrument: u32,
    lookahead_samples: u32,
) -> i32 {
    if engine.is_null() {
        return -1;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        if sequencer.is_running() {
            return sequencer.step_at_lookahead(lookahead_samples as u64) as i32;
        }
    }
    -1
}

/// Get the velocity for a specific step in an instrument's sequencer
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
///
/// # Returns
/// The velocity (0.0-1.0), or 0.0 if invalid engine/instrument/step
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_velocity(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> f32 {
    if engine.is_null() {
        return 0.0;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        return sequencer.get_step_velocity(step as usize);
    }
    0.0
}

/// Get the blend X setting for a specific step
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
///
/// # Returns
/// The X position (0.0-1.0), or -1.0 if no blend setting or invalid engine/instrument/step
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_blend_x(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> f32 {
    if engine.is_null() {
        return -1.0;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        if let Some(blend_setting) = sequencer.get_step_blend(step as usize) {
            return blend_setting.x;
        }
    }
    -1.0
}

/// Legacy alias for `gooey_engine_sequencer_get_instrument_step_blend_x`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_blend_override_x(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> f32 {
    gooey_engine_sequencer_get_instrument_step_blend_x(engine, instrument, step)
}

/// Get the blend Y setting for a specific step
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
///
/// # Returns
/// The Y position (0.0-1.0), or -1.0 if no blend setting or invalid engine/instrument/step
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_blend_y(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> f32 {
    if engine.is_null() {
        return -1.0;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        if let Some(blend_setting) = sequencer.get_step_blend(step as usize) {
            return blend_setting.y;
        }
    }
    -1.0
}

/// Legacy alias for `gooey_engine_sequencer_get_instrument_step_blend_y`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_blend_override_y(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> f32 {
    gooey_engine_sequencer_get_instrument_step_blend_y(engine, instrument, step)
}

/// Get the enabled state for a specific step in an instrument's sequencer
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `step` - Step index (0-15 for a 16-step sequencer)
///
/// # Returns
/// Whether the step is enabled (true/false), or false if invalid engine/instrument/step
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sequencer_get_instrument_step_enabled(
    engine: *mut GooeyEngine,
    instrument: u32,
    step: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }

    let engine = &*engine;
    if let Some(sequencer) = engine.sequencer_for_instrument_ref(instrument) {
        return sequencer.get_step_enabled(step as usize);
    }
    false
}

// =============================================================================
// Utility functions
// =============================================================================

/// Get the number of kick parameters
#[no_mangle]
pub extern "C" fn gooey_engine_kick_param_count() -> u32 {
    KICK_PARAM_AMP_DECAY_CURVE + 1
}

/// Get the number of hi-hat parameters
#[no_mangle]
pub extern "C" fn gooey_engine_hihat_param_count() -> u32 {
    HIHAT_PARAM_FILTER_SLOPE + 1
}

/// Get the number of sequencer steps
#[no_mangle]
pub extern "C" fn gooey_engine_sequencer_step_count() -> u32 {
    16
}

/// Get the number of available instruments
#[no_mangle]
pub extern "C" fn gooey_engine_instrument_count() -> u32 {
    INSTRUMENT_COUNT
}

/// Number of addressable channel slots (four kit strips and one bass strip).
#[no_mangle]
pub extern "C" fn gooey_engine_channel_count() -> u32 {
    NUM_INSTRUMENTS as u32
}

/// Number of indexed Resonator channel controls.
#[no_mangle]
pub extern "C" fn gooey_engine_resonator_param_count() -> u32 {
    RESONATOR_PARAM_COUNT
}

/// Number of indexed Twin Core channel controls, including two discrete modes.
#[no_mangle]
pub extern "C" fn gooey_engine_twin_core_param_count() -> u32 {
    TWIN_CORE_PARAM_COUNT
}

/// Get the number of available global effects
#[no_mangle]
pub extern "C" fn gooey_engine_global_effect_count() -> u32 {
    EFFECT_COUNT
}

// =============================================================================
// Effect chain reordering
// =============================================================================

/// Get the number of reorderable effects in the chain.
///
/// The optional limiter is excluded because it is pinned at the end of the
/// chain when enabled. Only the other effects can be reordered.
#[no_mangle]
pub extern "C" fn gooey_engine_reorderable_effect_count() -> u32 {
    REORDERABLE_EFFECT_COUNT
}

/// Returns true iff `id` is a valid reorderable effect ID
/// (any `EFFECT_*` constant except `EFFECT_LIMITER`).
fn is_reorderable_effect(id: u32) -> bool {
    matches!(
        id,
        EFFECT_WAVESHAPER
            | EFFECT_LOWPASS_FILTER
            | EFFECT_DELAY
            | EFFECT_SATURATION
            | EFFECT_COMPRESSOR
            | EFFECT_TILT_FILTER
            | EFFECT_FEEDBACK_WAVESHAPER
            | EFFECT_REVERB
            | EFFECT_PLATE_REVERB
    )
}

/// Set the full effect-chain order in one call.
///
/// `ids` must point to exactly `REORDERABLE_EFFECT_COUNT` u32 values, each a
/// distinct reorderable effect ID (any of `EFFECT_LOWPASS_FILTER`,
/// `EFFECT_DELAY`, `EFFECT_SATURATION`, `EFFECT_COMPRESSOR`,
/// `EFFECT_TILT_FILTER`, `EFFECT_REVERB`, `EFFECT_PLATE_REVERB`,
/// `EFFECT_WAVESHAPER`, `EFFECT_FEEDBACK_WAVESHAPER`). `EFFECT_LIMITER` is
/// pinned at the end of the chain and must not appear in `ids`.
///
/// On success, the chain order is replaced and the internal state of every
/// reorderable effect is reset (delay buffer, reverb tail, compressor envelope,
/// filter poles) so a stale routing does not bleed into the new one.
///
/// Returns `true` on success. Returns `false` (leaving the chain unchanged) if
/// `len != REORDERABLE_EFFECT_COUNT`, any ID is not reorderable, or any ID
/// appears more than once.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`. `ids` must
/// point to at least `len` u32 values. Caller must ensure the engine is not
/// concurrently mutated from another thread.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_effect_order(
    engine: *mut GooeyEngine,
    ids: *const u32,
    len: u32,
) -> bool {
    if engine.is_null() || ids.is_null() {
        return false;
    }
    if len != REORDERABLE_EFFECT_COUNT {
        return false;
    }

    let slice = std::slice::from_raw_parts(ids, len as usize);
    let mut new_order = [0u32; REORDERABLE_EFFECT_COUNT as usize];
    for (i, &id) in slice.iter().enumerate() {
        if !is_reorderable_effect(id) {
            return false;
        }
        if slice[..i].contains(&id) {
            return false;
        }
        new_order[i] = id;
    }

    let engine = &mut *engine;
    engine.effect_order = new_order;
    engine.reset_effect_states();
    true
}

/// Move a single effect to `new_position` (0-indexed within the reorderable
/// section of the chain). Other effects shift to fill the gap, preserving
/// their relative order.
///
/// On success, internal state of every reorderable effect is reset (see
/// `gooey_engine_set_effect_order` for rationale).
///
/// Returns `false` (leaving the chain unchanged) if `effect_id` is not
/// reorderable (e.g. `EFFECT_LIMITER`) or `new_position >=
/// REORDERABLE_EFFECT_COUNT`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`. Caller
/// must ensure the engine is not concurrently mutated from another thread.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_move_effect(
    engine: *mut GooeyEngine,
    effect_id: u32,
    new_position: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }
    if !is_reorderable_effect(effect_id) {
        return false;
    }
    if new_position >= REORDERABLE_EFFECT_COUNT {
        return false;
    }

    let engine = &mut *engine;
    let Some(current_pos) = engine.effect_order.iter().position(|&id| id == effect_id) else {
        return false;
    };
    let new_pos = new_position as usize;
    if current_pos == new_pos {
        return true;
    }

    if new_pos > current_pos {
        // Shift left: elements (current_pos+1 ..= new_pos) move down by one.
        for i in current_pos..new_pos {
            engine.effect_order[i] = engine.effect_order[i + 1];
        }
    } else {
        // Shift right: elements (new_pos .. current_pos) move up by one.
        for i in (new_pos..current_pos).rev() {
            engine.effect_order[i + 1] = engine.effect_order[i];
        }
    }
    engine.effect_order[new_pos] = effect_id;
    engine.reset_effect_states();
    true
}

/// Read the current effect-chain order. Writes up to `max_len` IDs into
/// `out_ids` in chain order (position 0 first). The optional limiter is pinned
/// last when enabled and is not written.
///
/// Returns the number of IDs written, which equals `REORDERABLE_EFFECT_COUNT`
/// when `max_len` is large enough, or `max_len` otherwise. Returns `0` if
/// `engine` or `out_ids` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`. `out_ids`
/// must point to a buffer of at least `max_len` u32 values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_effect_order(
    engine: *const GooeyEngine,
    out_ids: *mut u32,
    max_len: u32,
) -> u32 {
    if engine.is_null() || out_ids.is_null() || max_len == 0 {
        return 0;
    }
    let engine = &*engine;
    let n = (max_len as usize).min(engine.effect_order.len());
    let dst = std::slice::from_raw_parts_mut(out_ids, n);
    dst.copy_from_slice(&engine.effect_order[..n]);
    n as u32
}

// =============================================================================
// LFO control
// =============================================================================

/// Get the number of LFOs in the pool
#[no_mangle]
pub extern "C" fn gooey_engine_lfo_count() -> u32 {
    LFO_COUNT as u32
}

/// Get the number of LFO timing options
#[no_mangle]
pub extern "C" fn gooey_engine_lfo_timing_count() -> u32 {
    8 // FourBars, TwoBars, OneBar, Half, Quarter, Eighth, Sixteenth, ThirtySecond
}

/// Enable or disable an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `enabled` - Whether the LFO should be active
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_lfo_enabled(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    enabled: bool,
) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;
    engine.lfo_enabled[lfo_index as usize] = enabled;
}

/// Check if an LFO is enabled
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// `true` if the LFO is enabled, `false` otherwise
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_enabled(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> bool {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return false;
    }
    let engine = &*engine;
    engine.lfo_enabled[lfo_index as usize]
}

/// Set the timing (musical division) for an LFO
///
/// The LFO will sync to the global BPM using the specified timing.
/// Phase is preserved when changing timing, allowing smooth transitions.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `timing` - LFO timing constant (LFO_TIMING_QUARTER, etc.)
///
/// # Timing constants
/// - LFO_TIMING_FOUR_BARS (0): 4 bars / 16 beats
/// - LFO_TIMING_TWO_BARS (1): 2 bars / 8 beats
/// - LFO_TIMING_ONE_BAR (2): 1 bar / 4 beats
/// - LFO_TIMING_HALF (3): Half note / 2 beats
/// - LFO_TIMING_QUARTER (4): Quarter note / 1 beat
/// - LFO_TIMING_EIGHTH (5): Eighth note / 1/2 beat
/// - LFO_TIMING_SIXTEENTH (6): Sixteenth note / 1/4 beat
/// - LFO_TIMING_THIRTY_SECOND (7): Thirty-second note / 1/8 beat
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_lfo_timing(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    timing: u32,
) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;

    if let Some(division) = MusicalDivision::from_timing_constant(timing) {
        engine.lfos[lfo_index as usize].set_sync_mode(division);
    }
}

/// Get the current timing for an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// The current timing constant, or LFO_INVALID if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_timing(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> u32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return LFO_INVALID;
    }
    let engine = &*engine;

    match engine.lfos[lfo_index as usize].sync_mode() {
        crate::engine::lfo::LfoSyncMode::BpmSync(division) => match division {
            MusicalDivision::FourBars => LFO_TIMING_FOUR_BARS,
            MusicalDivision::TwoBars => LFO_TIMING_TWO_BARS,
            MusicalDivision::OneBar => LFO_TIMING_ONE_BAR,
            MusicalDivision::Half => LFO_TIMING_HALF,
            MusicalDivision::Quarter => LFO_TIMING_QUARTER,
            MusicalDivision::Eighth => LFO_TIMING_EIGHTH,
            MusicalDivision::Sixteenth => LFO_TIMING_SIXTEENTH,
            MusicalDivision::ThirtySecond => LFO_TIMING_THIRTY_SECOND,
        },
        crate::engine::lfo::LfoSyncMode::Hz(_) => LFO_INVALID, // Hz mode, not BPM synced
    }
}

/// Set the global modulation amount for an LFO
///
/// This scales the LFO's waveform amplitude before it's distributed to routes.
/// Final modulation = (offset + waveform * amount) * route_depth
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `amount` - Global amplitude scale (0.0 to 1.0, default 1.0)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_lfo_amount(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    amount: f32,
) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;
    engine.lfos[lfo_index as usize].amount = amount;
}

/// Get the global modulation amount for an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// The current global amplitude scale, or 0.0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_amount(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> f32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return 0.0;
    }
    let engine = &*engine;
    engine.lfos[lfo_index as usize].amount
}

/// Set the center offset (DC bias) for an LFO
///
/// This adds a constant value to the LFO output before distribution to routes.
/// Final modulation = (offset + waveform * amount) * route_depth
///
/// Use offset to bias the modulation (e.g., offset=0.5 with amount=0.5 gives 0.0-1.0 range)
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `offset` - DC bias (-1.0 to 1.0, default 0.0 for centered bipolar modulation)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_lfo_offset(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    offset: f32,
) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;
    engine.lfos[lfo_index as usize].offset = offset;
}

/// Get the center offset (DC bias) for an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// The current DC bias, or 0.0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_offset(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> f32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return 0.0;
    }
    let engine = &*engine;
    engine.lfos[lfo_index as usize].offset
}

/// Add a route from an LFO to a channel parameter
///
/// Each LFO can have multiple routes to different parameters.
/// Final modulation applied to target = (offset + sine * amount) * depth
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `instrument` - Target channel slot index (0–4), independent of its type
/// * `param` - Target parameter index (KICK_PARAM_FREQUENCY, etc.)
/// * `depth` - Per-route depth (0.0 to 1.0) - scales the LFO output for this target
///
/// # Returns
/// A route ID that can be used to remove this specific route, or LFO_INVALID on error
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_add_lfo_route(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    instrument: u32,
    param: u32,
    depth: f32,
) -> u32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return LFO_INVALID;
    }
    let engine = &mut *engine;
    let idx = lfo_index as usize;

    // Check if we've hit the max routes limit
    if engine.lfo_routes[idx].len() >= LFO_MAX_ROUTES {
        return LFO_INVALID;
    }

    let route_id = engine.lfo_next_route_id[idx];
    engine.lfo_next_route_id[idx] = route_id.wrapping_add(1);

    engine.lfo_routes[idx].push(LfoRoute {
        id: route_id,
        instrument,
        param,
        depth,
    });

    route_id
}

/// Remove a specific route from an LFO by route ID
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
/// * `route_id` - The route ID returned by `gooey_engine_add_lfo_route`
///
/// # Returns
/// `true` if the route was found and removed, `false` otherwise
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_remove_lfo_route(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    route_id: u32,
) -> bool {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return false;
    }
    let engine = &mut *engine;
    let idx = lfo_index as usize;

    if let Some(pos) = engine.lfo_routes[idx].iter().position(|r| r.id == route_id) {
        engine.lfo_routes[idx].remove(pos);
        true
    } else {
        false
    }
}

/// Clear all routes for an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clear_lfo_routes(engine: *mut GooeyEngine, lfo_index: u32) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;
    engine.lfo_routes[lfo_index as usize].clear();
}

/// Get the number of routes for an LFO
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// The number of active routes, or 0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_route_count(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> u32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return 0;
    }
    let engine = &*engine;
    engine.lfo_routes[lfo_index as usize].len() as u32
}

/// Reset an LFO's phase to 0
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_reset_lfo_phase(engine: *mut GooeyEngine, lfo_index: u32) {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return;
    }
    let engine = &mut *engine;
    engine.lfos[lfo_index as usize].reset();
}

/// Get an LFO's current phase
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `lfo_index` - LFO index (0-7)
///
/// # Returns
/// The current phase (0.0 to 1.0), or -1.0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_phase(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> f32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return -1.0;
    }
    let engine = &*engine;
    engine.lfos[lfo_index as usize].phase()
}

/// Set an LFO's waveform (LFO_WAVEFORM_*). Default: sine. Phase is kept, so
/// the cycle stays aligned when the shape changes.
///
/// # Returns
/// `true` if applied, `false` for an invalid engine, LFO index, or waveform
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_lfo_waveform(
    engine: *mut GooeyEngine,
    lfo_index: u32,
    waveform: u32,
) -> bool {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return false;
    }
    let Some(waveform) = LfoWaveform::from_u32(waveform) else {
        return false;
    };
    let engine = &mut *engine;
    engine.lfos[lfo_index as usize].set_waveform(waveform);
    true
}

/// Get an LFO's waveform (LFO_WAVEFORM_*), or LFO_INVALID if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_waveform(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> u32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return LFO_INVALID;
    }
    let engine = &*engine;
    engine.lfos[lfo_index as usize].waveform().as_u32()
}

/// Get an LFO's latest output, `offset + waveform * amount`, before each
/// route's depth is applied, as published after the last rendered buffer.
/// Safe to poll from a UI thread while rendering. For displaying live
/// modulation.
///
/// # Returns
/// The latest output, or 0.0 if the LFO is disabled or the index is invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_lfo_value(
    engine: *const GooeyEngine,
    lfo_index: u32,
) -> f32 {
    if engine.is_null() || lfo_index as usize >= LFO_COUNT {
        return 0.0;
    }
    let engine = &*engine;
    if !engine.lfo_enabled[lfo_index as usize] {
        return 0.0;
    }
    f32::from_bits(engine.lfo_values[lfo_index as usize].load(Ordering::Acquire))
}

/// Get the number of snare parameters
#[no_mangle]
pub extern "C" fn gooey_engine_snare_param_count() -> u32 {
    20 // frequency, decay, brightness, volume, tonal, noise, pitch_drop,
       // tonal_decay, noise_decay, noise_tail_decay, filter_cutoff, filter_resonance,
       // filter_type, xfade, phase_mod_amount, overdrive, amp_decay, amp_decay_curve,
       // tonal_decay_curve, tuning
}

/// Get the number of tom parameters
#[no_mangle]
pub extern "C" fn gooey_engine_tom_param_count() -> u32 {
    9 // tune, bend, tone, color, decay, membrane, membrane_q, volume, tuning (Tom2)
}

// =============================================================================
// Instrument mute/solo control
// =============================================================================

/// Set the mute state for an instrument
///
/// When muted, the instrument's audio output is silenced.
/// Solo takes precedence: if an instrument is both muted and soloed, it will play.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `muted` - Whether the instrument should be muted
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_instrument_mute(
    engine: *mut GooeyEngine,
    instrument: u32,
    muted: bool,
) {
    if engine.is_null() {
        return;
    }
    if let Some(voice) = (*engine).voice(instrument as usize) {
        voice.muted.store(muted, Ordering::Release);
    }
}

/// Get the mute state for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Returns
/// `true` if the instrument is muted, `false` otherwise (or if invalid instrument)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_instrument_mute(
    engine: *const GooeyEngine,
    instrument: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine)
        .voice(instrument as usize)
        .is_some_and(|v| v.muted.load(Ordering::Acquire))
}

/// Set the solo state for an instrument
///
/// When any instrument is soloed, only soloed instruments produce audio.
/// Multiple instruments can be soloed simultaneously.
/// Solo takes precedence over mute.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `soloed` - Whether the instrument should be soloed
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_instrument_solo(
    engine: *mut GooeyEngine,
    instrument: u32,
    soloed: bool,
) {
    if engine.is_null() {
        return;
    }
    if let Some(voice) = (*engine).voice(instrument as usize) {
        voice.soloed.store(soloed, Ordering::Release);
    }
}

/// Get the solo state for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Returns
/// `true` if the instrument is soloed, `false` otherwise (or if invalid instrument)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_instrument_solo(
    engine: *const GooeyEngine,
    instrument: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine)
        .voice(instrument as usize)
        .is_some_and(|v| v.soloed.load(Ordering::Acquire))
}

// =============================================================================
// Per-instrument channel gain (mixer fader, independent of blend system)
// =============================================================================

/// Set the channel gain for an instrument (0.0–1.0)
///
/// This gain is applied after synthesis and blending, so it acts as a mixer
/// fader that the blend system cannot override. Smoothed over 10ms to prevent
/// clicks.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `gain` - Gain level, clamped to 0.0–1.0
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_instrument_gain(
    engine: *mut GooeyEngine,
    instrument: u32,
    gain: f32,
) {
    if engine.is_null() {
        return;
    }
    let gain = gain.clamp(0.0, 1.0);
    if let Some(voice) = (*engine).voice_mut(instrument as usize) {
        voice.channel_gain.set_target(gain);
    }
}

/// Get the channel gain for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Returns
/// The current gain target (0.0–1.0), or 1.0 if invalid instrument
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_instrument_gain(
    engine: *const GooeyEngine,
    instrument: u32,
) -> f32 {
    if engine.is_null() {
        return 1.0;
    }
    (*engine)
        .voice(instrument as usize)
        .map_or(1.0, |v| v.channel_gain.target())
}

/// Set the stereo pan for an instrument.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
/// * `pan` - Pan position, clamped to 0.0 (hard left) – 0.5 (center) – 1.0
///   (hard right). Uses an equal-power law.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_set_instrument_pan(
    engine: *mut GooeyEngine,
    instrument: u32,
    pan: f32,
) {
    if engine.is_null() {
        return;
    }
    let pan = pan.clamp(0.0, 1.0);
    if let Some(voice) = (*engine).voice_mut(instrument as usize) {
        voice.pan.set_target(pan);
    }
}

/// Get the stereo pan for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, INSTRUMENT_SNARE, etc.)
///
/// # Returns
/// The current pan target (0.0–1.0), or 0.5 (center) if invalid instrument
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_get_instrument_pan(
    engine: *const GooeyEngine,
    instrument: u32,
) -> f32 {
    if engine.is_null() {
        return 0.5;
    }
    (*engine)
        .voice(instrument as usize)
        .map_or(0.5, |v| v.pan.target())
}

// =============================================================================
// Preset blend (2D X/Y pad interpolation)
// =============================================================================

/// Enable preset blend mode for an instrument
///
/// When enabled, use `gooey_engine_blend_set_position` to blend between
/// the 4 corner presets using X/Y coordinates.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Channel slot index (0–4), regardless of selected type
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_enable(engine: *mut GooeyEngine, instrument: u32) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(voice) = engine.voice_mut(instrument as usize) {
        if !matches!(voice.blender, ChannelBlender::None) {
            voice.blend_enabled = true;
        }
    }
}

/// Disable preset blend mode for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_disable(engine: *mut GooeyEngine, instrument: u32) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(voice) = engine.voice_mut(instrument as usize) {
        voice.blend_enabled = false;
    }
}

/// Check if preset blend mode is enabled for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
///
/// # Returns
/// `true` if blend mode is enabled, `false` otherwise
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_is_enabled(
    engine: *const GooeyEngine,
    instrument: u32,
) -> bool {
    if engine.is_null() {
        return false;
    }
    let engine = &*engine;
    engine
        .voice(instrument as usize)
        .is_some_and(|v| v.blend_enabled)
}

/// Set the X/Y blend position for an instrument
///
/// Performs bilinear interpolation between the 4 corner presets
/// and applies the blended config to the instrument with smoothing.
///
/// Coordinate space:
/// ```text
///        Y=1
///    TL ---- TR
///     |      |
///     |      |
///    BL ---- BR
///        Y=0
///   X=0      X=1
/// ```
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
/// * `x` - Horizontal position (0.0 = left, 1.0 = right)
/// * `y` - Vertical position (0.0 = bottom, 1.0 = top)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_set_position(
    engine: *mut GooeyEngine,
    instrument: u32,
    x: f32,
    y: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let Some(voice) = engine.voice_mut(instrument as usize) else {
        return;
    };
    if !voice.blend_enabled {
        return;
    }

    voice.blend_x = x.clamp(0.0, 1.0);
    voice.blend_y = y.clamp(0.0, 1.0);

    let (x, y) = (voice.blend_x, voice.blend_y);
    voice.apply_blend(x, y);
}

/// Get the current X blend position for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
///
/// # Returns
/// X position (0.0-1.0), or -1.0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_get_position_x(
    engine: *const GooeyEngine,
    instrument: u32,
) -> f32 {
    if engine.is_null() {
        return -1.0;
    }
    let engine = &*engine;
    engine
        .voice(instrument as usize)
        .map_or(-1.0, |v| v.blend_x)
}

/// Get the current Y blend position for an instrument
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
///
/// # Returns
/// Y position (0.0-1.0), or -1.0 if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_get_position_y(
    engine: *const GooeyEngine,
    instrument: u32,
) -> f32 {
    if engine.is_null() {
        return -1.0;
    }
    let engine = &*engine;
    engine
        .voice(instrument as usize)
        .map_or(-1.0, |v| v.blend_y)
}

/// Set a corner preset by preset ID
///
/// Allows customizing which preset is at each corner of the blend space.
/// Changes take effect immediately on the next blend position update.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
/// * `corner` - Corner position (BLEND_CORNER_BOTTOM_LEFT, etc.)
/// * `preset_id` - Preset ID (KICK_PRESET_TIGHT, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_set_corner_preset(
    engine: *mut GooeyEngine,
    instrument: u32,
    corner: u32,
    preset_id: u32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let corner_idx = corner as usize;
    if corner_idx >= 4 {
        return;
    }
    if let Some(voice) = engine.voice_mut(instrument as usize) {
        voice.blend_corner_presets[corner_idx] = preset_id;
        voice.blender.set_corner_preset(corner, preset_id);
    }
}

/// Get the preset ID at a corner
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
/// * `corner` - Corner position (BLEND_CORNER_BOTTOM_LEFT, etc.)
///
/// # Returns
/// Preset ID, or 0xFFFFFFFF if invalid
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_get_corner_preset(
    engine: *const GooeyEngine,
    instrument: u32,
    corner: u32,
) -> u32 {
    if engine.is_null() {
        return 0xFFFFFFFF;
    }
    let engine = &*engine;
    let corner_idx = corner as usize;
    if corner_idx >= 4 {
        return 0xFFFFFFFF;
    }
    engine
        .voice(instrument as usize)
        .map_or(0xFFFFFFFF, |v| v.blend_corner_presets[corner_idx])
}

/// Reset blend corners to default presets
///
/// Restores the default corner configuration for an instrument.
/// For kick: BL=Tight, BR=Punch, TL=Loose, TR=Dirt
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `instrument` - Instrument ID (INSTRUMENT_KICK, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_blend_reset_corners(
    engine: *mut GooeyEngine,
    instrument: u32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    if let Some(voice) = engine.voice_mut(instrument as usize) {
        let inst_type = voice.instrument.instrument_type();
        voice.blender = ChannelBlender::default_for_type(inst_type);
        voice.blend_corner_presets = ChannelBlender::default_corner_preset_ids(inst_type);
    }
}

// =============================================================================
// Poly Synth — chord playback via music theory
// =============================================================================

// Preset IDs
pub const POLY_PRESET_DEFAULT: u32 = 0;
pub const POLY_PRESET_PAD: u32 = 1;
pub const POLY_PRESET_PLUCK: u32 = 2;
pub const POLY_PRESET_KEYS: u32 = 3;
pub const POLY_PRESET_STRINGS: u32 = 4;
pub const POLY_PRESET_COUNT: u32 = 5;

/// Queued chord target: the engine's polyphonic synth.
pub const GOOEY_CHORD_TARGET_POLY: u32 = 0;
/// Queued chord target: a registered multi-sample piano.
pub const GOOEY_CHORD_TARGET_PIANO: u32 = 1;
/// The chord follows note-on and explicit release events (the zero-initialized default).
pub const GOOEY_CHORD_GATE_HELD: u32 = 0;
/// The chord releases after the synth's attack and decay or the piano sample's attack.
pub const GOOEY_CHORD_GATE_STRUCK: u32 = 1;
/// Chord-loop timeline resolution in ticks per quarter note.
pub const GOOEY_CHORD_LOOP_TICKS_PER_QUARTER: u32 = 96;
/// Maximum events accepted in one immutable chord-loop snapshot.
pub const GOOEY_CHORD_LOOP_MAX_EVENTS: u32 = 512;
/// Deterministically choose the lowest-cost cyclic voice leading.
pub const GOOEY_VOICE_LEADING_BEST: u32 = 0;
/// Choose a seeded, near-optimal cyclic voicing variation.
pub const GOOEY_VOICE_LEADING_RANDOM: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyChordEvent {
    pub target: u32,
    pub target_id: u32,
    pub chord_set: u32,
    pub root: u32,
    pub scale_type: u32,
    pub degree: u32,
    pub voicing: u32,
    pub preset: u32,
    pub octave: i32,
    pub velocity: f32,
    /// `GOOEY_CHORD_GATE_HELD` or `GOOEY_CHORD_GATE_STRUCK`.
    pub gate: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyChordLoopEvent {
    pub start_tick: u32,
    pub duration_ticks: u32,
    pub chord: GooeyChordEvent,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyPolyParamValue {
    pub param: u32,
    pub value: f32,
}

// Clean poly parameter ABI. All values are normalized 0-1; pitch and filter
// envelope amounts use 0.5 as their neutral point.
pub const POLY_PARAM_OSC_A_WAVEFORM: u32 = crate::instruments::POLY_PARAM_OSC_A_WAVEFORM;
pub const POLY_PARAM_OSC_A_LEVEL: u32 = crate::instruments::POLY_PARAM_OSC_A_LEVEL;
pub const POLY_PARAM_OSC_B_WAVEFORM: u32 = crate::instruments::POLY_PARAM_OSC_B_WAVEFORM;
pub const POLY_PARAM_OSC_B_LEVEL: u32 = crate::instruments::POLY_PARAM_OSC_B_LEVEL;
pub const POLY_PARAM_DETUNE: u32 = crate::instruments::POLY_PARAM_DETUNE;
pub const POLY_PARAM_STEREO_WIDTH: u32 = crate::instruments::POLY_PARAM_STEREO_WIDTH;
pub const POLY_PARAM_AMP_ATTACK: u32 = crate::instruments::POLY_PARAM_AMP_ATTACK;
pub const POLY_PARAM_AMP_DECAY: u32 = crate::instruments::POLY_PARAM_AMP_DECAY;
pub const POLY_PARAM_AMP_SUSTAIN: u32 = crate::instruments::POLY_PARAM_AMP_SUSTAIN;
pub const POLY_PARAM_AMP_RELEASE: u32 = crate::instruments::POLY_PARAM_AMP_RELEASE;
pub const POLY_PARAM_AMP_ATTACK_CURVE: u32 = crate::instruments::POLY_PARAM_AMP_ATTACK_CURVE;
pub const POLY_PARAM_AMP_FALL_CURVE: u32 = crate::instruments::POLY_PARAM_AMP_FALL_CURVE;
pub const POLY_PARAM_PITCH_ENV_AMOUNT: u32 = crate::instruments::POLY_PARAM_PITCH_ENV_AMOUNT;
pub const POLY_PARAM_PITCH_ATTACK: u32 = crate::instruments::POLY_PARAM_PITCH_ATTACK;
pub const POLY_PARAM_PITCH_DECAY: u32 = crate::instruments::POLY_PARAM_PITCH_DECAY;
pub const POLY_PARAM_PITCH_SUSTAIN: u32 = crate::instruments::POLY_PARAM_PITCH_SUSTAIN;
pub const POLY_PARAM_PITCH_RELEASE: u32 = crate::instruments::POLY_PARAM_PITCH_RELEASE;
pub const POLY_PARAM_PITCH_ATTACK_CURVE: u32 = crate::instruments::POLY_PARAM_PITCH_ATTACK_CURVE;
pub const POLY_PARAM_PITCH_FALL_CURVE: u32 = crate::instruments::POLY_PARAM_PITCH_FALL_CURVE;
pub const POLY_PARAM_FILTER_CUTOFF: u32 = crate::instruments::POLY_PARAM_FILTER_CUTOFF;
pub const POLY_PARAM_FILTER_RESONANCE: u32 = crate::instruments::POLY_PARAM_FILTER_RESONANCE;
pub const POLY_PARAM_FILTER_ENV_AMOUNT: u32 = crate::instruments::POLY_PARAM_FILTER_ENV_AMOUNT;
pub const POLY_PARAM_FILTER_ATTACK: u32 = crate::instruments::POLY_PARAM_FILTER_ATTACK;
pub const POLY_PARAM_FILTER_DECAY: u32 = crate::instruments::POLY_PARAM_FILTER_DECAY;
pub const POLY_PARAM_FILTER_SUSTAIN: u32 = crate::instruments::POLY_PARAM_FILTER_SUSTAIN;
pub const POLY_PARAM_FILTER_RELEASE: u32 = crate::instruments::POLY_PARAM_FILTER_RELEASE;
pub const POLY_PARAM_FILTER_ATTACK_CURVE: u32 = crate::instruments::POLY_PARAM_FILTER_ATTACK_CURVE;
pub const POLY_PARAM_FILTER_FALL_CURVE: u32 = crate::instruments::POLY_PARAM_FILTER_FALL_CURVE;
pub const POLY_PARAM_SATURATION: u32 = crate::instruments::POLY_PARAM_SATURATION;
pub const POLY_PARAM_VOLUME: u32 = crate::instruments::POLY_PARAM_VOLUME;
pub const POLY_PARAM_COUNT: u32 = crate::instruments::POLY_PARAM_COUNT;

pub const POLY_MOD_SOURCE_VELOCITY: u32 = PolyModSource::Velocity as u32;
pub const POLY_MOD_SOURCE_KEY_POSITION: u32 = PolyModSource::KeyPosition as u32;
pub const POLY_MOD_ROUTE_COUNT: u32 = crate::instruments::POLY_MOD_ROUTE_COUNT as u32;

/// One velocity/key modulation route. `depth` and `key_scale` are bipolar
/// -1..1 values; `curve` is normalized 0..1 with 0.5 equal to linear.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GooeyPolyModRoute {
    pub enabled: bool,
    pub source: u32,
    pub destination: u32,
    pub depth: f32,
    pub curve: f32,
    pub key_scale: f32,
}

impl GooeyPolyModRoute {
    fn into_route(self) -> Option<PolyModRoute> {
        PolyModRoute {
            enabled: self.enabled,
            source: PolyModSource::from_id(self.source)?,
            destination: self.destination,
            depth: self.depth,
            curve: self.curve,
            key_scale: self.key_scale,
        }
        .validated()
    }
}

impl From<PolyModRoute> for GooeyPolyModRoute {
    fn from(route: PolyModRoute) -> Self {
        Self {
            enabled: route.enabled,
            source: route.source.id(),
            destination: route.destination,
            depth: route.depth,
            curve: route.curve,
            key_scale: route.key_scale,
        }
    }
}

// Scale type IDs
pub const SCALE_MAJOR: u32 = 0;
pub const SCALE_MINOR: u32 = 1;

// Chord set (harmonic palette) IDs.
//
// A chord set decides what each of the seven chord pads plays for a given key.
// Sets 0-4 are the plain diatonic levels: pad `n` is scale degree `n` stacked
// to triads, 7ths, 9ths, 11ths or 13ths. Set 5, Neo Soul, is a stylistic
// palette whose pads may sit outside the key (pad 6 is a borrowed bVII9).
pub const CHORD_SET_TRIADS: u32 = 0;
pub const CHORD_SET_SEVENTHS: u32 = 1;
pub const CHORD_SET_NINTHS: u32 = 2;
pub const CHORD_SET_ELEVENTHS: u32 = 3;
pub const CHORD_SET_THIRTEENTHS: u32 = 4;
pub const CHORD_SET_NEO_SOUL: u32 = 5;
/// One past the highest valid chord set id.
pub const CHORD_SET_COUNT: u32 = 6;
/// Pads in every chord set. A `degree` argument is always a pad index 0-6.
pub const CHORD_SET_PAD_COUNT: u32 = 7;

// Voicing type IDs
pub const VOICING_ROOT_POSITION: u32 = 0;
pub const VOICING_FIRST_INVERSION: u32 = 1;
pub const VOICING_SECOND_INVERSION: u32 = 2;
pub const VOICING_THIRD_INVERSION: u32 = 3;
pub const VOICING_OPEN: u32 = 4;
pub const VOICING_DROP2: u32 = 5;
pub const VOICING_DROP3: u32 = 6;
pub const VOICING_SPREAD: u32 = 7;
pub const VOICING_SHELL: u32 = 8;
pub const VOICING_ROOTLESS: u32 = 9;

fn voicing_from_id(id: u32) -> VoicingType {
    match id {
        VOICING_FIRST_INVERSION => VoicingType::FirstInversion,
        VOICING_SECOND_INVERSION => VoicingType::SecondInversion,
        VOICING_THIRD_INVERSION => VoicingType::ThirdInversion,
        VOICING_OPEN => VoicingType::OpenVoicing,
        VOICING_DROP2 => VoicingType::Drop2,
        VOICING_DROP3 => VoicingType::Drop3,
        VOICING_SPREAD => VoicingType::Spread,
        VOICING_SHELL => VoicingType::Shell,
        VOICING_ROOTLESS => VoicingType::Rootless,
        _ => VoicingType::RootPosition,
    }
}

fn checked_voicing_from_id(id: u32) -> Option<VoicingType> {
    match id {
        VOICING_ROOT_POSITION => Some(VoicingType::RootPosition),
        VOICING_FIRST_INVERSION => Some(VoicingType::FirstInversion),
        VOICING_SECOND_INVERSION => Some(VoicingType::SecondInversion),
        VOICING_THIRD_INVERSION => Some(VoicingType::ThirdInversion),
        VOICING_OPEN => Some(VoicingType::OpenVoicing),
        VOICING_DROP2 => Some(VoicingType::Drop2),
        VOICING_DROP3 => Some(VoicingType::Drop3),
        VOICING_SPREAD => Some(VoicingType::Spread),
        VOICING_SHELL => Some(VoicingType::Shell),
        VOICING_ROOTLESS => Some(VoicingType::Rootless),
        _ => None,
    }
}

fn voicing_id(voicing: VoicingType) -> u32 {
    match voicing {
        VoicingType::RootPosition => VOICING_ROOT_POSITION,
        VoicingType::FirstInversion => VOICING_FIRST_INVERSION,
        VoicingType::SecondInversion => VOICING_SECOND_INVERSION,
        VoicingType::ThirdInversion => VOICING_THIRD_INVERSION,
        VoicingType::OpenVoicing => VOICING_OPEN,
        VoicingType::Drop2 => VOICING_DROP2,
        VoicingType::Drop3 => VOICING_DROP3,
        VoicingType::Spread => VOICING_SPREAD,
        VoicingType::Shell => VOICING_SHELL,
        VoicingType::Rootless => VOICING_ROOTLESS,
    }
}

fn scale_from_id(id: u32) -> ScaleType {
    match id {
        SCALE_MINOR => ScaleType::NaturalMinor,
        _ => ScaleType::Major,
    }
}

fn root_from_id(id: u32) -> NoteName {
    NoteName::from_index(id as u8 % 12)
}

/// Resolve a pad press to a concrete chord.
///
/// Returns `None` only for an unknown `chord_set`. `root`, `scale_type` and
/// `degree` all wrap or fall back like the rest of the harmony ABI, but an
/// unknown palette is rejected outright: silently substituting one would play
/// audibly wrong chords rather than merely shifting a key.
fn resolve_chord(chord_set: u32, root: u32, scale_type: u32, degree: u32) -> Option<Chord> {
    let set = ChordSet::from_id(chord_set)?;
    Some(set.chord(&resolve_key(root, scale_type), degree as usize))
}

fn resolve_key(root: u32, scale_type: u32) -> Key {
    Key::new(root_from_id(root), scale_from_id(scale_type))
}

fn factory_poly_preset_config(id: u32) -> Option<PolySynthConfig> {
    match id {
        POLY_PRESET_DEFAULT => Some(PolySynthConfig::default()),
        POLY_PRESET_PAD => Some(PolySynthConfig::pad()),
        POLY_PRESET_PLUCK => Some(PolySynthConfig::pluck()),
        POLY_PRESET_KEYS => Some(PolySynthConfig::keys()),
        POLY_PRESET_STRINGS => Some(PolySynthConfig::strings()),
        _ => None,
    }
}

fn factory_poly_presets() -> [PolySynthConfig; POLY_PRESET_COUNT as usize] {
    [
        PolySynthConfig::default(),
        PolySynthConfig::pad(),
        PolySynthConfig::pluck(),
        PolySynthConfig::keys(),
        PolySynthConfig::strings(),
    ]
}

fn valid_poly_preset_index(preset: u32) -> Option<usize> {
    (preset < POLY_PRESET_COUNT).then_some(preset as usize)
}

/// Trigger a diatonic seventh chord from a key.
///
/// Equivalent to `gooey_engine_poly_trigger_chord_set` with
/// `CHORD_SET_SEVENTHS`, and kept for hosts written before chord sets existed.
/// This legacy entry point mutates live DSP and must be serialized with render;
/// concurrent hosts must use `gooey_engine_chord_enqueue_trigger` instead.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `root` - Root note (0=C, 1=C#, 2=D, ... 11=B)
/// * `scale_type` - Scale (SCALE_MAJOR=0, SCALE_MINOR=1)
/// * `degree` - Diatonic degree (0-6, i.e. I through VII)
/// * `voicing` - Voicing type ID (VOICING_ROOT_POSITION, etc.)
/// * `preset` - Preset ID (POLY_PRESET_DEFAULT, etc.)
/// * `octave` - Base octave (typically 3-5)
/// * `velocity` - Note velocity (0.0-1.0)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_trigger_chord(
    engine: *mut GooeyEngine,
    root: u32,
    scale_type: u32,
    degree: u32,
    voicing: u32,
    preset: u32,
    octave: i32,
    velocity: f32,
) {
    gooey_engine_poly_trigger_chord_set(
        engine,
        CHORD_SET_SEVENTHS,
        root,
        scale_type,
        degree,
        voicing,
        preset,
        octave,
        velocity,
    );
}

/// Trigger a chord pad from a chord set.
///
/// Looks up pad `degree` of `chord_set` in the key given by `root` and
/// `scale_type`, applies the requested voicing, releases anything currently
/// sounding and triggers the new notes on the poly synth. The press is also
/// stamped into the performance clip (including `chord_set`) when the recorder
/// is armed and the transport is running.
///
/// Does nothing at all — no release, no recording — when `engine` is null,
/// `chord_set` is not below `CHORD_SET_COUNT`, or `preset` is not a valid
/// preset id.
/// This legacy entry point mutates live DSP and must be serialized with render;
/// concurrent hosts must use `gooey_engine_chord_enqueue_trigger` instead.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `chord_set` - Chord set ID (CHORD_SET_SEVENTHS, CHORD_SET_NEO_SOUL, ...)
/// * `root` - Key root note (0=C, 1=C#, 2=D, ... 11=B)
/// * `scale_type` - Scale (SCALE_MAJOR=0, SCALE_MINOR=1)
/// * `degree` - Pad index (0-6); higher values wrap
/// * `voicing` - Voicing type ID (VOICING_ROOT_POSITION, etc.)
/// * `preset` - Preset ID (POLY_PRESET_DEFAULT, etc.)
/// * `octave` - Base octave (typically 3-5)
/// * `velocity` - Note velocity (0.0-1.0)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn gooey_engine_poly_trigger_chord_set(
    engine: *mut GooeyEngine,
    chord_set: u32,
    root: u32,
    scale_type: u32,
    degree: u32,
    voicing: u32,
    preset: u32,
    octave: i32,
    velocity: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;

    // An unknown palette is rejected before anything audible happens.
    let Some(chord) = resolve_chord(chord_set, root, scale_type, degree) else {
        return;
    };
    let voicing_type = voicing_from_id(voicing);
    let octave_clamped = octave.clamp(0, 8) as i8;
    let velocity = velocity.clamp(0.0, 1.0);

    // Apply the engine's editable preset copy as smoothed targets. Invalid ids
    // fail without releasing the current chord or changing active state.
    if !engine.apply_legacy_poly_preset(preset) {
        return;
    }

    // Apply voicing to get MIDI notes
    let midi_notes = apply_voicing(&chord, voicing_type, octave_clamped);

    // Release any currently sounding notes, then trigger the new chord
    engine
        .melody
        .set_harmony_in_key(chord, resolve_key(root, scale_type));
    engine.poly_synth.release_all();
    for note in &midi_notes {
        engine.poly_synth.trigger_note(*note, velocity);
    }

    // Stamp into the performance clip when record-armed and transport is running.
    // Playback-driven triggers set applying_playback and are ignored.
    let _ = engine.performance.record_chord_on(
        chord_set, root, scale_type, degree, voicing, preset, octave, velocity,
    );
}

/// Release all sounding poly synth notes. This legacy entry point must be
/// serialized with render; concurrent hosts must use
/// `gooey_engine_chord_enqueue_release_all` instead.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_release(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    engine.poly_synth.release_all();
    let _ = engine.performance.record_chord_off();
}

/// Set the active editable poly synth preset.
///
/// # Arguments
/// * `engine` - Pointer to a GooeyEngine
/// * `preset` - Preset ID (POLY_PRESET_DEFAULT, etc.)
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_set_preset(
    engine: *mut GooeyEngine,
    preset: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    engine.poly_control.set_active_preset(preset)
}

/// Return the active `POLY_PRESET_*` id, or `POLY_PRESET_DEFAULT` for null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_get_preset(engine: *const GooeyEngine) -> u32 {
    engine.as_ref().map_or(POLY_PRESET_DEFAULT, |engine| {
        engine.poly_control.active_preset()
    })
}

fn prepare_ffi_chord(event: GooeyChordEvent) -> Option<PreparedChordEvent> {
    if event.target != GOOEY_CHORD_TARGET_POLY && event.target != GOOEY_CHORD_TARGET_PIANO {
        return None;
    }
    if event.target == GOOEY_CHORD_TARGET_POLY && event.preset >= POLY_PRESET_COUNT {
        return None;
    }
    let gate = match event.gate {
        GOOEY_CHORD_GATE_HELD => ChordGate::Held,
        GOOEY_CHORD_GATE_STRUCK => ChordGate::Struck,
        _ => return None,
    };
    let mut prepared = prepare_chord_event(
        event.target,
        event.target_id,
        event.chord_set,
        event.root,
        event.scale_type,
        event.degree,
        event.voicing,
        event.preset,
        event.octave,
        event.velocity,
    )?;
    prepared.event.gate = gate;
    Some(prepared)
}

/// Rewrite only the named voicings in a caller-owned chord progression.
///
/// The chords are scored as a cycle, including the transition from the last
/// event back to the first. `GOOEY_VOICE_LEADING_BEST` is deterministic;
/// `GOOEY_VOICE_LEADING_RANDOM` uses `seed` to choose a changed, near-optimal
/// variation. Target, target id, preset, octave, velocity and gate are never
/// modified. This is a pure music-theory operation and requires no engine.
///
/// Returns false for an unknown strategy, more than
/// `GOOEY_CHORD_LOOP_MAX_EVENTS`, a null pointer with a nonzero count, or any
/// invalid harmony field. Validation completes before the first write, so a
/// failed call never partially changes the array. A zero count is a successful
/// no-op and permits a null pointer.
///
/// # Safety
/// `events` may be null when `event_count` is zero; otherwise it must point to
/// `event_count` readable and writable `GooeyChordEvent` values.
#[no_mangle]
pub unsafe extern "C" fn gooey_chord_progression_transform_voicings(
    events: *mut GooeyChordEvent,
    event_count: u32,
    strategy: u32,
    seed: u64,
) -> bool {
    let strategy = match strategy {
        GOOEY_VOICE_LEADING_BEST => VoiceLeadingStrategy::Best,
        GOOEY_VOICE_LEADING_RANDOM => VoiceLeadingStrategy::Randomized { seed },
        _ => return false,
    };
    if event_count > GOOEY_CHORD_LOOP_MAX_EVENTS {
        return false;
    }
    if event_count == 0 {
        return true;
    }
    if events.is_null() {
        return false;
    }

    let events = std::slice::from_raw_parts_mut(events, event_count as usize);
    let mut progression = Vec::with_capacity(events.len());
    for event in events.iter() {
        if event.root >= 12
            || (event.scale_type != SCALE_MAJOR && event.scale_type != SCALE_MINOR)
            || event.degree as usize >= PADS_PER_SET
            || !(0..=8).contains(&event.octave)
        {
            return false;
        }
        let Some(set) = ChordSet::from_id(event.chord_set) else {
            return false;
        };
        let Some(current_voicing) = checked_voicing_from_id(event.voicing) else {
            return false;
        };
        let key = Key::new(root_from_id(event.root), scale_from_id(event.scale_type));
        let chord = set.chord(&key, event.degree as usize);
        if !available_voicings(&chord.quality).contains(&current_voicing) {
            return false;
        }
        progression.push(ProgressionChord {
            chord,
            octave: event.octave as i8,
            current_voicing,
        });
    }

    let transformed = transform_progression_voicings(&progression, strategy);
    debug_assert_eq!(events.len(), transformed.len());
    for (event, voicing) in events.iter_mut().zip(transformed) {
        event.voicing = voicing_id(voicing);
    }
    true
}

/// Queue a chord gesture for the next available render-buffer boundary.
/// Safe for a control thread to call concurrently with rendering. Returns
/// whether the command was accepted, not whether every piano note was mapped.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer. `event` must be null
/// or point to a readable `GooeyChordEvent` for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_enqueue_trigger(
    engine: *const GooeyEngine,
    event: *const GooeyChordEvent,
) -> bool {
    let (Some(engine), Some(event)) = (engine.as_ref(), event.as_ref()) else {
        return false;
    };
    prepare_ffi_chord(*event).is_some_and(|event| engine.chord_control.enqueue_trigger(event))
}

/// Queue release of the currently controlled chord at the next render boundary.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_enqueue_release_all(
    engine: *const GooeyEngine,
) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.chord_control.enqueue_release_all())
}

/// Validate, copy, and stage a complete chord-loop snapshot. While transport
/// is running, the newest accepted snapshot takes effect on the first sample
/// of the next render buffer without resetting transport phase. The chord
/// under the playhead is struck when the snapshot installs.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer. When `event_count` is
/// nonzero, `events` must reference that many readable events for this call.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_loop_replace(
    engine: *const GooeyEngine,
    events: *const GooeyChordLoopEvent,
    event_count: u32,
    length_ticks: u32,
) -> u64 {
    chord_loop_replace(engine, events, event_count, length_ticks, true)
}

/// Like `gooey_engine_chord_loop_replace`, but a chord already sounding when
/// the snapshot installs keeps ringing instead of being struck again. The new
/// clip is first heard at its next event boundary, which suits edits such as
/// re-voicing a progression that should not interrupt playback. A rest under
/// the playhead in the new clip still releases the sounding chord.
///
/// # Safety
/// Same contract as `gooey_engine_chord_loop_replace`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_loop_replace_preserving_sounding(
    engine: *const GooeyEngine,
    events: *const GooeyChordLoopEvent,
    event_count: u32,
    length_ticks: u32,
) -> u64 {
    chord_loop_replace(engine, events, event_count, length_ticks, false)
}

unsafe fn chord_loop_replace(
    engine: *const GooeyEngine,
    events: *const GooeyChordLoopEvent,
    event_count: u32,
    length_ticks: u32,
    retrigger_sounding: bool,
) -> u64 {
    let Some(engine) = engine.as_ref() else {
        return 0;
    };
    if event_count > GOOEY_CHORD_LOOP_MAX_EVENTS
        || length_ticks == 0
        || (event_count > 0 && events.is_null())
    {
        return 0;
    }
    let source = if event_count == 0 {
        &[][..]
    } else {
        slice::from_raw_parts(events, event_count as usize)
    };
    let mut prepared = Vec::with_capacity(source.len());
    for source_event in source {
        let Some(mut event) = prepare_ffi_chord(source_event.chord) else {
            return 0;
        };
        event.event.start_tick = source_event.start_tick;
        event.event.duration_ticks = source_event.duration_ticks;
        prepared.push(event);
    }
    engine
        .chord_control
        .replace(prepared, length_ticks, retrigger_sounding)
}

/// Clear the shared performance timeline at the next render boundary.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_loop_clear(engine: *const GooeyEngine) -> u64 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.chord_control.clear())
}

/// Return the generation most recently installed by the render thread.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_loop_get_applied_generation(
    engine: *const GooeyEngine,
) -> u64 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.chord_control.applied_generation())
}

/// Set the strike strength used by future piano chord-loop triggers. This does
/// not replace the clip or touch the chord currently sounding. Non-piano loop
/// events and direct chord triggers keep their event velocities.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_chord_loop_set_piano_velocity(
    engine: *const GooeyEngine,
    velocity: f32,
) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.chord_control.set_loop_piano_velocity(velocity))
}

/// Atomically stage a complete set of normalized edits for one preset.
///
/// # Safety
/// `engine` must be null or a valid live engine pointer. When `value_count` is
/// nonzero, `values` must reference that many readable values for this call.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_set_preset_params(
    engine: *const GooeyEngine,
    preset: u32,
    values: *const GooeyPolyParamValue,
    value_count: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if preset >= POLY_PRESET_COUNT || (value_count > 0 && values.is_null()) {
        return false;
    }
    if value_count == 0 {
        return true;
    }
    let source = slice::from_raw_parts(values, value_count as usize);
    let copied: Vec<(u32, f32)> = source
        .iter()
        .map(|value| (value.param, value.value))
        .collect();
    engine.poly_control.set_params(preset, &copied)
}

// =============================================================================
// Performance recording (live chord clips)
// =============================================================================

/// Continuous overdub: stay armed across loop wraps.
pub const PERF_RECORD_MODE_OVERDUB: u32 = crate::performance::PERF_RECORD_MODE_OVERDUB;
/// Punch-out: auto-disarm after one full clip length of active recording.
pub const PERF_RECORD_MODE_PUNCH_OUT: u32 = crate::performance::PERF_RECORD_MODE_PUNCH_OUT;

/// Arm or disarm performance recording.
///
/// When armed while transport is running, capture begins at the next loop
/// boundary (tick 0). When armed while stopped, capture begins when transport
/// starts at tick 0 (or waits for the next loop start if transport starts mid-bar).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_set_record_armed(engine: *mut GooeyEngine, armed: bool) {
    if engine.is_null() {
        return;
    }
    (*engine).performance.set_armed(armed);
}

/// Returns true if performance record-arm is on.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_is_record_armed(engine: *const GooeyEngine) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine).performance.is_armed()
}

/// Returns true if the engine is currently capturing performance events
/// (armed, transport running, and inside the active capture window).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_is_recording(engine: *const GooeyEngine) -> bool {
    if engine.is_null() {
        return false;
    }
    (*engine).performance.is_recording()
}

/// Set the performance record mode.
///
/// `mode` is `PERF_RECORD_MODE_OVERDUB` (0) or `PERF_RECORD_MODE_PUNCH_OUT` (1).
/// Invalid values are ignored.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_set_record_mode(engine: *mut GooeyEngine, mode: u32) {
    if engine.is_null() {
        return;
    }
    if let Some(m) = RecordMode::from_u32(mode) {
        (*engine).performance.set_mode(m);
    }
}

/// Get the performance record mode (`PERF_RECORD_MODE_*`).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_record_mode(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return PERF_RECORD_MODE_PUNCH_OUT;
    }
    (*engine).performance.mode().as_u32()
}

/// Clear all events from the performance clip.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_clear_clip(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }
    (*engine).performance.clear_clip();
}

/// Number of events in the performance clip.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_event_count(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return 0;
    }
    (*engine).performance.event_count() as u32
}

/// Read one performance clip event by index.
///
/// Returns false if the engine pointer is null or `index` is out of range.
/// Output pointers may be null to skip fields.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
/// Writable out-pointers must be valid for `T` or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_event(
    engine: *const GooeyEngine,
    index: u32,
    start_tick: *mut u32,
    duration_ticks: *mut u32,
    root: *mut u32,
    scale_type: *mut u32,
    degree: *mut u32,
    voicing: *mut u32,
    preset: *mut u32,
    octave: *mut i32,
    velocity: *mut f32,
) -> bool {
    if engine.is_null() {
        return false;
    }
    let Some(event) = (*engine).performance.event(index as usize) else {
        return false;
    };
    if !start_tick.is_null() {
        *start_tick = event.start_tick;
    }
    if !duration_ticks.is_null() {
        *duration_ticks = event.duration_ticks;
    }
    if !root.is_null() {
        *root = event.root;
    }
    if !scale_type.is_null() {
        *scale_type = event.scale_type;
    }
    if !degree.is_null() {
        *degree = event.degree;
    }
    if !voicing.is_null() {
        *voicing = event.voicing;
    }
    if !preset.is_null() {
        *preset = event.preset;
    }
    if !octave.is_null() {
        *octave = event.octave;
    }
    if !velocity.is_null() {
        *velocity = event.velocity;
    }
    true
}

/// Read the chord set id of one performance clip event.
///
/// Kept separate from `gooey_engine_perf_get_event` so that function's
/// positional argument list stays source-compatible for existing hosts.
/// Returns `CHORD_SET_SEVENTHS` — what legacy triggers record — when `engine`
/// is null or `index` is out of range.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_event_chord_set(
    engine: *const GooeyEngine,
    index: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.performance.event(index as usize))
        .map_or(CHORD_SET_SEVENTHS, |event| event.chord_set)
}

/// Number of recorded live sampler hits in the shared performance clip.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_sampler_event_count(
    engine: *const GooeyEngine,
) -> u32 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.performance.sampler_event_count() as u32)
}

/// Read one recorded sampler hit. Output pointers may be null to skip fields.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_sampler_event(
    engine: *const GooeyEngine,
    index: u32,
    start_tick: *mut u32,
    rack: *mut u32,
    slot: *mut u32,
    velocity: *mut f32,
) -> bool {
    let Some(event) = engine
        .as_ref()
        .and_then(|engine| engine.performance.sampler_event(index as usize))
    else {
        return false;
    };
    if !start_tick.is_null() {
        *start_tick = event.start_tick;
    }
    if !rack.is_null() {
        *rack = event.rack;
    }
    if !slot.is_null() {
        *slot = event.slot;
    }
    if !velocity.is_null() {
        *velocity = event.velocity;
    }
    true
}

/// Clip length in ticks (Stage 1: always 384 = 16 steps × 24 ticks).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_length_ticks(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return 0;
    }
    (*engine).performance.length_ticks()
}

/// Clip length in sixteenth-note steps (Stage 1: always 16).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_perf_get_length_steps(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return 0;
    }
    (*engine).performance.length_steps()
}

/// Set one normalized parameter on the active editable preset and live synth.
/// Returns false for null, unknown, or non-finite input without changing state.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_set_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let preset = engine.poly_control.active_preset();
    engine.poly_control.set_param(preset, param, value)
}

/// Get the target value of one active poly parameter, or NaN when invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_get_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.poly_control.active_param(param))
        .unwrap_or(f32::NAN)
}

// =============================================================================
// Chord-aware live melody
// =============================================================================

/// Melody note pool: only the latched chord's own tones.
pub const MELODY_NOTE_POOL_CHORD: u32 = 0;
/// Melody note pool (default): chord tones plus the key's tensions that do not
/// clash with the chord, such as the 9th and 6th over a major triad but not
/// the 4th a half step above its third.
pub const MELODY_NOTE_POOL_KEY: u32 = 1;

/// Begin a melodic gesture from an intended MIDI note.
///
/// The note is snapped to the nearest eligible pitch for the most recently
/// triggered chord; see `gooey_engine_melody_set_note_pool`. Returns the
/// sounding MIDI note, or -1 when the input is invalid or no harmony has been
/// established yet. A valid gesture begun before the first chord is retained
/// silently and starts when a chord later becomes active.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_note_on(
    engine: *mut GooeyEngine,
    input_note: u32,
    velocity: f32,
) -> i32 {
    if input_note > 127 || !velocity.is_finite() {
        return -1;
    }
    let Some(engine) = engine.as_mut() else {
        return -1;
    };
    engine
        .melody
        .note_on(input_note as u8, velocity.clamp(0.0, 1.0))
        .map_or(-1, i32::from)
}

/// Move an active melodic gesture to another intended MIDI note.
///
/// Retuning is legato: when quantization chooses a different pitch, the
/// held synth voice changes pitch without restarting its envelopes or phase.
/// Returns -1 for invalid input, when no gesture is held, or while a valid
/// pre-harmony gesture is still silent.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_update_note(
    engine: *mut GooeyEngine,
    input_note: u32,
) -> i32 {
    if input_note > 127 {
        return -1;
    }
    engine
        .as_mut()
        .and_then(|engine| engine.melody.update_note(input_note as u8))
        .map_or(-1, i32::from)
}

/// End the active melodic gesture without releasing accompaniment voices.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_note_off(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_mut() {
        engine.melody.note_off();
    }
}

/// Return the currently sounding quantized MIDI note, or -1 when silent.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_get_note(engine: *const GooeyEngine) -> i32 {
    engine
        .as_ref()
        .and_then(|engine| engine.melody.sounding_note())
        .map_or(-1, i32::from)
}

/// Return whether a valid chord has been latched for melody quantization.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_has_harmony(engine: *const GooeyEngine) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.melody.has_harmony())
}

/// Clear the latched chord and end any held melody gesture.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_clear_harmony(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_mut() {
        engine.melody.clear_harmony();
    }
}

/// Choose which pitches the melody may land on (`MELODY_NOTE_POOL_*`). A held
/// gesture retunes to the new pool immediately. Returns false for a null
/// engine or an unknown pool, leaving the current pool unchanged.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_set_note_pool(
    engine: *mut GooeyEngine,
    pool: u32,
) -> bool {
    let pool = match pool {
        MELODY_NOTE_POOL_CHORD => MelodyNotePool::Chord,
        MELODY_NOTE_POOL_KEY => MelodyNotePool::ChordAndKey,
        _ => return false,
    };
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    engine.melody.set_note_pool(pool);
    true
}

/// Return the current `MELODY_NOTE_POOL_*`, or the default for a null engine.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_get_note_pool(engine: *const GooeyEngine) -> u32 {
    let pool = engine.as_ref().map_or(MelodyNotePool::default(), |engine| {
        engine.melody.note_pool()
    });
    match pool {
        MelodyNotePool::Chord => MELODY_NOTE_POOL_CHORD,
        MelodyNotePool::ChordAndKey => MELODY_NOTE_POOL_KEY,
    }
}

/// Set one normalized `POLY_PARAM_*` value on the independent melody synth.
/// Returns false for a null engine, an unknown parameter, or non-finite input.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_set_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) -> bool {
    engine
        .as_mut()
        .is_some_and(|engine| engine.melody.set_param(param, value))
}

/// Get one melody-synth parameter target, or NaN when invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_melody_get_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.melody.param(param))
        .unwrap_or(f32::NAN)
}

/// Edit one normalized parameter on any per-engine preset copy. Editing the
/// active preset also updates the live synth through its parameter smoother.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_set_preset_param(
    engine: *mut GooeyEngine,
    preset: u32,
    param: u32,
    value: f32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    engine.poly_control.set_param(preset, param, value)
}

/// Get one parameter from an editable preset copy, or NaN when invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_get_preset_param(
    engine: *const GooeyEngine,
    preset: u32,
    param: u32,
) -> f32 {
    let Some(engine) = engine.as_ref() else {
        return f32::NAN;
    };
    engine.poly_control.param(preset, param).unwrap_or(f32::NAN)
}

/// Restore one editable preset to its factory parameters and routes.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_reset_preset(
    engine: *mut GooeyEngine,
    preset: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let Some(config) = factory_poly_preset_config(preset) else {
        return false;
    };
    engine.poly_control.reset_preset(preset, config)
}

/// Set one of eight modulation routes on an editable preset.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_set_mod_route(
    engine: *mut GooeyEngine,
    preset: u32,
    slot: u32,
    route: GooeyPolyModRoute,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let Some(route) = route.into_route() else {
        return false;
    };
    engine
        .poly_control
        .set_mod_route(preset, slot as usize, route)
}

/// Copy one modulation route into `out_route`. Returns false for invalid ids
/// or a null output pointer and never writes partial state.
///
/// # Safety
/// `engine` and `out_route` must be valid pointers, or may be null to fail.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_get_mod_route(
    engine: *const GooeyEngine,
    preset: u32,
    slot: u32,
    out_route: *mut GooeyPolyModRoute,
) -> bool {
    let (Some(engine), Some(out_route)) = (engine.as_ref(), out_route.as_mut()) else {
        return false;
    };
    let Some(route) = engine.poly_control.mod_route(preset, slot as usize) else {
        return false;
    };
    *out_route = route.into();
    true
}

/// Disable and reset one modulation route on an editable preset.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_poly_clear_mod_route(
    engine: *mut GooeyEngine,
    preset: u32,
    slot: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    engine.poly_control.clear_mod_route(preset, slot as usize)
}

/// Query how many voicings are available for a given chord quality.
///
/// The chord quality is determined by root + scale + degree, using the
/// diatonic seventh chords. Equivalent to
/// `gooey_chord_set_available_voicing_count` with `CHORD_SET_SEVENTHS`.
#[no_mangle]
pub extern "C" fn gooey_engine_poly_available_voicing_count(
    root: u32,
    scale_type: u32,
    degree: u32,
) -> u32 {
    gooey_chord_set_available_voicing_count(CHORD_SET_SEVENTHS, root, scale_type, degree)
}

// ---------------------------------------------------------------------------
// Chord sets
//
// Metadata for building a chord pad UI. Every string returned here is a static
// constant baked into the library: the pointers stay valid for the lifetime of
// the process and must never be freed by the caller.
// ---------------------------------------------------------------------------

/// Number of chord sets. Valid set ids are `0 .. gooey_chord_set_count()`.
#[no_mangle]
pub extern "C" fn gooey_chord_set_count() -> u32 {
    CHORD_SET_COUNT
}

/// Number of pads in every chord set. Always `CHORD_SET_PAD_COUNT`.
#[no_mangle]
pub extern "C" fn gooey_chord_set_pad_count() -> u32 {
    CHORD_SET_PAD_COUNT
}

/// Display name of a chord set ("7ths", "Neo Soul", ...).
///
/// Returns a static, never-freed pointer, or null when `chord_set` is unknown.
#[no_mangle]
pub extern "C" fn gooey_chord_set_name(chord_set: u32) -> *const c_char {
    ChordSet::from_id(chord_set).map_or(std::ptr::null(), |set| set.name().as_ptr())
}

/// Display label of one pad ("IVmaj7#11", "vi", ...).
///
/// Labels depend on the scale type because a set has separate major and minor
/// tables. `degree` wraps past the last pad. Returns a static, never-freed
/// pointer, or null when `chord_set` is unknown.
#[no_mangle]
pub extern "C" fn gooey_chord_set_entry_label(
    chord_set: u32,
    scale_type: u32,
    degree: u32,
) -> *const c_char {
    ChordSet::from_id(chord_set).map_or(std::ptr::null(), |set| {
        set.entry(scale_from_id(scale_type), degree as usize)
            .label
            .as_ptr()
    })
}

/// Chord-symbol suffix of one pad's quality ("maj9", "7#9", "m7b5", ...).
///
/// Empty for a plain major triad. Combine with the pad root to spell the chord
/// symbol however the host prefers. Returns a static, never-freed pointer, or
/// null when `chord_set` is unknown.
#[no_mangle]
pub extern "C" fn gooey_chord_set_entry_quality_suffix(
    chord_set: u32,
    scale_type: u32,
    degree: u32,
) -> *const c_char {
    ChordSet::from_id(chord_set).map_or(std::ptr::null(), |set| {
        set.entry(scale_from_id(scale_type), degree as usize)
            .quality
            .suffix()
            .as_ptr()
    })
}

/// Pitch class (0=C through 11=B) of one pad's chord root in the given key.
///
/// The library spells note names with sharps only, so the root is returned as
/// a number and the host can choose flat spellings itself. Returns 0 when
/// `chord_set` is unknown; check `gooey_chord_set_count()` first.
#[no_mangle]
pub extern "C" fn gooey_chord_set_entry_root(
    chord_set: u32,
    root: u32,
    scale_type: u32,
    degree: u32,
) -> u32 {
    resolve_chord(chord_set, root, scale_type, degree)
        .map_or(0, |chord| u32::from(chord.root.to_index()))
}

/// How many notes one pad's chord has. Returns 0 when `chord_set` is unknown.
#[no_mangle]
pub extern "C" fn gooey_chord_set_entry_note_count(
    chord_set: u32,
    scale_type: u32,
    degree: u32,
) -> u32 {
    ChordSet::from_id(chord_set).map_or(0, |set| {
        set.entry(scale_from_id(scale_type), degree as usize)
            .quality
            .note_count() as u32
    })
}

/// How many voicings are available for one pad's chord quality.
///
/// Voicing ids passed to the trigger functions are `0 .. this count` in the
/// order given by the `VOICING_*` constants that apply to that quality.
/// Returns 0 when `chord_set` is unknown.
#[no_mangle]
pub extern "C" fn gooey_chord_set_available_voicing_count(
    chord_set: u32,
    root: u32,
    scale_type: u32,
    degree: u32,
) -> u32 {
    resolve_chord(chord_set, root, scale_type, degree)
        .map_or(0, |chord| available_voicings(&chord.quality).len() as u32)
}

// ---------------------------------------------------------------------------
// Granulator
// ---------------------------------------------------------------------------

/// Load a mono sample buffer into the granulator.
///
/// Copies `len` samples from `samples` into the engine. Replaces any
/// previously loaded buffer and kills all currently active grains.
///
/// The granulator is mono only. Stereo or multichannel hosts should downmix
/// before calling this function.
///
/// Returns `true` on success, `false` if any argument is invalid (null engine,
/// null `samples`, `len == 0`, non-finite or non-positive `sample_rate`, or
/// any non-finite value in the sample slice).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`. `samples`
/// must point to at least `len` valid `f32` values when `len > 0`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_set_buffer(
    engine: *mut GooeyEngine,
    samples: *const f32,
    len: u32,
    sample_rate: f32,
) -> bool {
    if engine.is_null() || samples.is_null() || len == 0 {
        return false;
    }
    let engine = &mut *engine;
    let slice = slice::from_raw_parts(samples, len as usize);
    let owned = slice.to_vec();
    match SampleBuffer::from_mono(owned, sample_rate) {
        Ok(buffer) => {
            engine.granulator.set_buffer(buffer);
            true
        }
        Err(_) => false,
    }
}

// =============================================================================
// Mixer graph: host-defined source routing, submix tracks, and track effects
// =============================================================================
//
// The mixer graph sits above the drum kit, bass, poly synth, granulator, and
// loop mixer. Hosts can create named tracks, route sources to tracks, adjust
// track strips, and add track-level effects. Graph mutation is intended to be
// serialized with rendering, matching the existing loop-effect API contract.

// =============================================================================
// Sampler racks
// =============================================================================

/// Register one sample-pad rack. Returns its stable rack ID (0..3), or -1
/// when all racks are already in use or the engine is null. A registered rack
/// is addressed in the mixer graph as `SOURCE_SAMPLER_BASE + rack_id`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_register(engine: *mut GooeyEngine) -> i32 {
    let Some(engine) = engine.as_mut() else {
        return -1;
    };
    let Some(index) = engine.samplers.iter().position(Option::is_none) else {
        return -1;
    };
    engine.samplers[index] = Some(SamplerRack::new(
        engine.sample_rate,
        engine.bpm,
        format!("sampler-{index}"),
    ));
    if !engine
        .graph
        .register_source(SOURCE_SAMPLER_BASE + index as u32)
    {
        engine.samplers[index] = None;
        return -1;
    }
    index as i32
}

/// Return a registered rack's mixer source ID, or `u32::MAX` for an invalid rack.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_get_source_id(
    engine: *const GooeyEngine,
    rack: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .map_or(u32::MAX, |_| SOURCE_SAMPLER_BASE + rack)
}

/// Copy finite mono or stereo interleaved PCM into a sampler slot.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_slot_buffer(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
) -> bool {
    if samples.is_null() {
        return false;
    }
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let channels = channels as usize;
    let frames = frames as usize;
    let Some(count) = frames.checked_mul(channels) else {
        return false;
    };
    let data = slice::from_raw_parts(samples, count);
    let Ok(buffer) = SamplerBuffer::from_interleaved(data, frames, channels, sample_rate) else {
        return false;
    };
    engine
        .samplers
        .get_mut(rack as usize)
        .and_then(Option::as_mut)
        .is_some_and(|rack| rack.set_buffer(slot as usize, buffer))
}

/// Copy PCM on the control thread and queue it for replacement at the next
/// render-buffer boundary. Queued data is never observed by the sampler until
/// `gooey_engine_render` begins its next buffer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_queue_slot_buffer(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
) -> bool {
    if samples.is_null() {
        return false;
    }
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    // Racks are registered during configuration and never removed, so this
    // read establishes that the queued command has a valid audio-side target.
    if engine
        .samplers
        .get(rack as usize)
        .and_then(Option::as_ref)
        .is_none()
    {
        return false;
    }
    let channels = channels as usize;
    let frames = frames as usize;
    let Some(count) = frames.checked_mul(channels) else {
        return false;
    };
    let data = slice::from_raw_parts(samples, count);
    let Ok(buffer) = SamplerBuffer::from_interleaved(data, frames, channels, sample_rate) else {
        return false;
    };
    engine
        .sampler_control
        .queue_replace(rack as usize, slot as usize, buffer)
}

/// Monotonic per-slot generation incremented once a queued replacement becomes
/// playable at a render-buffer boundary. Zero means no queued replacement has
/// committed since the rack was registered.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_commit_generation(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> u32 {
    engine.as_ref().map_or(0, |engine| {
        engine
            .sampler_control
            .committed_generation(rack as usize, slot as usize)
    })
}

#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_clear_slot(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|rack| rack.clear_slot(slot as usize))
}

/// Return whether a slot contains a buffer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_is_loaded(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> bool {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|rack| rack.slot(slot as usize))
        .is_some()
}

#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_frames(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|rack| rack.slot(slot as usize))
        .map_or(0, |buffer| buffer.frames() as u32)
}

/// Return a slot's channel count (1 or 2), or 0 when it is not loaded.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_channels(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|rack| rack.slot(slot as usize))
        .map_or(0, |buffer| buffer.channels() as u32)
}

/// Return a slot's source sample rate, or 0.0 when it is not loaded.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_sample_rate(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|rack| rack.slot(slot as usize))
        .map_or(0.0, |buffer| buffer.sample_rate())
}

/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_slot_gain(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    gain: f32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|sampler| sampler.set_slot_gain(slot as usize, gain))
}

/// Returns `-1.0` if the engine, rack, or slot is invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_gain(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|sampler| sampler.slot_gain(slot as usize))
        .unwrap_or(-1.0)
}

/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_slot_pitch(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    normalized: f32,
) -> bool {
    if !normalized.is_finite() {
        return false;
    }
    let semitones = normalized.clamp(0.0, 1.0) * (2.0 * SLOT_PITCH_RANGE) - SLOT_PITCH_RANGE;
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|sampler| sampler.set_slot_pitch(slot as usize, semitones))
}

/// Normalized 0–1 pitch (`0.5` = unison). Returns `-1.0` if invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_slot_pitch(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|sampler| sampler.slot_pitch(slot as usize))
        .map(|st| (st + SLOT_PITCH_RANGE) / (2.0 * SLOT_PITCH_RANGE))
        .unwrap_or(-1.0)
}

/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_slot_envelope(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|sampler| {
            sampler.set_slot_envelope(slot as usize, attack, decay, sustain, release)
        })
}

/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Out pointers must be valid writable `f32` locations when the call succeeds.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_get_slot_envelope(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
    out_attack: *mut f32,
    out_decay: *mut f32,
    out_sustain: *mut f32,
    out_release: *mut f32,
) -> bool {
    if out_attack.is_null() || out_decay.is_null() || out_sustain.is_null() || out_release.is_null()
    {
        return false;
    }
    let Some(env) = engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|sampler| sampler.slot_envelope(slot as usize))
    else {
        return false;
    };
    *out_attack = env.attack_time;
    *out_decay = env.decay_time;
    *out_sustain = env.sustain_level;
    *out_release = env.release_time;
    true
}

/// Set a slot's normalized 0–1 trim region. `start` must be strictly less than
/// `end`, both within `[0, 1]`. Returns false on invalid input, rack, or slot.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_slot_trim(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    start: f32,
    end: f32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|sampler| sampler.set_slot_trim(slot as usize, start, end))
}

/// Read a slot's normalized trim region into the provided out pointers.
/// Returns false on invalid engine, rack, or slot, or null out pointers.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Out pointers must be valid writable `f32` locations when the call succeeds.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_get_slot_trim(
    engine: *const GooeyEngine,
    rack: u32,
    slot: u32,
    out_start: *mut f32,
    out_end: *mut f32,
) -> bool {
    if out_start.is_null() || out_end.is_null() {
        return false;
    }
    let Some((start, end)) = engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|sampler| sampler.slot_trim(slot as usize))
    else {
        return false;
    };
    *out_start = start;
    *out_end = end;
    true
}

/// Trigger a loaded pad now and stamp it into the shared performance clip when
/// record-arm is active. Returns false for bad/unloaded rack or slot.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_trigger(
    engine: *mut GooeyEngine,
    rack: u32,
    slot: u32,
    velocity: f32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let fired = engine
        .samplers
        .get_mut(rack as usize)
        .and_then(Option::as_mut)
        .is_some_and(|sampler| sampler.trigger(slot as usize, velocity));
    if fired {
        engine.performance.record_sampler_hit(rack, slot, velocity);
    }
    fired
}

/// Configure one 16-step sampler pattern cell. An enabled cell triggers its
/// selected slot at the shared transport boundary.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_set_step(
    engine: *mut GooeyEngine,
    rack: u32,
    step: u32,
    enabled: bool,
    slot: u32,
    velocity: f32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .is_some_and(|sampler| sampler.set_step(step as usize, enabled, slot as usize, velocity))
}

/// Queue a sampler pattern to start at the next selected shared-transport
/// boundary. A stopped transport targets beat 0; a running transport always
/// chooses the strictly future boundary, including when called exactly on one.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_start_pattern(
    engine: *mut GooeyEngine,
    rack: u32,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let Some(quantization) = LaunchQuantization::from_id(quantization) else {
        return false;
    };
    let target = engine.mixer.quantized_target(quantization);
    engine
        .samplers
        .get_mut(rack as usize)
        .and_then(Option::as_mut)
        .is_some_and(|rack| rack.schedule_start(target))
}

/// Stop a sampler pattern immediately and cancel a queued pattern start.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_stop_pattern(
    engine: *mut GooeyEngine,
    rack: u32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .map(|rack| {
            rack.stop_pattern();
            true
        })
        .unwrap_or(false)
}

/// Cancel a queued sampler-pattern start without stopping an already running rack.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_cancel_pattern_start(
    engine: *mut GooeyEngine,
    rack: u32,
) -> bool {
    engine
        .as_mut()
        .and_then(|engine| engine.samplers.get_mut(rack as usize))
        .and_then(Option::as_mut)
        .map(|rack| {
            rack.cancel_pending_start();
            true
        })
        .unwrap_or(false)
}

/// Return a rack's pending start beat, or -1.0 when it is invalid or not queued.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_get_pending_start_beat(
    engine: *const GooeyEngine,
    rack: u32,
) -> f64 {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(SamplerRack::pending_start_beat)
        .unwrap_or(-1.0)
}

/// Return whether a rack's pattern is currently running.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_is_pattern_running(
    engine: *const GooeyEngine,
    rack: u32,
) -> bool {
    engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .is_some_and(SamplerRack::pattern_running)
}

#[no_mangle]
pub unsafe extern "C" fn gooey_engine_sampler_get_step(
    engine: *const GooeyEngine,
    rack: u32,
    step: u32,
    out_enabled: *mut bool,
    out_slot: *mut u32,
    out_velocity: *mut f32,
) -> bool {
    if out_enabled.is_null() || out_slot.is_null() || out_velocity.is_null() {
        return false;
    }
    let Some((enabled, slot, velocity)) = engine
        .as_ref()
        .and_then(|engine| engine.samplers.get(rack as usize))
        .and_then(Option::as_ref)
        .and_then(|sampler| sampler.step(step as usize))
    else {
        return false;
    };
    *out_enabled = enabled;
    *out_slot = slot as u32;
    *out_velocity = velocity;
    true
}

// =============================================================================
// Multi-sample instruments (piano)
// =============================================================================
//
// A multi-sample instrument maps many recordings across the keyboard: each zone
// covers a key range and a velocity range and is resampled from its own root
// key. Building a map is a two-phase, control-thread operation:
//
//   1. `gooey_engine_piano_zone_begin` opens a builder.
//   2. `gooey_engine_piano_zone_add` copies one recording's PCM plus its
//      mapping metadata into the builder. Call once per zone.
//   3. `gooey_engine_piano_zone_commit` queues the finished map; the render
//      thread installs it at the next buffer boundary.
//
// Hosts poll `gooey_engine_piano_map_generation` to learn when a queued map
// became audible. PCM is decoded by the host, matching the sampler rack's
// contract — except with the `bounce` feature, where
// `gooey_engine_piano_load_sfz` does the decoding for you.

/// Register one multi-sample instrument. Returns its stable ID (0 or 1), or -1
/// when all instruments are already in use or the engine is null. Registration
/// is one-way for the engine's lifetime. The instrument is addressed in the
/// mixer graph as `SOURCE_PIANO_BASE + id`, and renders silence until a map is
/// committed.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_register(engine: *mut GooeyEngine) -> i32 {
    let Some(engine) = engine.as_mut() else {
        return -1;
    };
    let Some(index) = engine.pianos.iter().position(Option::is_none) else {
        return -1;
    };
    engine.pianos[index] = Some(MultiSampleInstrument::new(engine.sample_rate));
    if engine
        .graph
        .register_source(SOURCE_PIANO_BASE + index as u32)
    {
        engine.chord_control.set_piano_registered(index);
        index as i32
    } else {
        // Roll back, so a graph that cannot take the source does not leave a
        // registered-but-unroutable instrument behind.
        engine.pianos[index] = None;
        -1
    }
}

/// The mixer graph source ID for a registered instrument, or `u32::MAX`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_get_source_id(
    engine: *const GooeyEngine,
    piano: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .map_or(u32::MAX, |_| SOURCE_PIANO_BASE + piano)
}

/// Open (or reset) a map builder for `piano`. Any zones staged but not yet
/// committed are discarded. Returns false unless `piano` has been registered,
/// so building a map for an instrument that will never be heard fails loudly at
/// the call rather than silently at commit time.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_zone_begin(
    engine: *mut GooeyEngine,
    piano: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    if !engine
        .pianos
        .get(piano as usize)
        .is_some_and(Option::is_some)
    {
        return false;
    }
    let Some(slot) = engine.piano_builders.get_mut(piano as usize) else {
        return false;
    };
    *slot = Some(SampleMap::new());
    true
}

/// Stage one zone into the open builder. `pcm` is `frames * channels`
/// interleaved samples with `channels` of 1 or 2; it is copied, so the caller
/// may free it immediately.
///
/// `tune_cents` is fine tuning, `volume_db` a per-zone trim, `pan` a balance in
/// `[0, 1]` (0.5 = center), `loop_mode` one of the `PIANO_LOOP_*` constants,
/// and `release_secs` the damper time. Returns false for a bad instrument ID,
/// no open builder, or PCM that fails validation.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, and `pcm`
/// must point to at least `frames * channels` readable `f32` values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn gooey_engine_piano_zone_add(
    engine: *mut GooeyEngine,
    piano: u32,
    pcm: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
    lokey: u32,
    hikey: u32,
    root_key: u32,
    lovel: u32,
    hivel: u32,
    tune_cents: f32,
    volume_db: f32,
    pan: f32,
    release_secs: f32,
    loop_mode: u32,
    loop_start: u32,
    loop_end: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    if pcm.is_null() || frames == 0 || !(channels == 1 || channels == 2) {
        return false;
    }
    if ![tune_cents, volume_db, pan, release_secs, sample_rate]
        .iter()
        .all(|v| v.is_finite())
    {
        return false;
    }
    let Some(total) = (frames as usize).checked_mul(channels as usize) else {
        return false;
    };
    let Some(builder) = engine
        .piano_builders
        .get_mut(piano as usize)
        .and_then(Option::as_mut)
    else {
        return false;
    };

    let samples = slice::from_raw_parts(pcm, total);
    let Ok(buffer) = StereoSampleBuffer::from_interleaved(samples, channels as usize, sample_rate)
    else {
        return false;
    };

    let mut zone = SampleZone::new(buffer, root_key.min(127) as u8)
        .with_key_range(lokey.min(127) as u8, hikey.min(127) as u8)
        .with_velocity_range(lovel.clamp(1, 127) as u8, hivel.clamp(1, 127) as u8);
    zone.tune_cents = tune_cents;
    zone.volume_db = volume_db;
    zone.pan = pan.clamp(0.0, 1.0);
    zone.envelope = ADSRConfig::new(0.001, 0.001, 1.0, release_secs.max(0.0));
    zone.loop_mode = match loop_mode {
        PIANO_LOOP_ONE_SHOT => LoopMode::OneShot,
        PIANO_LOOP_CONTINUOUS => LoopMode::LoopContinuous,
        PIANO_LOOP_SUSTAIN => LoopMode::LoopSustain,
        _ => LoopMode::NoLoop,
    };
    zone.loop_start = loop_start as usize;
    zone.loop_end = loop_end as usize;

    builder.push_zone(zone).is_ok()
}

/// Finish the open builder and queue its map for `piano`. The swap happens at
/// the next render-buffer boundary; sounding voices ring out on their old
/// samples. Returns false when there is no open builder or it holds no zones.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_zone_commit(
    engine: *mut GooeyEngine,
    piano: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let Some(slot) = engine.piano_builders.get_mut(piano as usize) else {
        return false;
    };
    let Some(builder) = slot.take() else {
        return false;
    };
    if builder.is_empty() {
        return false;
    }
    engine
        .piano_control
        .queue_set_map(piano as usize, builder.build())
}

/// Monotonic counter incremented each time a queued map becomes audible. Zero
/// means nothing has been committed yet. Safe to poll from a control thread.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_map_generation(
    engine: *const GooeyEngine,
    piano: u32,
) -> u32 {
    engine.as_ref().map_or(0, |engine| {
        engine.piano_control.committed_generation(piano as usize)
    })
}

/// Zones in the instrument's currently audible map.
///
/// Reads state the render thread publishes when it installs a map, so this is
/// safe to poll from a UI thread while audio is running.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_zone_count(
    engine: *const GooeyEngine,
    piano: u32,
) -> u32 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.piano_control.zone_count(piano as usize))
}

/// Set the instrument's normalized chord velocity balance. Zero emphasizes
/// lower notes, 0.5 strikes every note evenly, and one emphasizes upper notes.
/// Finite values outside that range are clamped.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_velocity_mode(
    engine: *mut GooeyEngine,
    piano: u32,
    mode: f32,
) -> bool {
    if !mode.is_finite() {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.set_chord_velocity_mode(mode);
    true
}

/// Get the instrument's normalized chord velocity balance, or NaN for an
/// invalid or unregistered piano.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_get_velocity_mode(
    engine: *const GooeyEngine,
    piano: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .map_or(f32::NAN, MultiSampleInstrument::chord_velocity_mode)
}

/// Trigger a diatonic seventh chord on a registered piano.
///
/// The harmony arguments match `gooey_engine_poly_trigger_chord`: `root` is
/// 0=C through 11=B, `scale_type` is `SCALE_MAJOR` or `SCALE_MINOR`, `degree`
/// is 0–6, and `voicing` is one of the `VOICING_*` constants. `velocity` is a
/// normalized 0–1 base strike strength. The piano's velocity mode turns it into
/// one velocity per note before the existing velocity-layered `note_on` path is
/// used.
///
/// Existing notes are not released. Non-shared notes may overlap, while a key
/// present in both chords uses the piano's normal self-masking behavior when it
/// is restruck. Returns true only when every chord note found a mapped sample
/// zone. Mapped notes still sound when another chord note is outside the map.
/// This legacy entry point mutates live DSP and must be serialized with render;
/// concurrent hosts must use `gooey_engine_chord_enqueue_trigger` instead.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn gooey_engine_piano_trigger_chord(
    engine: *mut GooeyEngine,
    piano: u32,
    root: u32,
    scale_type: u32,
    degree: u32,
    voicing: u32,
    octave: i32,
    velocity: f32,
) -> bool {
    gooey_engine_piano_trigger_chord_set(
        engine,
        piano,
        CHORD_SET_SEVENTHS,
        root,
        scale_type,
        degree,
        voicing,
        octave,
        velocity,
    )
}

/// Trigger a chord pad from a chord set on a registered piano.
///
/// Same behavior as `gooey_engine_piano_trigger_chord`, but `chord_set` picks
/// the harmonic palette (`CHORD_SET_SEVENTHS`, `CHORD_SET_NEO_SOUL`, ...)
/// instead of always using the diatonic sevenths. Returns false — sounding
/// nothing — when `chord_set` is not below `CHORD_SET_COUNT`.
/// This legacy entry point mutates live DSP and must be serialized with render;
/// concurrent hosts must use `gooey_engine_chord_enqueue_trigger` instead.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn gooey_engine_piano_trigger_chord_set(
    engine: *mut GooeyEngine,
    piano: u32,
    chord_set: u32,
    root: u32,
    scale_type: u32,
    degree: u32,
    voicing: u32,
    octave: i32,
    velocity: f32,
) -> bool {
    if !velocity.is_finite() {
        return false;
    }
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let index = piano as usize;
    if !engine.pianos.get(index).is_some_and(Option::is_some) {
        return false;
    }

    let Some(chord) = resolve_chord(chord_set, root, scale_type, degree) else {
        return false;
    };
    let notes = apply_voicing(&chord, voicing_from_id(voicing), octave.clamp(0, 8) as i8);
    let Some(instrument) = engine.pianos.get_mut(index).and_then(Option::as_mut) else {
        return false;
    };
    let velocities = instrument.chord_velocities(velocity.clamp(0.0, 1.0), notes.len());

    let mut all_sounded = true;
    let mut any_sounded = false;
    for (note, note_velocity) in notes.into_iter().zip(velocities) {
        // Do not short-circuit: a partially mapped chord should still play all
        // notes for which the sample pack has a zone.
        let sounded = instrument.note_on(note, note_velocity);
        all_sounded &= sounded;
        any_sounded |= sounded;
    }
    if any_sounded {
        engine
            .melody
            .set_harmony_in_key(chord, resolve_key(root, scale_type));
    }
    all_sounded
}

/// Strike a key. `velocity` is normalized 0–1. Returns false when the map has
/// no zone for that note and velocity.
///
/// Note that `velocity == 0.0` **sounds the softest layer** — it is not a
/// note-off. MIDI hosts that forward a raw note-on with velocity 0 (which the
/// MIDI spec treats as a note-off) must translate it to
/// `gooey_engine_piano_note_off` themselves.
/// This legacy direct-note entry point must be serialized with rendering.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_note_on(
    engine: *mut GooeyEngine,
    piano: u32,
    note: u32,
    velocity: f32,
) -> bool {
    if note > 127 || !velocity.is_finite() {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.note_on(note as u8, velocity.clamp(0.0, 1.0))
}

/// Release a key. With the sustain pedal down the note keeps ringing until the
/// pedal is lifted.
/// This legacy direct-note entry point must be serialized with rendering.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_note_off(
    engine: *mut GooeyEngine,
    piano: u32,
    note: u32,
) -> bool {
    if note > 127 {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.note_off(note as u8);
    true
}

/// Press or lift the sustain pedal (MIDI CC64).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_sustain(
    engine: *mut GooeyEngine,
    piano: u32,
    down: bool,
) -> bool {
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.set_sustain_pedal(down);
    true
}

/// Release every sounding note, ignoring the pedal.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_release_all(
    engine: *mut GooeyEngine,
    piano: u32,
) -> bool {
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.release_all();
    true
}

/// Notes currently sounding, for UI metering.
///
/// Published once per render buffer, so this is safe to poll from a UI thread
/// while audio is running. Fade tails from stolen voices are excluded, so it
/// never reads above the instrument's polyphony.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_active_voices(
    engine: *const GooeyEngine,
    piano: u32,
) -> u32 {
    engine.as_ref().map_or(0, |engine| {
        engine.piano_control.active_voices(piano as usize)
    })
}

/// Velocity layers in the instrument's currently audible map.
///
/// Takes a mutable engine and reads the live map directly, so it carries the
/// same contract as `gooey_engine_piano_set_param`: call it from the thread
/// that drives the engine, not concurrently with rendering. Unlike
/// `gooey_engine_piano_zone_count`, which polls published state, this is not a
/// UI-thread poll.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_layer_count(
    engine: *mut GooeyEngine,
    piano: u32,
) -> u32 {
    engine
        .as_mut()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .map_or(0, |instrument| instrument.map().layer_levels().len() as u32)
}

/// How far the `layer`-th velocity layer sits below the loudest one, in
/// decibels, with layers ordered quietest first. Always `<= 0`; returns `0.0`
/// for an unknown instrument or layer.
///
/// This is the measurement `PIANO_PARAM_DYNAMIC_RANGE` acts on, exposed so a
/// host can show a user what their pack's dynamic ladder actually looks like.
/// Same threading contract as `gooey_engine_piano_layer_count`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_layer_offset_db(
    engine: *mut GooeyEngine,
    piano: u32,
    layer: u32,
) -> f32 {
    engine
        .as_mut()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .and_then(|instrument| {
            instrument
                .map()
                .layer_levels()
                .get(layer as usize)
                .map(|&(_, offset_db)| offset_db)
        })
        .unwrap_or(0.0)
}

/// Apply a `PIANO_PRESET_*` preset. Applied as smoothed targets, never snapped,
/// so switching mid-performance does not click.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_preset(
    engine: *mut GooeyEngine,
    piano: u32,
    preset: u32,
) -> bool {
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.set_config(match preset {
        PIANO_PRESET_SOFT => MultiSampleConfig::soft(),
        PIANO_PRESET_BRIGHT => MultiSampleConfig::bright(),
        _ => MultiSampleConfig::default(),
    });
    true
}

/// Set one parameter by index, normalized 0–1. See the `PIANO_PARAM_*`
/// constants: 0 volume, 1 velocity_track, 2 release, 3 stereo_width,
/// 4 dynamic_range, 5 velocity_span.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_param(
    engine: *mut GooeyEngine,
    piano: u32,
    param: u32,
    value: f32,
) -> bool {
    if !value.is_finite() {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    let value = value.clamp(0.0, 1.0);
    match param {
        0 => instrument.params.volume.set_target(value),
        1 => instrument.params.velocity_track.set_target(value),
        2 => instrument.params.release.set_target(value),
        3 => instrument.params.stereo_width.set_target(value),
        4 => instrument.params.dynamic_range.set_target(value),
        5 => {
            instrument.clear_velocity_span_db_override();
            instrument.params.velocity_span.set_target(value);
        }
        _ => return false,
    }
    true
}

/// Read one normalized piano parameter in the same form used by
/// `gooey_engine_piano_set_param`.
///
/// Returns the most-recently-set target value rather than the in-flight
/// smoothed sample, so set-to-get round trips are immediate. Returns NaN for a
/// null engine, an unregistered piano, or an unknown parameter index. Call this
/// from the thread that drives the engine, not concurrently with rendering.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_get_param(
    engine: *const GooeyEngine,
    piano: u32,
    param: u32,
) -> f32 {
    let Some(instrument) = engine
        .as_ref()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
    else {
        return f32::NAN;
    };
    match param {
        PIANO_PARAM_VOLUME => instrument.params.volume.target(),
        PIANO_PARAM_VELOCITY_TRACK => instrument.params.velocity_track.target(),
        PIANO_PARAM_RELEASE => instrument.params.release.target(),
        PIANO_PARAM_STEREO_WIDTH => instrument.params.stereo_width.target(),
        PIANO_PARAM_DYNAMIC_RANGE => instrument.params.dynamic_range.target(),
        PIANO_PARAM_VELOCITY_SPAN => instrument.params.velocity_span.target(),
        _ => f32::NAN,
    }
}

/// Set the piano's exact designed soft-to-hard loudness span in decibels.
/// Finite values clamp to 0–24 dB. This opt-in control coexists with the legacy
/// normalized `PIANO_PARAM_VELOCITY_SPAN`; a later legacy span or preset write
/// restores the old 6–24 dB mapping.
///
/// Returns false for a non-finite value or an unregistered piano.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_velocity_span_db(
    engine: *mut GooeyEngine,
    piano: u32,
    span_db: f32,
) -> bool {
    if !span_db.is_finite() {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.set_velocity_span_db(span_db);
    true
}

/// Return the piano's requested designed loudness span in decibels, or NaN for
/// a null engine or unregistered piano.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_get_velocity_span_db(
    engine: *const GooeyEngine,
    piano: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .map_or(f32::NAN, MultiSampleInstrument::velocity_span_db)
}

/// Set the maximum positive layer-matching gain. Finite values clamp to
/// 0–60 dB; the backward-compatible default is 20 dB. The ceiling persists
/// across piano preset changes.
///
/// Returns false for a non-finite value or an unregistered piano.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_set_compensation_ceiling_db(
    engine: *mut GooeyEngine,
    piano: u32,
    ceiling_db: f32,
) -> bool {
    if !ceiling_db.is_finite() {
        return false;
    }
    let Some(instrument) = engine
        .as_mut()
        .and_then(|engine| engine.pianos.get_mut(piano as usize))
        .and_then(Option::as_mut)
    else {
        return false;
    };
    instrument.set_compensation_ceiling_db(ceiling_db);
    true
}

/// Return the piano's requested layer-compensation ceiling in decibels, or NaN
/// for a null engine or unregistered piano.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_get_compensation_ceiling_db(
    engine: *const GooeyEngine,
    piano: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.pianos.get(piano as usize))
        .and_then(Option::as_ref)
        .map_or(f32::NAN, MultiSampleInstrument::compensation_ceiling_db)
}

/// Load an SFZ pack from disk and queue it for `piano`, thinning it to
/// `velocity_layers` (pass 0 to keep every layer). `path` is a NUL-terminated
/// UTF-8 path to the `.sfz` file; samples resolve relative to its directory.
///
/// This decodes hundreds of WAV files — seconds of work — so it is designed to
/// be called from a **background thread while audio is running**. It takes a
/// `const` engine and touches only the control queue, never the live
/// instruments, so it cannot race the render thread. The finished map is
/// installed at the next render boundary; poll
/// `gooey_engine_piano_map_generation` to learn when it became audible.
///
/// Never call it from the audio callback.
///
/// Queueing for an instrument that was never registered is accepted here and
/// discarded by the render thread, because registration state belongs to that
/// thread and cannot be read safely from this one.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, and `path`
/// must be a valid NUL-terminated C string.
#[cfg(feature = "bounce")]
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_piano_load_sfz(
    engine: *const GooeyEngine,
    piano: u32,
    path: *const c_char,
    velocity_layers: u32,
) -> bool {
    use crate::instruments::multisample_pack::{load_sfz, PackLoadOptions};

    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if path.is_null() || piano as usize >= MULTISAMPLE_INSTRUMENT_COUNT {
        return false;
    }
    let Ok(path) = CStr::from_ptr(path).to_str() else {
        return false;
    };

    let options = PackLoadOptions::default()
        .with_velocity_layers((velocity_layers > 0).then_some(velocity_layers as usize));
    let Ok(pack) = load_sfz(path, &options) else {
        return false;
    };
    engine
        .piano_control
        .queue_set_map(piano as usize, pack.map.build())
}

fn live_effect_param_is_valid(effect: u32, param: u32, value: f32) -> bool {
    if !value.is_finite() {
        return false;
    }
    match (effect, param) {
        (EFFECT_LOWPASS_FILTER, FILTER_PARAM_CUTOFF) => (20.0..=20_000.0).contains(&value),
        (EFFECT_LOWPASS_FILTER, FILTER_PARAM_RESONANCE) => (0.0..=0.95).contains(&value),
        (EFFECT_DELAY, DELAY_PARAM_TIMING) => (DELAY_TIMING_WHOLE..=DELAY_TIMING_SIXTEENTH_TRIPLET)
            .any(|timing| value == timing as f32),
        (EFFECT_DELAY, DELAY_PARAM_FEEDBACK) => (0.0..=0.95).contains(&value),
        (EFFECT_DELAY, DELAY_PARAM_FILTER_CUTOFF) => (20.0..=20_000.0).contains(&value),
        (EFFECT_DELAY, DELAY_PARAM_PINGPONG) => value == 0. || value == 1.,
        (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_THRESHOLD) => (-60.0..=0.).contains(&value),
        (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_RATIO) => (1.0..=20.).contains(&value),
        (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_ATTACK) => (0.1..=100.).contains(&value),
        (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_RELEASE) => (5.0..=1000.).contains(&value),
        (EFFECT_COMPRESSOR, COMPRESSOR_PARAM_MIX) => (0.0..=1.).contains(&value),
        (EFFECT_SATURATION, 0..=2) | (EFFECT_TILT_FILTER, 0..=1) | (EFFECT_PLATE_REVERB, 0..=5) => {
            (0.0..=1.).contains(&value)
        }
        (EFFECT_WAVESHAPER, WAVESHAPER_PARAM_DRIVE) => (1.0..=10.).contains(&value),
        (EFFECT_WAVESHAPER, WAVESHAPER_PARAM_MIX) => (0.0..=1.).contains(&value),
        (EFFECT_FEEDBACK_WAVESHAPER, FEEDBACK_WAVESHAPER_PARAM_DRIVE) => {
            (1.0..=100.).contains(&value)
        }
        (EFFECT_FEEDBACK_WAVESHAPER, FEEDBACK_WAVESHAPER_PARAM_FEEDBACK) => {
            (0.0..=0.98).contains(&value)
        }
        (EFFECT_FEEDBACK_WAVESHAPER, FEEDBACK_WAVESHAPER_PARAM_FILTER_CUTOFF) => {
            (200.0..=20_000.).contains(&value)
        }
        (EFFECT_FEEDBACK_WAVESHAPER, FEEDBACK_WAVESHAPER_PARAM_MIX) => (0.0..=1.).contains(&value),
        (EFFECT_DELAY, DELAY_PARAM_MIX) => (0.0..=1.0).contains(&value),
        (EFFECT_REVERB, REVERB_PARAM_DECAY | REVERB_PARAM_MIX | REVERB_PARAM_DAMPING) => {
            (0.0..=1.0).contains(&value)
        }
        _ => false,
    }
}

unsafe fn build_live_rack(
    effects: *const GooeyEffectDescriptor,
    effect_count: u32,
    sample_rate: f32,
    bpm: f32,
) -> Option<(EffectChain, Vec<u32>)> {
    if effect_count > GOOEY_TRACK_RACK_MAX_EFFECTS || (effect_count != 0 && effects.is_null()) {
        return None;
    }
    let descriptors: &[GooeyEffectDescriptor] = if effect_count == 0 {
        &[]
    } else {
        slice::from_raw_parts(effects, effect_count as usize)
    };
    let mut rack = EffectChain::new();
    let mut layout = Vec::with_capacity(descriptors.len());
    for descriptor in descriptors {
        if !matches!(
            descriptor.effect,
            EFFECT_LOWPASS_FILTER
                | EFFECT_DELAY
                | EFFECT_REVERB
                | EFFECT_SATURATION
                | EFFECT_COMPRESSOR
                | EFFECT_TILT_FILTER
                | EFFECT_PLATE_REVERB
                | EFFECT_WAVESHAPER
                | EFFECT_FEEDBACK_WAVESHAPER
        ) || descriptor.param_count > 6
            || (descriptor.param_count != 0 && descriptor.params.is_null())
        {
            return None;
        }
        let params: &[GooeyEffectParamDescriptor] = if descriptor.param_count == 0 {
            &[]
        } else {
            slice::from_raw_parts(descriptor.params, descriptor.param_count as usize)
        };
        let mut seen = [false; 6];
        for parameter in params {
            let Some(flag) = seen.get_mut(parameter.param as usize) else {
                return None;
            };
            if *flag
                || !live_effect_param_is_valid(descriptor.effect, parameter.param, parameter.value)
            {
                return None;
            }
            *flag = true;
        }
        let slot = rack.add(descriptor.effect, sample_rate, bpm)?;
        for parameter in params {
            rack.set_param(slot, parameter.param, parameter.value);
        }
        layout.push(descriptor.effect);
    }
    Some((rack, layout))
}

/// Attach the engine's one single-producer live-control endpoint.
///
/// Call only after stopped-render graph creation/routing is complete and before
/// the first concurrent render. Returns null if a handle was already created or
/// engine shutdown has begun. The returned handle must be released with
/// `gooey_live_control_free`; engine destruction waits for that detach.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_live_control_new(
    engine: *mut GooeyEngine,
) -> *mut GooeyLiveControl {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let lifecycle = clone_engine_lifecycle(engine);
    let Some(engine) = engine.as_mut() else {
        return std::ptr::null_mut();
    };
    if engine.live_control.is_some() || !lifecycle.try_attach_control() {
        return std::ptr::null_mut();
    }
    debug_assert_eq!(
        LIVE_QUEUE_CAPACITY,
        GOOEY_LIVE_CONTROL_QUEUE_CAPACITY as usize
    );
    let shared = LiveControlShared::new(lifecycle, engine.graph.track_count());
    let projected_rack_layouts = (0..engine.graph.track_count())
        .map(|track| {
            (0..engine.graph.effect_count(track))
                .filter_map(|slot| engine.graph.effect_type_at(track, slot))
                .collect()
        })
        .collect::<Vec<_>>();
    let control = GooeyLiveControl {
        shared: Arc::clone(&shared),
        track_count: engine.graph.track_count(),
        active_sources: (0..SOURCE_CAPACITY)
            .map(|source| engine.graph.source_is_active_for_control(source as u32))
            .collect(),
        projected_rack_generations: vec![0; engine.graph.track_count()],
        projected_rack_layouts,
        sample_rate: engine.sample_rate,
        bpm: engine.bpm,
    };
    engine.live_control = Some(shared);
    Box::into_raw(Box::new(control))
}

/// Release a live-control endpoint. Null is accepted.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_free(control: *mut GooeyLiveControl) {
    if !control.is_null() {
        drop(Box::from_raw(control));
    }
}

fn live_generation(control: &GooeyLiveControl) -> Option<u64> {
    (!control.shared.queue_is_full())
        .then(|| control.shared.next_generation())
        .flatten()
}

/// Queue a finite track fader target in the inclusive range 0...2.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_set_track_gain(
    control: *mut GooeyLiveControl,
    track: u32,
    gain: f32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if track as usize >= control.track_count || !gain.is_finite() || !(0.0..=2.0).contains(&gain) {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SetTrackGain {
            generation,
            track: track as usize,
            gain,
        })
        .map_or(0, |_| generation)
}

/// Queue a finite pre-route source trim target in the inclusive range 0...2.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_set_source_trim(
    control: *mut GooeyLiveControl,
    source: u32,
    trim: f32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !control
        .active_sources
        .get(source as usize)
        .copied()
        .unwrap_or(false)
        || !trim.is_finite()
        || !(0.0..=2.0).contains(&trim)
    {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SetSourceTrim {
            generation,
            source,
            trim,
        })
        .map_or(0, |_| generation)
}

/// Copy and queue one complete four-lane by sixteen-step drum snapshot.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_submit_drum_pattern(
    control: *mut GooeyLiveControl,
    pattern: *const GooeyDrumPattern,
) -> u64 {
    let (Some(control), Some(pattern)) = (control.as_mut(), pattern.as_ref()) else {
        return 0;
    };
    control.shared.reap_retired();
    let mut lanes = [[DrumCell::default(); DRUM_STEP_COUNT]; DRUM_LANE_COUNT];
    for (output_lane, input_lane) in lanes.iter_mut().zip(pattern.lanes) {
        for (output, input) in output_lane.iter_mut().zip(input_lane) {
            if input.enabled > 1
                || !input.velocity.is_finite()
                || !(0.0..=1.0).contains(&input.velocity)
            {
                return 0;
            }
            *output = DrumCell {
                enabled: input.enabled == 1,
                velocity: input.velocity,
            };
        }
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::ReplaceDrumPattern { generation, lanes })
        .map_or(0, |_| generation)
}

/// Prepare and queue an ordered replacement rack. Null plus zero clears it.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_replace_track_rack(
    control: *mut GooeyLiveControl,
    track: u32,
    effects: *const GooeyEffectDescriptor,
    effect_count: u32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    let track = track as usize;
    if track >= control.track_count || control.shared.queue_is_full() {
        return 0;
    }
    if !control.shared.begin_rack_transition(track) {
        return 0;
    }
    let Some((rack, layout)) =
        build_live_rack(effects, effect_count, control.sample_rate, control.bpm)
    else {
        control.shared.cancel_rack_transition(track);
        return 0;
    };
    let Some(generation) = control.shared.next_generation() else {
        control.shared.cancel_rack_transition(track);
        return 0;
    };
    match control.shared.submit(LiveCommand::ReplaceTrackRack {
        generation,
        track,
        rack,
    }) {
        Ok(()) => {
            control.projected_rack_generations[track] = generation;
            control.projected_rack_layouts[track] = layout;
            generation
        }
        Err(_) => {
            control.shared.cancel_rack_transition(track);
            0
        }
    }
}

/// Queue one scalar edit for the exact rack generation and slot.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_set_track_effect_param(
    control: *mut GooeyLiveControl,
    track: u32,
    slot: u32,
    rack_generation: u64,
    param: u32,
    value: f32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    let track = track as usize;
    let slot = slot as usize;
    if rack_generation == 0
        || control.projected_rack_generations.get(track).copied() != Some(rack_generation)
    {
        return 0;
    }
    let Some(effect) = control
        .projected_rack_layouts
        .get(track)
        .and_then(|rack| rack.get(slot))
        .copied()
    else {
        return 0;
    };
    if !live_effect_param_is_valid(effect, param, value) {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SetTrackEffectParam {
            generation,
            track,
            slot,
            param,
            value,
        })
        .map_or(0, |_| generation)
}

/// Return the generation of the last complete command installed by render.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_get_last_applied_generation(
    control: *const GooeyLiveControl,
) -> u64 {
    control
        .as_ref()
        .map_or(0, |control| control.shared.last_applied())
}

/// Restore the default graph layout: Drums, Bass, Synth, Loops.
///
/// This stopped-render configuration call must not run concurrently with audio
/// rendering or after a live-control handle has been attached.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_reset_default_layout(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_mut() {
        engine.graph = MixerGraph::with_default_layout(engine.sample_rate, engine.bpm);
        for (rack, sampler) in engine.samplers.iter().enumerate() {
            if sampler.is_some() {
                let _ = engine
                    .graph
                    .register_source(SOURCE_SAMPLER_BASE + rack as u32);
            }
        }
        // Registration persists for the engine lifetime, so rebuilding the
        // default layout must not leave a registered instrument unroutable.
        for index in 0..MULTISAMPLE_INSTRUMENT_COUNT {
            if engine.pianos[index].is_some() {
                let _ = engine
                    .graph
                    .register_source(SOURCE_PIANO_BASE + index as u32);
            }
        }
        for index in 0..NOTE_SYNTH_MAX {
            if engine.note_synths[index as usize].is_some() {
                let _ = engine.graph.register_source(SOURCE_NOTE_SYNTH_BASE + index);
            }
        }
    }
}

/// Clear every graph track and source route. All graph-routed sources become silent.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_clear_layout(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_mut() {
        engine.graph.reset();
    }
}

/// Add a named mixer track. Returns the new track index, or -1 on failure.
///
/// # Safety
/// `name` must point to a valid null-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_add_track(
    engine: *mut GooeyEngine,
    name: *const c_char,
) -> i32 {
    match (engine.as_mut(), name.as_ref()) {
        (Some(engine), Some(_)) => {
            let name = CStr::from_ptr(name).to_owned();
            engine.graph.add_track(name) as i32
        }
        _ => -1,
    }
}

/// Return the number of mixer graph tracks.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_count(engine: *const GooeyEngine) -> u32 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.graph.track_count() as u32)
}

/// Return a track's engine-owned name pointer, or null for a bad track index.
///
/// The pointer remains valid until the track is renamed, the layout is cleared,
/// or the engine is freed.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_name(
    engine: *const GooeyEngine,
    track: u32,
) -> *const c_char {
    engine
        .as_ref()
        .and_then(|engine| engine.graph.track_name(track as usize))
        .map_or(std::ptr::null(), CStr::as_ptr)
}

/// Rename a mixer track. Returns false for null input or a bad track index.
///
/// # Safety
/// `name` must point to a valid null-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_set_track_name(
    engine: *mut GooeyEngine,
    track: u32,
    name: *const c_char,
) -> bool {
    match (engine.as_mut(), name.as_ref()) {
        (Some(engine), Some(_)) => {
            let name = CStr::from_ptr(name).to_owned();
            engine.graph.set_track_name(track as usize, name)
        }
        _ => false,
    }
}

/// Find the first track with `name`. Returns -1 if none is found.
///
/// # Safety
/// `name` must point to a valid null-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_find_track(
    engine: *const GooeyEngine,
    name: *const c_char,
) -> i32 {
    match (engine.as_ref(), name.as_ref()) {
        (Some(engine), Some(_)) => {
            let name = CStr::from_ptr(name);
            engine
                .graph
                .track_index_by_name(name)
                .map_or(-1, |track| track as i32)
        }
        _ => -1,
    }
}

/// Route an engine source (`SOURCE_*`) to a mixer track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_route_source(
    engine: *mut GooeyEngine,
    source: u32,
    track: u32,
) -> bool {
    match engine.as_mut() {
        Some(engine) => engine.graph.route(source, track as usize),
        None => false,
    }
}

/// Unroute an engine source. Returns false for invalid or already-unrouted sources.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_unroute_source(
    engine: *mut GooeyEngine,
    source: u32,
) -> bool {
    match engine.as_mut() {
        Some(engine) => engine.graph.unroute(source),
        None => false,
    }
}

/// Return the track a source is routed to, or -1 if invalid/unrouted.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_source_route(
    engine: *const GooeyEngine,
    source: u32,
) -> i32 {
    engine
        .as_ref()
        .and_then(|engine| engine.graph.route_of(source))
        .map_or(-1, |track| track as i32)
}

/// Set a track fader gain (`0.0..=2.0`).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_set_track_gain(
    engine: *mut GooeyEngine,
    track: u32,
    gain: f32,
) {
    if let Some(engine) = engine.as_mut() {
        engine.graph.set_track_gain(track as usize, gain);
    }
}

/// Get a track fader gain, or 1.0 for null/bad track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_gain(
    engine: *const GooeyEngine,
    track: u32,
) -> f32 {
    engine
        .as_ref()
        .map_or(1.0, |engine| engine.graph.track_gain(track as usize))
}

/// Set a track stereo balance (`0.0` left, `0.5` center, `1.0` right).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_set_track_pan(
    engine: *mut GooeyEngine,
    track: u32,
    pan: f32,
) {
    if let Some(engine) = engine.as_mut() {
        engine.graph.set_track_pan(track as usize, pan);
    }
}

/// Get a track stereo balance, or 0.5 for null/bad track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_pan(
    engine: *const GooeyEngine,
    track: u32,
) -> f32 {
    engine
        .as_ref()
        .map_or(0.5, |engine| engine.graph.track_pan(track as usize))
}

/// Mute or unmute a track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_set_track_mute(
    engine: *mut GooeyEngine,
    track: u32,
    muted: bool,
) {
    if let Some(engine) = engine.as_ref() {
        engine.graph.set_track_mute(track as usize, muted);
    }
}

/// Return a track's mute state, or false for null/bad track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_mute(
    engine: *const GooeyEngine,
    track: u32,
) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.graph.track_mute(track as usize))
}

/// Solo or un-solo a track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_set_track_solo(
    engine: *mut GooeyEngine,
    track: u32,
    soloed: bool,
) {
    if let Some(engine) = engine.as_ref() {
        engine.graph.set_track_solo(track as usize, soloed);
    }
}

/// Return a track's solo state, or false for null/bad track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_solo(
    engine: *const GooeyEngine,
    track: u32,
) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.graph.track_solo(track as usize))
}

/// Read and reset a track's post-strip peak. Returns 0.0 for null/bad track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_get_track_peak(
    engine: *const GooeyEngine,
    track: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.graph.track_peak_swap(track as usize))
        .unwrap_or(0.0)
}

/// Append an effect to a mixer track. Returns the new slot, or -1 on failure.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_add(
    engine: *mut GooeyEngine,
    track: u32,
    effect_id: u32,
) -> i32 {
    match engine.as_mut() {
        Some(engine) => engine
            .graph
            .effect_add(track as usize, effect_id)
            .map_or(-1, |slot| slot as i32),
        None => -1,
    }
}

/// Remove an effect from a mixer track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_remove(
    engine: *mut GooeyEngine,
    track: u32,
    slot: u32,
) -> bool {
    match engine.as_mut() {
        Some(engine) => engine.graph.effect_remove(track as usize, slot as usize),
        None => false,
    }
}

/// Move an effect within a mixer track's rack.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_move(
    engine: *mut GooeyEngine,
    track: u32,
    slot: u32,
    new_position: u32,
) -> bool {
    match engine.as_mut() {
        Some(engine) => {
            engine
                .graph
                .effect_move(track as usize, slot as usize, new_position as usize)
        }
        None => false,
    }
}

/// Clear all effects from a mixer track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_clear(engine: *mut GooeyEngine, track: u32) {
    if let Some(engine) = engine.as_mut() {
        engine.graph.effect_clear(track as usize);
    }
}

/// Set a parameter on a mixer track effect.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_set_param(
    engine: *mut GooeyEngine,
    track: u32,
    slot: u32,
    param: u32,
    value: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine
            .graph
            .effect_set_param(track as usize, slot as usize, param, value);
    }
}

/// Return the number of effects on a mixer track.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_count(
    engine: *const GooeyEngine,
    track: u32,
) -> u32 {
    engine
        .as_ref()
        .map_or(0, |engine| engine.graph.effect_count(track as usize) as u32)
}

/// Return the `EFFECT_*` id at a mixer track effect slot, or -1.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_effect_type_at(
    engine: *const GooeyEngine,
    track: u32,
    slot: u32,
) -> i32 {
    engine
        .as_ref()
        .and_then(|engine| engine.graph.effect_type_at(track as usize, slot as usize))
        .map_or(-1, |id| id as i32)
}

// =============================================================================
// Transport-synchronized clip grid: 4 columns x 8 rows
// =============================================================================

// Clip mutations are applied by the audio thread at the next render-buffer
// boundary. Clip getters expose the last atomically published audio snapshot.

/// Number of clip-grid columns (one per loop mixer channel).
pub const CLIP_COLUMN_COUNT: u32 = crate::mixer::CLIP_COLUMN_COUNT as u32;
/// Number of rows in each clip-grid column.
pub const CLIP_ROW_COUNT: u32 = crate::mixer::CLIP_ROW_COUNT as u32;
/// Largest `gooey_engine_clip_set_transpose` value, in semitones either way.
/// A literal so cbindgen can export it; mirrors the mixer constant.
pub const CLIP_TRANSPOSE_MAX_SEMITONES: f32 = 24.0;

/// Launch on the next straight sixteenth-note boundary.
pub const CLIP_QUANTIZE_SIXTEENTH: u32 = crate::mixer::CLIP_QUANTIZE_SIXTEENTH;
/// Launch on the next quarter-note boundary.
pub const CLIP_QUANTIZE_QUARTER: u32 = crate::mixer::CLIP_QUANTIZE_QUARTER;
/// Launch on the next 4/4 bar boundary (the default).
pub const CLIP_QUANTIZE_BAR: u32 = crate::mixer::CLIP_QUANTIZE_BAR;
/// Trim-only timing: re-window the active loop immediately, ignoring the
/// transport grid. Accepted by `gooey_engine_clip_set_trim`; the launch/stop
/// functions still reject it as an unknown quantization.
pub const CLIP_QUANTIZE_IMMEDIATE: u32 = crate::mixer::CLIP_QUANTIZE_IMMEDIATE;

/// Slot contains a preloaded clip buffer.
pub const CLIP_STATE_LOADED: u32 = crate::mixer::CLIP_STATE_LOADED;
/// Slot is the active clip for its column (also true while transport is stopped).
pub const CLIP_STATE_PLAYING: u32 = crate::mixer::CLIP_STATE_PLAYING;
/// Slot has a pending launch/relaunch/unload action.
pub const CLIP_STATE_QUEUED: u32 = crate::mixer::CLIP_STATE_QUEUED;

/// Load or replace one clip-grid slot from interleaved audio.
///
/// `source_bpm` is required and must be finite and positive. Grid clips always
/// launch as full-buffer loops using pitch-preserving tempo adaptation.
/// Replacing the active slot keeps its old buffer sounding and schedules the
/// replacement using the default launch quantization.
///
/// # Safety
/// `engine` must be valid and `samples` must reference at least
/// `frames * channels` readable `f32` values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_load(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
    source_bpm: f32,
) -> bool {
    if engine.is_null()
        || samples.is_null()
        || frames == 0
        || channels == 0
        || !source_bpm.is_finite()
        || source_bpm <= 0.0
        || column >= CLIP_COLUMN_COUNT
        || row >= CLIP_ROW_COUNT
    {
        return false;
    }
    let Some(total) = (frames as usize).checked_mul(channels as usize) else {
        return false;
    };
    let samples = slice::from_raw_parts(samples, total);
    match StereoSampleBuffer::from_interleaved(samples, channels as usize, sample_rate) {
        Ok(buffer) => {
            // Defer the slot load to the audio thread (replacing the active slot
            // touches the live channel); indices/bpm are validated above.
            (*engine)
                .mixer_control
                .clip_load(column as usize, row as usize, buffer, source_bpm)
        }
        Err(_) => false,
    }
}

/// Reclaim retired loop PCM on the serialized control thread. Call periodically
/// while rendering, even when the host is not editing clips.
/// # Safety
/// Valid engine; must not be called from render.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_reclaim_loop_buffers(engine: *const GooeyEngine) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.reclaim_retired();
    }
}

/// Atomically queue a full-buffer pitch-preserving loop and its launch.
/// Uses the default launch quantization and configured phrase alignment. Stopped
/// transport stages the loop until start. Rejection preserves the prior slot.
/// PCM preparation/copying occurs on the caller; retired audio is reclaimed off render.
/// # Safety
/// Valid engine and samples referencing frames * channels readable f32 values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_load_and_launch(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
    source_bpm: f32,
) -> bool {
    if engine.is_null()
        || samples.is_null()
        || frames == 0
        || channels == 0
        || !source_bpm.is_finite()
        || source_bpm <= 0.0
        || column >= CLIP_COLUMN_COUNT
        || row >= CLIP_ROW_COUNT
    {
        return false;
    }
    let Some(total) = (frames as usize).checked_mul(channels as usize) else {
        return false;
    };
    let samples = slice::from_raw_parts(samples, total);
    match StereoSampleBuffer::from_interleaved(samples, channels as usize, sample_rate) {
        Ok(buffer) => {
            // Defer the slot load to the audio thread (replacing the active slot
            // touches the live channel); indices/bpm are validated above.
            (*engine).mixer_control.clip_load_and_launch(
                column as usize,
                row as usize,
                buffer,
                source_bpm,
            )
        }
        Err(_) => false,
    }
}

/// Load or replace one clip-grid slot from interleaved audio.
///
/// `source_bpm` is required and must be finite and positive. Speed must be finite in 0.25..=4.0.
/// Pitch preservation compensates both speed and BPM changes.
/// Replacing the active slot keeps its old buffer sounding and schedules the
/// replacement using the default launch quantization.
///
/// # Safety
/// `engine` must be valid and `samples` must reference at least
/// `frames * channels` readable `f32` values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_load_with_playback(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
    source_bpm: f32,
    speed: f32,
    preserve_pitch: bool,
) -> bool {
    if !speed.is_finite()
        || !(0.25..=4.0).contains(&speed)
        || engine.is_null()
        || samples.is_null()
        || frames == 0
        || channels == 0
        || !source_bpm.is_finite()
        || source_bpm <= 0.0
        || column >= CLIP_COLUMN_COUNT
        || row >= CLIP_ROW_COUNT
    {
        return false;
    }
    let Some(total) = (frames as usize).checked_mul(channels as usize) else {
        return false;
    };
    let samples = slice::from_raw_parts(samples, total);
    match StereoSampleBuffer::from_interleaved(samples, channels as usize, sample_rate) {
        Ok(buffer) => {
            // Defer the slot load to the audio thread (replacing the active slot
            // touches the live channel); indices/bpm are validated above.
            (*engine).mixer_control.clip_load_with_playback(
                column as usize,
                row as usize,
                buffer,
                source_bpm,
                speed,
                preserve_pitch,
            )
        }
        Err(_) => false,
    }
}

/// Set a loaded clip's speed (0.25..=4.0) and pitch preservation live.
/// A queued replacement is edited without changing the outgoing audio.
/// Returns false for an empty slot, invalid speed, or rejected command.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_set_playback(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    speed: f32,
    preserve_pitch: bool,
) -> bool {
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_set_playback(column as usize, row as usize, speed, preserve_pitch)
    })
}

/// Transpose a loaded clip by `semitones` (finite, within
/// +/-`CLIP_TRANSPOSE_MAX_SEMITONES`) without changing its timing: the clip
/// stays locked to the transport grid at its current speed. Stacks with
/// `gooey_engine_clip_set_playback`: with pitch preservation on, pitch moves
/// by the transpose alone; with it off, speed and BPM repitch it as well.
/// A queued replacement is edited without changing the outgoing audio.
/// Returns false for an empty slot, invalid value, or rejected command.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_set_transpose(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    semitones: f32,
) -> bool {
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_set_transpose(column as usize, row as usize, semitones)
    })
}

/// Unload a slot. An active slot stops and disappears at the default boundary;
/// an inactive slot is removed immediately.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_unload(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
) -> bool {
    if column >= CLIP_COLUMN_COUNT || row >= CLIP_ROW_COUNT {
        return false;
    }
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_unload(column as usize, row as usize)
    })
}

/// Stop all grid-owned columns and unload every slot.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_clear(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.clip_clear();
    }
}

/// Queue one clip for a musical boundary. Returns false for an invalid slot,
/// empty slot, or unknown `CLIP_QUANTIZE_*` value.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_launch(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if column >= CLIP_COLUMN_COUNT || row >= CLIP_ROW_COUNT {
        return false;
    }
    let Some(quantization) = LaunchQuantization::from_id(quantization) else {
        return false;
    };
    engine
        .mixer_control
        .clip_launch(column as usize, row as usize, quantization)
}

/// Queue one clip at an absolute future quarter-note position.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_launch_at_beat(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    beat: f64,
) -> bool {
    if column >= CLIP_COLUMN_COUNT || row >= CLIP_ROW_COUNT {
        return false;
    }
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_launch_at(column as usize, row as usize, beat)
    })
}

/// Queue an entire scene row. Populated cells launch and empty cells stop
/// their columns on the same sample.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_launch_scene(
    engine: *mut GooeyEngine,
    row: u32,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if row >= CLIP_ROW_COUNT {
        return false;
    }
    let Some(quantization) = LaunchQuantization::from_id(quantization) else {
        return false;
    };
    engine
        .mixer_control
        .clip_launch_scene(row as usize, quantization)
}

/// Queue an entire scene row at an absolute future beat.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_launch_scene_at_beat(
    engine: *mut GooeyEngine,
    row: u32,
    beat: f64,
) -> bool {
    if row >= CLIP_ROW_COUNT {
        return false;
    }
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_launch_scene_at(row as usize, beat)
    })
}

/// Queue a column stop at a musical boundary.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_stop(
    engine: *mut GooeyEngine,
    column: u32,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if column >= CLIP_COLUMN_COUNT {
        return false;
    }
    let Some(quantization) = LaunchQuantization::from_id(quantization) else {
        return false;
    };
    engine
        .mixer_control
        .clip_stop(column as usize, quantization)
}

/// Queue a column stop at an absolute future beat.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_stop_at_beat(
    engine: *mut GooeyEngine,
    column: u32,
    beat: f64,
) -> bool {
    if column >= CLIP_COLUMN_COUNT {
        return false;
    }
    engine
        .as_ref()
        .is_some_and(|engine| engine.mixer_control.clip_stop_at(column as usize, beat))
}

/// Cancel one column's pending clip action without changing its active clip.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_cancel(engine: *mut GooeyEngine, column: u32) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.clip_cancel(column as usize);
    }
}

/// Cancel every pending clip action.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_cancel_all(engine: *mut GooeyEngine) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.clip_cancel_all();
    }
}

/// Set the quantization used by active-slot replacement and unload.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_set_default_quantization(
    engine: *mut GooeyEngine,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    let Some(quantization) = LaunchQuantization::from_id(quantization) else {
        return false;
    };
    engine
        .mixer_control
        .clip_set_default_quantization(quantization)
}

/// Configure clip launches to join the shared transport phrase position.
///
/// Opt-in (default false). Configure before launching any clips. When enabled,
/// new clips, active-slot replacements and re-launches start at the current
/// transport beat modulo their trimmed musical length, with beat zero as origin.
/// This is applied on the audio thread at the actual quantized launch sample.
/// Returns false for a null engine or a full control queue.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_set_phase_aligned_launches(
    engine: *mut GooeyEngine,
    enabled: bool,
) -> bool {
    engine.as_ref().is_some_and(|engine| {
        engine
            .mixer_control
            .clip_set_phase_aligned_launches(enabled)
    })
}

/// Return the current default `CLIP_QUANTIZE_*` value (bar for a null engine).
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_default_quantization(
    engine: *const GooeyEngine,
) -> u32 {
    engine.as_ref().map_or(CLIP_QUANTIZE_BAR, |engine| {
        engine.mixer_control.clip_default_quantization()
    })
}

/// Return a bitwise combination of `CLIP_STATE_*` for one slot.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_state(
    engine: *const GooeyEngine,
    column: u32,
    row: u32,
) -> u32 {
    engine.as_ref().map_or(0, |engine| {
        engine
            .mixer_control
            .clip_slot_state(column as usize, row as usize)
    })
}

/// Return the active row in a column, or `-1` if none/out of range.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_active_row(
    engine: *const GooeyEngine,
    column: u32,
) -> i32 {
    engine.as_ref().map_or(-1, |engine| {
        engine.mixer_control.clip_active_row(column as usize)
    })
}

/// Return the row targeted by a pending launch/unload, or `-1` for none/stop.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_queued_row(
    engine: *const GooeyEngine,
    column: u32,
) -> i32 {
    engine.as_ref().map_or(-1, |engine| {
        engine.mixer_control.clip_queued_row(column as usize)
    })
}

/// Return true when the pending action will stop the column (including unload).
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_is_stop_queued(
    engine: *const GooeyEngine,
    column: u32,
) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.mixer_control.clip_stop_queued(column as usize))
}

/// Return a column's scheduled absolute beat, or `-1.0` if no action is queued.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_scheduled_beat(
    engine: *const GooeyEngine,
    column: u32,
) -> f64 {
    engine.as_ref().map_or(-1.0, |engine| {
        engine.mixer_control.clip_scheduled_beat(column as usize)
    })
}

/// Return the active clip's actual normalized source-buffer cursor, or -1.0
/// when the column is inactive. Unlike a beat-derived estimate this reports the
/// real loop-channel position, including trimmed and wrapped windows.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_active_playhead(
    engine: *const GooeyEngine,
    column: u32,
) -> f64 {
    engine.as_ref().map_or(-1.0, |engine| {
        engine.mixer_control.clip_active_playhead(column as usize)
    })
}

/// Set a slot's loop trim as normalized `[0, 1]` start/end markers.
///
/// The trim is always stored on the slot, so the next launch of that slot loops
/// only `[start, end)` and `gooey_engine_clip_get_trim_start/_end` round-trip.
/// When the slot is its column's active clip, the change also lands on the
/// sounding loop: `quantization == CLIP_QUANTIZE_IMMEDIATE` re-windows it now
/// (live marker scrubbing; also works while the transport is stopped), while a
/// `CLIP_QUANTIZE_*` boundary schedules it for that grid point so the loop never
/// jumps mid-bar. A queued retrim is independent of a queued launch/stop —
/// neither cancels the other — and `gooey_engine_clip_cancel` drops both.
///
/// `end < start` is intentional: it selects a wrap-around loop region that plays
/// `[start, 1) ∪ [0, end)`, rotating the phrase downbeat (the same reusable
/// primitive the legacy `gooey_engine_loop_set_start/end` now exposes).
///
/// Reloading a slot with `gooey_engine_clip_load` installs a fresh clip and thus
/// resets its trim to the full `[0, 1)` buffer.
///
/// Returns `false` for a null engine, out-of-range slot, non-finite markers,
/// markers outside `[0, 1]`, `start == end`, an unknown quantization, or an
/// empty slot.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_set_trim(
    engine: *mut GooeyEngine,
    column: u32,
    row: u32,
    start: f64,
    end: f64,
    quantization: u32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if column >= CLIP_COLUMN_COUNT
        || row >= CLIP_ROW_COUNT
        || !start.is_finite()
        || !end.is_finite()
        || !(0.0..=1.0).contains(&start)
        || !(0.0..=1.0).contains(&end)
        || start == end
    {
        return false;
    }
    let Some(timing) = RetrimTiming::from_id(quantization) else {
        return false;
    };
    // Defer: an immediate retrim live-resizes the active channel's loop window
    // (which resets its WSOLA stretcher), so it must run on the audio thread.
    engine
        .mixer_control
        .clip_set_trim(column as usize, row as usize, start, end, timing)
}

/// Return a slot's normalized loop-start marker, or `-1.0` for a null engine or
/// empty/out-of-range slot.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_trim_start(
    engine: *const GooeyEngine,
    column: u32,
    row: u32,
) -> f64 {
    engine.as_ref().map_or(-1.0, |engine| {
        engine
            .mixer_control
            .clip_trim_start(column as usize, row as usize)
    })
}

/// Return a slot's normalized loop-end marker, or `-1.0` for a null engine or
/// empty/out-of-range slot.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_clip_get_trim_end(
    engine: *const GooeyEngine,
    column: u32,
    row: u32,
) -> f64 {
    engine.as_ref().map_or(-1.0, |engine| {
        engine
            .mixer_control
            .clip_trim_end(column as usize, row as usize)
    })
}

/// Return the monotonic absolute transport position in quarter notes.
/// Unlike `gooey_engine_sequencer_get_beat_position`, this value does not wrap
/// at the end of the 16-step sequencer pattern.
///
/// # Safety
/// `engine` must be null or a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_transport_get_beat_position(
    engine: *const GooeyEngine,
) -> f64 {
    engine
        .as_ref()
        .map_or(0.0, |engine| engine.mixer_control.transport_beat())
}

// =============================================================================
// Loop mixer: 4 stereo loop channels with per-channel effect chains
// =============================================================================
//
// These functions control the engine's `Mixer` (see `src/mixer/`). Each channel
// is a stereo loop player with its own gain fader, mute/solo, loop window,
// varispeed, and an ordered chain of effects. The host decodes audio files and
// passes raw interleaved f32 frames; the engine owns playback and mixing.
//
// `channel` is a 0-based index in `[0, LOOP_CHANNEL_COUNT)`; out-of-range
// indices are ignored (or return a sensible default).
//
// Loop and clip mutations are queued and take effect at the next render-buffer
// boundary. The getters below read the most recently audio-published snapshot;
// they never inspect live mixer DSP state from the host/control thread.

/// Pitch mode: no BPM-driven tempo warp; playback rate follows `speed` alone.
pub const PITCH_MODE_OFF: u32 = 0;
/// Pitch mode: naive resample warp — tempo changes shift pitch.
pub const PITCH_MODE_RESAMPLE: u32 = 1;
/// Pitch mode: WSOLA time-stretch — tempo changes without shifting pitch.
pub const PITCH_MODE_PRESERVE_PITCH: u32 = 2;

/// Load (or replace) a loop channel's stereo buffer from interleaved f32 frames.
///
/// `samples` points to `frames * channels` interleaved values. A `channels`
/// value of 1 duplicates the mono signal to both sides; 2+ uses channels 0/1 as
/// left/right. Loading resets the channel's playhead to its loop start.
///
/// Returns `true` on success, `false` on a null/short pointer, bad channel
/// index, or invalid buffer (zero length, non-finite samples, bad sample rate).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`. `samples`
/// must point to at least `frames * channels` readable `f32` values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_load(
    engine: *mut GooeyEngine,
    channel: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
) -> bool {
    if engine.is_null() || samples.is_null() || frames == 0 || channels == 0 {
        return false;
    }
    let engine = &*engine;
    if channel as usize >= LOOP_CHANNEL_COUNT as usize {
        return false;
    }
    let total = frames as usize * channels as usize;
    let slice = slice::from_raw_parts(samples, total);
    match StereoSampleBuffer::from_interleaved(slice, channels as usize, sample_rate) {
        Ok(buffer) => {
            // Defer the buffer swap to the audio thread: mutating the channel
            // (and dropping its old buffer / WSOLA stretcher) here would race the
            // render callback. Validity is checked above so `true` is accurate.
            engine.mixer_control.load(channel as usize, buffer)
        }
        Err(_) => false,
    }
}

/// Start or stop playback of a loop channel.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_playing(
    engine: *mut GooeyEngine,
    channel: u32,
    playing: bool,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.set_playing(channel as usize, playing);
    }
}

/// Set a loop channel's fader gain (0.0 = silence, 1.0 = unity, up to 2.0).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_gain(
    engine: *mut GooeyEngine,
    channel: u32,
    gain: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.set_gain(channel as usize, gain);
    }
}

/// Mute or unmute a loop channel (click-free, applied to the post-effect signal).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_mute(
    engine: *mut GooeyEngine,
    channel: u32,
    muted: bool,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.set_muted(channel as usize, muted);
    }
}

/// Solo or un-solo a loop channel. While any channel is soloed, only soloed
/// channels are audible.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_solo(
    engine: *mut GooeyEngine,
    channel: u32,
    soloed: bool,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.set_soloed(channel as usize, soloed);
    }
}

/// Set a loop channel's loop start point as a normalized `[0, 1]` position in
/// the buffer.
///
/// Note: when the resulting `end < start`, the loop now plays the wrap-around
/// region `[start, 1) ∪ [0, end)` instead of silently swapping the two markers
/// as it did previously — the same reusable primitive used by clip trim.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_start(
    engine: *mut GooeyEngine,
    channel: u32,
    normalized: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine
            .mixer_control
            .set_loop_start(channel as usize, normalized);
    }
}

/// Set a loop channel's loop end point as a normalized `[0, 1]` position in
/// the buffer.
///
/// Note: when the resulting `end < start`, the loop now plays the wrap-around
/// region `[start, 1) ∪ [0, end)` instead of silently swapping the two markers
/// as it did previously — the same reusable primitive used by clip trim.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_end(
    engine: *mut GooeyEngine,
    channel: u32,
    normalized: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine
            .mixer_control
            .set_loop_end(channel as usize, normalized);
    }
}

/// Set a loop channel's playback speed (varispeed). 1.0 = normal, 0.5 = half
/// speed/down an octave, negative = reverse. Clamped to `[-4, 4]`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_speed(
    engine: *mut GooeyEngine,
    channel: u32,
    speed: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.set_speed(channel as usize, speed);
    }
}

/// Tag a loop channel's loaded buffer with the tempo its source material was
/// authored at. Used by the tempo-warp pitch modes (see
/// `gooey_engine_loop_set_pitch_mode`) to compute a warp ratio against the
/// engine's BPM (set via `gooey_engine_set_bpm`). Pass `0.0` to clear the tag
/// (disables warping for this channel regardless of pitch mode). No-op if no
/// buffer is loaded — call after `gooey_engine_loop_load`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_source_bpm(
    engine: *mut GooeyEngine,
    channel: u32,
    source_bpm: f32,
) {
    if let Some(engine) = engine.as_ref() {
        let bpm = if source_bpm > 0.0 {
            Some(source_bpm)
        } else {
            None
        };
        engine.mixer_control.set_source_bpm(channel as usize, bpm);
    }
}

/// Get a loop channel's tagged source BPM, or `0.0` if unset, no buffer is
/// loaded, or the channel index is out of range.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_get_source_bpm(
    engine: *const GooeyEngine,
    channel: u32,
) -> f32 {
    engine
        .as_ref()
        .map_or(0.0, |e| e.mixer_control.source_bpm(channel as usize))
}

/// Set a loop channel's tempo-warp/pitch mode. See `PITCH_MODE_*` constants.
/// Out-of-range values are treated as `PITCH_MODE_OFF`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_pitch_mode(
    engine: *mut GooeyEngine,
    channel: u32,
    mode: u32,
) {
    if let Some(engine) = engine.as_ref() {
        let mode = match mode {
            PITCH_MODE_RESAMPLE => PitchMode::Resample,
            PITCH_MODE_PRESERVE_PITCH => PitchMode::PreservePitch,
            _ => PitchMode::Off,
        };
        engine.mixer_control.set_pitch_mode(channel as usize, mode);
    }
}

/// Get a loop channel's tempo-warp/pitch mode. See `PITCH_MODE_*` constants.
/// Returns `PITCH_MODE_OFF` for an out-of-range channel index.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_get_pitch_mode(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    match engine
        .as_ref()
        .map(|e| e.mixer_control.pitch_mode(channel as usize))
    {
        Some(PitchMode::Resample) => PITCH_MODE_RESAMPLE,
        Some(PitchMode::PreservePitch) => PITCH_MODE_PRESERVE_PITCH,
        _ => PITCH_MODE_OFF,
    }
}

/// Restart a loop channel from its loop start point.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_restart(engine: *mut GooeyEngine, channel: u32) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.restart(channel as usize);
    }
}

/// Set a loop channel's playhead to a normalized `[0, 1]` position within its
/// loop region. Clamped into the active loop window; no-op if no buffer is loaded.
/// Inverse of `gooey_engine_loop_get_position`. Lets a caller swap a channel's
/// buffer and resume at the same phase instead of restarting at the loop start.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_set_position(
    engine: *mut GooeyEngine,
    channel: u32,
    normalized: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine
            .mixer_control
            .set_position(channel as usize, normalized);
    }
}

/// Stage a buffer to atomically replace this channel's loop at the next bar-grid
/// boundary. `divisions` splits the loop region into equal segments (pass the
/// loop's bar count for bar-quantized swaps; 1 for whole-phrase). When the playing
/// cursor next crosses a segment boundary, the queued buffer becomes active and its
/// playhead enters at the corresponding phase of its loop window. A whole-phrase
/// swap therefore still enters at the loop start when the cursor wraps.
/// Replaces any previously-queued buffer on the channel. Returns false on a null
/// engine, bad channel, or empty buffer. Samples are interleaved, `channels` deep.
///
/// `source_bpm` tags the *pending* take so its tempo warp is correct the instant the
/// swap lands (mirrors [`gooey_engine_loop_set_source_bpm`], which only tags the
/// currently active buffer). Pass `0.0` (or negative) to leave it untagged, in which
/// case a warping channel plays the swapped-in loop at its original tempo.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`; `samples` must
/// point to at least `frames * channels` floats.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_queue_swap(
    engine: *mut GooeyEngine,
    channel: u32,
    samples: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: f32,
    source_bpm: f32,
    divisions: u32,
) -> bool {
    if engine.is_null() || samples.is_null() || frames == 0 || channels == 0 {
        return false;
    }
    let engine = &*engine;
    if channel as usize >= LOOP_CHANNEL_COUNT as usize {
        return false;
    }
    let total = frames as usize * channels as usize;
    let slice = slice::from_raw_parts(samples, total);
    match StereoSampleBuffer::from_interleaved(slice, channels as usize, sample_rate) {
        Ok(mut buffer) => {
            if buffer.is_empty() {
                return false;
            }
            // Tag the pending take so `warp_ratio()` is correct the moment it lands,
            // rather than falling back to 1.0 until the host retags post-swap.
            // `set_source_bpm` filters non-finite/<= 0, so 0.0 means "untagged".
            buffer.set_source_bpm((source_bpm > 0.0).then_some(source_bpm));
            // Defer to the audio thread — see `gooey_engine_loop_load`.
            engine
                .mixer_control
                .queue_swap(channel as usize, buffer, divisions)
        }
        Err(_) => false,
    }
}

/// Drop a pending queued swap on a loop channel (Cancel / re-select the playing
/// take / transport stop). No-op if nothing is queued.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_cancel_queued_swap(
    engine: *mut GooeyEngine,
    channel: u32,
) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.cancel_queued_swap(channel as usize);
    }
}

/// Count of queued swaps that have completed on this channel since engine creation.
/// The host samples this when it queues and watches it increment to learn the swap
/// landed (drives the UI's "queued -> playing" flip). Returns 0 for a null engine
/// or out-of-range channel.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_swaps_completed(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    match engine.as_ref() {
        Some(engine) => engine.mixer_control.swaps_completed(channel as usize),
        None => 0,
    }
}

/// Get a loop channel's current playhead as a normalized `[0, 1]` position.
/// Returns 0.0 for a null engine or empty/out-of-range channel.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_get_position(
    engine: *const GooeyEngine,
    channel: u32,
) -> f32 {
    match engine.as_ref() {
        Some(engine) => engine.mixer_control.position(channel as usize),
        None => 0.0,
    }
}

/// Append an effect (an `EFFECT_*` id) to a loop channel's chain. Returns the
/// new effect's slot index, or -1 on failure (null engine, bad channel, or an
/// effect id that is not a per-channel effect, e.g. the master limiter).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_add(
    engine: *mut GooeyEngine,
    channel: u32,
    effect_id: u32,
) -> i32 {
    match engine.as_ref() {
        Some(engine) => {
            let ch = channel as usize;
            if ch >= LOOP_CHANNEL_COUNT as usize || !ChannelEffect::is_valid_id(effect_id) {
                return -1;
            }
            engine
                .mixer_control
                .effect_add(ch, effect_id)
                .map_or(-1, |slot| slot as i32)
        }
        None => -1,
    }
}

/// Remove the effect at `slot` from a loop channel's chain. Returns `true` if an
/// effect was removed.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_remove(
    engine: *mut GooeyEngine,
    channel: u32,
    slot: u32,
) -> bool {
    match engine.as_ref() {
        Some(engine) => {
            let ch = channel as usize;
            if ch >= LOOP_CHANNEL_COUNT as usize {
                return false;
            }
            engine.mixer_control.effect_remove(ch, slot as usize)
        }
        None => false,
    }
}

/// Move the effect at `slot` to `new_position` within a loop channel's chain.
/// Returns `true` on success.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_move(
    engine: *mut GooeyEngine,
    channel: u32,
    slot: u32,
    new_position: u32,
) -> bool {
    match engine.as_ref() {
        Some(engine) => {
            let ch = channel as usize;
            if ch >= LOOP_CHANNEL_COUNT as usize {
                return false;
            }
            engine
                .mixer_control
                .effect_move(ch, slot as usize, new_position as usize)
        }
        None => false,
    }
}

/// Remove all effects from a loop channel's chain.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_clear(engine: *mut GooeyEngine, channel: u32) {
    if let Some(engine) = engine.as_ref() {
        engine.mixer_control.effect_clear(channel as usize);
    }
}

/// Set a parameter (`*_PARAM_*` id) on the effect at `slot` of a loop channel.
/// Parameter ids and value ranges match `gooey_engine_set_global_effect_param`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_set_param(
    engine: *mut GooeyEngine,
    channel: u32,
    slot: u32,
    param: u32,
    value: f32,
) {
    if let Some(engine) = engine.as_ref() {
        engine
            .mixer_control
            .effect_set_param(channel as usize, slot as usize, param, value);
    }
}

/// Return the number of effects in a loop channel's chain (0 for a null engine
/// or out-of-range channel).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_count(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    match engine.as_ref() {
        Some(engine) => engine.mixer_control.effect_count(channel as usize) as u32,
        None => 0,
    }
}

/// Return the `EFFECT_*` id of the effect at `slot` of a loop channel, or -1 if
/// the engine is null or the channel/slot is out of range.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_effect_type_at(
    engine: *const GooeyEngine,
    channel: u32,
    slot: u32,
) -> i32 {
    match engine.as_ref() {
        Some(engine) => engine
            .mixer_control
            .effect_type_at(channel as usize, slot as usize)
            .map_or(-1, |id| id as i32),
        None => -1,
    }
}

/// Return the length, in samples, of the granulator's currently loaded buffer.
///
/// Returns 0 if `engine` is null. Immediately after `gooey_engine_new`, the
/// granulator holds a 1-sample silent placeholder, so a return value of 1
/// (with no `set_buffer` call) indicates "no host buffer loaded yet".
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_buffer_len(engine: *const GooeyEngine) -> u32 {
    if engine.is_null() {
        return 0;
    }
    let engine = &*engine;
    engine.granulator.buffer_len() as u32
}

/// Return the sample rate of the granulator's currently loaded buffer.
///
/// Returns 0.0 if `engine` is null.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_buffer_sample_rate(
    engine: *const GooeyEngine,
) -> f32 {
    if engine.is_null() {
        return 0.0;
    }
    let engine = &*engine;
    engine.granulator.buffer_sample_rate()
}

/// Trigger the granulator with a velocity, starting a cloud of grains.
///
/// Unlike drum-channel triggers, granulator triggers are applied immediately
/// against the engine's current time and are not deferred through an atomic
/// pending flag. The caller is expected to invoke this from the host thread
/// (e.g. UI / MIDI input handler), not from inside the audio render callback.
///
/// `velocity` is clamped to 0.0-1.0.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_trigger(engine: *mut GooeyEngine, velocity: f32) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let velocity = velocity.clamp(0.0, 1.0);
    engine
        .granulator
        .trigger_with_velocity(engine.current_time, velocity);
}

/// Set a granulator parameter by index. All values are normalized 0.0-1.0.
///
/// Parameter indices: see the `GRANULATOR_PARAM_*` constants. Unknown indices
/// are silently ignored, matching the pattern used by other instrument
/// setters in this file.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_set_param(
    engine: *mut GooeyEngine,
    param: u32,
    value: f32,
) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    let value = value.clamp(0.0, 1.0);
    match param {
        GRANULATOR_PARAM_SCAN_POSITION => engine.granulator.set_scan_position(value),
        GRANULATOR_PARAM_GRAIN_LENGTH => engine.granulator.set_grain_length(value),
        GRANULATOR_PARAM_SPRAY => engine.granulator.set_spray(value),
        GRANULATOR_PARAM_PITCH => engine.granulator.set_pitch(value),
        GRANULATOR_PARAM_DENSITY => engine.granulator.set_density(value),
        GRANULATOR_PARAM_TEXTURE => engine.granulator.set_texture(value),
        GRANULATOR_PARAM_DIRECTION => engine.granulator.set_direction(value),
        GRANULATOR_PARAM_CLOUD_DURATION => engine.granulator.set_cloud_duration(value),
        GRANULATOR_PARAM_VOLUME => engine.granulator.set_volume(value),
        GRANULATOR_PARAM_RANDOM_TIMING => engine.granulator.set_random_timing(value),
        GRANULATOR_PARAM_RANDOM_AMP => engine.granulator.set_random_amp(value),
        GRANULATOR_PARAM_DRIVE => engine.granulator.set_drive(value),
        _ => {}
    }
}

/// Read the most-recently-set value of a granulator parameter, in the same
/// normalized 0.0-1.0 range used by `gooey_engine_granulator_set_param`.
///
/// Returns `f32::NAN` if `engine` is null or `param` is unrecognized.
/// Reads the `SmoothedParam::target()` so callers see the value they last
/// wrote even before the audio thread has finished smoothing into it.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_get_param(
    engine: *const GooeyEngine,
    param: u32,
) -> f32 {
    if engine.is_null() {
        return f32::NAN;
    }
    let engine = &*engine;
    match param {
        GRANULATOR_PARAM_SCAN_POSITION => engine.granulator.scan_position(),
        GRANULATOR_PARAM_GRAIN_LENGTH => engine.granulator.grain_length(),
        GRANULATOR_PARAM_SPRAY => engine.granulator.spray(),
        GRANULATOR_PARAM_PITCH => engine.granulator.pitch(),
        GRANULATOR_PARAM_DENSITY => engine.granulator.density(),
        GRANULATOR_PARAM_TEXTURE => engine.granulator.texture(),
        GRANULATOR_PARAM_DIRECTION => engine.granulator.direction(),
        GRANULATOR_PARAM_CLOUD_DURATION => engine.granulator.cloud_duration(),
        GRANULATOR_PARAM_VOLUME => engine.granulator.volume(),
        GRANULATOR_PARAM_RANDOM_TIMING => engine.granulator.random_timing(),
        GRANULATOR_PARAM_RANDOM_AMP => engine.granulator.random_amp(),
        GRANULATOR_PARAM_DRIVE => engine.granulator.drive(),
        _ => f32::NAN,
    }
}

/// Seed the granulator's grain-spray PRNG. Used for reproducible output in
/// tests; callers that don't need determinism can ignore this.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_set_seed(engine: *mut GooeyEngine, seed: u32) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    engine.granulator.set_seed(seed);
}

/// Return the number of grains currently sounding inside the granulator.
/// Returns 0 if `engine` is null. Useful for UI metering.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_active_grain_count(
    engine: *const GooeyEngine,
) -> u32 {
    if engine.is_null() {
        return 0;
    }
    let engine = &*engine;
    engine.granulator.active_grain_count() as u32
}

/// Snap all granulator smoothed parameters to their target values, bypassing
/// the usual ~15 ms exponential smoothing. Useful when loading a preset or
/// resetting state between songs without introducing audible glides.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_granulator_snap_params(engine: *mut GooeyEngine) {
    if engine.is_null() {
        return;
    }
    let engine = &mut *engine;
    engine.granulator.snap_params();
}

// ---------------------------------------------------------------------------
// Offline bounce
// ---------------------------------------------------------------------------

impl GooeyEngine {
    /// Render `bars` bars of audio offline into a new buffer.
    fn bounce_to_buffer(&mut self, bars: u32) -> Vec<f32> {
        let samples_per_bar = 4.0_f64 * (60.0 / self.bpm as f64) * self.sample_rate as f64;
        let total_samples = (bars as f64 * samples_per_bar).round() as usize;

        // Reset engine to a clean state
        self.current_time = 0.0;

        // The monitor click is a listening aid and is never part of an export.
        // `render` reads this flag and skips the metronome entirely, so the
        // click's post-limiter position alone is not what keeps it out of the
        // bounce — this flag is. If this function panics mid-loop the flag
        // stays set and the click goes silent until the next bounce; `render`
        // is `catch_unwind`-wrapped at the FFI boundary but this path is not.
        self.offline_bounce = true;
        self.metronome.reset();
        for seq in self.sequencers_iter_mut() {
            seq.reset();
            seq.start();
        }
        for lfo in &mut self.lfos {
            lfo.reset();
        }
        for voice in self.voices_iter_mut() {
            voice.mute_gain.snap();
            voice.channel_gain.snap();
            voice.pan.snap();
        }
        self.graph.snap_strip_params();
        self.master_gain.snap();
        self.final_output_mix.snap();
        self.final_output_gain.snap();
        self.limiter_mix.snap();
        self.limiter_threshold.snap();
        self.limiter.set_threshold(self.limiter_threshold.get());

        // Render in chunks using the same path as real-time playback. `render`
        // writes interleaved stereo (`[l, r]` per frame), so each frame is
        // downmixed to a single mono sample for this mono bounce buffer —
        // otherwise a panned channel (e.g. hard-left `[l, 0]`) would be written
        // as alternating samples and zeros.
        let mut output = Vec::with_capacity(total_samples);
        let frames_per_chunk = 512;
        let mut chunk_buf = vec![0.0_f32; frames_per_chunk * 2];

        let mut remaining = total_samples;
        while remaining > 0 {
            let frames = remaining.min(frames_per_chunk);
            let slice = &mut chunk_buf[..frames * 2];
            for s in slice.iter_mut() {
                *s = 0.0;
            }
            self.render(slice);
            for frame in slice.chunks_exact(2) {
                output.push(0.5 * (frame[0] + frame[1]));
            }
            remaining -= frames;
        }

        for seq in self.sequencers_iter_mut() {
            seq.stop();
        }

        self.offline_bounce = false;
        self.metronome.reset();

        output
    }
}

/// Bounce the engine offline for the given number of bars.
///
/// Returns a heap-allocated `f32` buffer. The caller must free it with
/// [`gooey_engine_free_buffer`]. The number of samples is written to
/// `out_length`.
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`.
/// - `out_length` must be a valid pointer to a `u32`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_bounce_to_buffer(
    engine: *mut GooeyEngine,
    bars: u32,
    out_length: *mut u32,
) -> *mut f32 {
    if engine.is_null() || out_length.is_null() {
        return std::ptr::null_mut();
    }
    let engine = &mut *engine;
    let buffer = engine.bounce_to_buffer(bars);
    if buffer.len() > u32::MAX as usize {
        return std::ptr::null_mut();
    }
    let len = buffer.len() as u32;
    let boxed = buffer.into_boxed_slice();
    let ptr = Box::into_raw(boxed) as *mut f32;
    *out_length = len;
    ptr
}

/// Free a buffer returned by [`gooey_engine_bounce_to_buffer`].
///
/// # Safety
/// - `buffer` must have been returned by `gooey_engine_bounce_to_buffer`.
/// - `length` must match the `out_length` value from that call.
/// - Must only be called once per buffer.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_free_buffer(buffer: *mut f32, length: u32) {
    if buffer.is_null() {
        return;
    }
    let slice = std::slice::from_raw_parts_mut(buffer, length as usize);
    drop(Box::from_raw(slice as *mut [f32]));
}

/// Bounce the engine offline and write a WAV file.
///
/// Returns `true` on success. The file is written as mono 16-bit PCM
/// at the engine's sample rate.
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`.
/// - `path` must be a valid null-terminated UTF-8 string.
#[cfg(feature = "bounce")]
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_bounce_to_wav(
    engine: *mut GooeyEngine,
    bars: u32,
    path: *const std::os::raw::c_char,
) -> bool {
    if engine.is_null() || path.is_null() {
        return false;
    }
    let engine = &mut *engine;
    let path_str = match std::ffi::CStr::from_ptr(path).to_str() {
        Ok(s) => s,
        Err(_) => return false,
    };

    let buffer = engine.bounce_to_buffer(bars);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: engine.sample_rate as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = match hound::WavWriter::create(path_str, spec) {
        Ok(w) => w,
        Err(_) => return false,
    };

    let scale = i16::MAX as f32;
    for &sample in &buffer {
        if writer
            .write_sample((sample * scale).round() as i16)
            .is_err()
        {
            return false;
        }
    }

    writer.finalize().is_ok()
}

/// Render a single loop channel offline to a stereo WAV file.
///
/// Renders only `channel`, **after** its gain fader and effect chain but
/// **ignoring mute/solo**, into a 44.1 kHz-agnostic (engine sample rate)
/// stereo 32-bit float WAV. The channel's cursor and effect DSP are reset,
/// `preroll_frame_count` frames are rendered and discarded to warm the effects
/// (delay/reverb feedback), the loop cursor is then restarted while the warmed
/// effect state is preserved, and exactly `frame_count` stereo frames are
/// written with no appended tail — so a shorter selected loop region tiles
/// seamlessly and the file ends on the bar-aligned boundary.
///
/// Returns `true` on success. Returns `false` for a null engine/path, an empty
/// path, `frame_count == 0`, an out-of-range `channel`, a channel with no
/// loaded buffer, or any file-write error.
///
/// This drives the channel directly and is **not** real-time safe: it must not
/// run concurrently against the same engine's realtime render callback. Callers
/// (e.g. Whirlpool) invoke it on a disposable offline engine.
///
/// Because it drives the channel directly rather than going through
/// `GooeyEngine::render`, it needs no metronome bypass — the monitor click can
/// never reach this output regardless of whether it is enabled.
///
/// # Safety
/// - `engine` must be a valid pointer returned by `gooey_engine_new`.
/// - `path` must be a valid null-terminated UTF-8 string.
#[cfg(feature = "bounce")]
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_render_to_wav(
    engine: *mut GooeyEngine,
    channel: u32,
    frame_count: u32,
    preroll_frame_count: u32,
    path: *const std::os::raw::c_char,
) -> bool {
    if engine.is_null() || path.is_null() || frame_count == 0 {
        return false;
    }
    let engine = &mut *engine;
    let path_str = match std::ffi::CStr::from_ptr(path).to_str() {
        Ok(s) if !s.is_empty() => s,
        _ => return false,
    };

    let mut interleaved: Vec<f32> = Vec::new();
    if !engine.mixer.render_channel_to_interleaved(
        channel as usize,
        frame_count as usize,
        preroll_frame_count as usize,
        &mut interleaved,
    ) {
        return false;
    }

    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: engine.sample_rate as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = match hound::WavWriter::create(path_str, spec) {
        Ok(w) => w,
        Err(_) => return false,
    };
    for &sample in &interleaved {
        if writer.write_sample(sample).is_err() {
            return false;
        }
    }
    writer.finalize().is_ok()
}

// =============================================================================
// Selectable percussion engine
// =============================================================================

/// Opaque host-facing percussion voice with a selectable synthesis topology.
pub struct GooeyPercussionEngine {
    voice: PercussionEngine,
    sample_rate: f32,
    time: f64,
}

fn percussion_engine_kind(kind: u32) -> Option<PercussionEngineKind> {
    match kind {
        PERCUSSION_ENGINE_ROUTING_MATRIX => Some(PercussionEngineKind::RoutingMatrix),
        PERCUSSION_ENGINE_TWIN_CORE => Some(PercussionEngineKind::TwinCore),
        _ => None,
    }
}

fn percussion_preset(preset: u32) -> Option<PercussionPreset> {
    match preset {
        PERCUSSION_PRESET_KICK => Some(PercussionPreset::Kick),
        PERCUSSION_PRESET_TOM => Some(PercussionPreset::Tom),
        PERCUSSION_PRESET_SNARE => Some(PercussionPreset::Snare),
        PERCUSSION_PRESET_CLAP_HYBRID => Some(PercussionPreset::ClapHybrid),
        PERCUSSION_PRESET_METALLIC => Some(PercussionPreset::Metallic),
        _ => None,
    }
}

#[no_mangle]
pub extern "C" fn gooey_percussion_engine_new(
    sample_rate: f32,
    kind: u32,
) -> *mut GooeyPercussionEngine {
    let Some(kind) = percussion_engine_kind(kind) else {
        return std::ptr::null_mut();
    };
    let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        44_100.0
    };
    Box::into_raw(Box::new(GooeyPercussionEngine {
        voice: PercussionEngine::with_selection(sample_rate, kind, PercussionPreset::Kick),
        sample_rate,
        time: 0.0,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_destroy(voice: *mut GooeyPercussionEngine) {
    if !voice.is_null() {
        drop(Box::from_raw(voice));
    }
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_select(
    voice: *mut GooeyPercussionEngine,
    kind: u32,
) -> bool {
    let (Some(voice), Some(kind)) = (voice.as_mut(), percussion_engine_kind(kind)) else {
        return false;
    };
    voice.voice.select_engine(kind);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_get_selected(
    voice: *const GooeyPercussionEngine,
) -> u32 {
    voice
        .as_ref()
        .map_or(u32::MAX, |voice| voice.voice.kind() as u32)
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_set_preset(
    voice: *mut GooeyPercussionEngine,
    preset: u32,
) -> bool {
    let (Some(voice), Some(preset)) = (voice.as_mut(), percussion_preset(preset)) else {
        return false;
    };
    voice.voice.select_preset(preset);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_get_preset(
    voice: *const GooeyPercussionEngine,
) -> u32 {
    voice
        .as_ref()
        .map_or(u32::MAX, |voice| voice.voice.preset() as u32)
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_parameter_count(
    voice: *const GooeyPercussionEngine,
) -> u32 {
    voice
        .as_ref()
        .map_or(0, |voice| voice.voice.parameter_count() as u32)
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_parameter_name(
    voice: *const GooeyPercussionEngine,
    parameter: u32,
) -> *const c_char {
    const ROUTING_NAMES: [&[u8]; 9] = [
        b"pitch\0",
        b"pitch_sweep\0",
        b"sweep_time\0",
        b"decay\0",
        b"body_character\0",
        b"noise\0",
        b"coupling\0",
        b"drive\0",
        b"volume\0",
    ];
    const TWIN_NAMES: [&[u8]; 12] = [
        b"tune\0",
        b"detune\0",
        b"length\0",
        b"body_bias\0",
        b"fm_decay\0",
        b"fm_depth\0",
        b"trigger_delay\0",
        b"harmonics\0",
        b"noise_filter\0",
        b"noise_decay\0",
        b"noise_bias\0",
        b"volume\0",
    ];
    let Some(voice) = voice.as_ref() else {
        return std::ptr::null();
    };
    let names = match voice.voice.kind() {
        PercussionEngineKind::RoutingMatrix => ROUTING_NAMES.as_slice(),
        PercussionEngineKind::TwinCore => TWIN_NAMES.as_slice(),
    };
    names
        .get(parameter as usize)
        .map_or(std::ptr::null(), |name| name.as_ptr().cast())
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_set_parameter(
    voice: *mut GooeyPercussionEngine,
    parameter: u32,
    value: f32,
) -> bool {
    voice.as_mut().is_some_and(|voice| {
        voice
            .voice
            .set_parameter_normalized(parameter as usize, value)
    })
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_get_parameter(
    voice: *const GooeyPercussionEngine,
    parameter: u32,
) -> f32 {
    voice
        .as_ref()
        .and_then(|voice| voice.voice.parameter_normalized(parameter as usize))
        .unwrap_or(f32::NAN)
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_trigger(
    voice: *mut GooeyPercussionEngine,
    velocity: f32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.trigger_with_velocity(voice.time, velocity);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_render(
    voice: *mut GooeyPercussionEngine,
    output: *mut f32,
    frame_count: u32,
) -> bool {
    if output.is_null() {
        return false;
    }
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let output = slice::from_raw_parts_mut(output, frame_count as usize);
    let step = 1.0 / voice.sample_rate as f64;
    for sample in output {
        *sample = voice.voice.tick(voice.time);
        voice.time += step;
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_reset(voice: *mut GooeyPercussionEngine) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.reset();
    voice.time = 0.0;
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_percussion_engine_set_midi_note(
    voice: *mut GooeyPercussionEngine,
    note: u8,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.set_midi_note(note.min(127));
    true
}

// =============================================================================
// Standalone twin-core percussion voice (engine-specific advanced controls)
// =============================================================================

/// Opaque standalone handle for hosts that do not use `GooeyEngine`.
pub struct GooeyTwinCorePercVoice {
    voice: TwinCorePercVoice,
    sample_rate: f32,
    time: f64,
}

fn twin_core_perc_preset(preset: u32) -> Option<TwinCorePercConfig> {
    match preset {
        TWIN_CORE_PERC_PRESET_KICK => Some(TwinCorePercConfig::kick()),
        TWIN_CORE_PERC_PRESET_TOM => Some(TwinCorePercConfig::tom()),
        TWIN_CORE_PERC_PRESET_SNARE => Some(TwinCorePercConfig::snare()),
        TWIN_CORE_PERC_PRESET_CLAP => Some(TwinCorePercConfig::clap()),
        TWIN_CORE_PERC_PRESET_METALLIC => Some(TwinCorePercConfig::metallic()),
        _ => None,
    }
}

/// Allocate a standalone twin-core percussion voice. Destroy it with
/// `gooey_twin_core_perc_destroy`.
#[no_mangle]
pub extern "C" fn gooey_twin_core_perc_new(sample_rate: f32) -> *mut GooeyTwinCorePercVoice {
    let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        44_100.0
    };
    Box::into_raw(Box::new(GooeyTwinCorePercVoice {
        voice: TwinCorePercVoice::new(sample_rate),
        sample_rate,
        time: 0.0,
    }))
}

/// # Safety
/// `voice` must be null or a pointer returned by `gooey_twin_core_perc_new`
/// that has not already been destroyed.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_destroy(voice: *mut GooeyTwinCorePercVoice) {
    if !voice.is_null() {
        drop(Box::from_raw(voice));
    }
}

/// Replace the voice with a factory preset. Returns false for an invalid handle
/// or preset ID.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_preset(
    voice: *mut GooeyTwinCorePercVoice,
    preset: u32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let Some(config) = twin_core_perc_preset(preset) else {
        return false;
    };
    voice.voice = TwinCorePercVoice::with_config(voice.sample_rate, config);
    true
}

/// Trigger both the body and noise envelopes at the current render time.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_trigger(
    voice: *mut GooeyTwinCorePercVoice,
    velocity: f32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.trigger_with_velocity(voice.time, velocity);
    true
}

/// Trigger only the independent noise envelope at the current render time.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_trigger_noise(
    voice: *mut GooeyTwinCorePercVoice,
    velocity: f32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice
        .voice
        .trigger_noise_with_velocity(voice.time, velocity);
    true
}

/// Render mono samples into a caller-owned buffer and advance the voice clock.
///
/// # Safety
/// `output` must point to at least `frame_count` writable `f32` values and must
/// not overlap `voice`.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_render(
    voice: *mut GooeyTwinCorePercVoice,
    output: *mut f32,
    frame_count: u32,
) -> bool {
    if output.is_null() {
        return false;
    }
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let output = slice::from_raw_parts_mut(output, frame_count as usize);
    let time_step = 1.0 / voice.sample_rate as f64;
    for sample in output {
        *sample = voice.voice.tick(voice.time);
        voice.time += time_step;
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_reset(voice: *mut GooeyTwinCorePercVoice) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.reset();
    voice.time = 0.0;
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_is_active(
    voice: *const GooeyTwinCorePercVoice,
) -> bool {
    voice.as_ref().is_some_and(|voice| voice.voice.is_active())
}

/// Set one of the 12 continuous controls using a normalized 0–1 value.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_parameter(
    voice: *mut GooeyTwinCorePercVoice,
    parameter: u32,
    value: f32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    if parameter >= TWIN_CORE_PERC_PARAM_COUNT || !value.is_finite() {
        return false;
    }
    voice
        .voice
        .set_parameter_normalized(parameter as usize, value);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_get_parameter(
    voice: *const GooeyTwinCorePercVoice,
    parameter: u32,
) -> f32 {
    voice
        .as_ref()
        .and_then(|voice| voice.voice.parameter_normalized(parameter as usize))
        .unwrap_or(f32::NAN)
}

/// Return a static, null-terminated parameter name, or null for an invalid ID.
#[no_mangle]
pub extern "C" fn gooey_twin_core_perc_parameter_name(parameter: u32) -> *const c_char {
    const NAMES: [&[u8]; 12] = [
        b"tune\0",
        b"detune\0",
        b"length\0",
        b"body_bias\0",
        b"fm_decay\0",
        b"fm_depth\0",
        b"trigger_delay\0",
        b"harmonics\0",
        b"noise_filter\0",
        b"noise_decay\0",
        b"noise_bias\0",
        b"volume\0",
    ];
    NAMES
        .get(parameter as usize)
        .map_or(std::ptr::null(), |name| name.as_ptr().cast())
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_body_mode(
    voice: *mut GooeyTwinCorePercVoice,
    mode: u32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let mode = match mode {
        TWIN_CORE_PERC_BODY_LOW => TwinCorePercBodyMode::Low,
        TWIN_CORE_PERC_BODY_MID => TwinCorePercBodyMode::Mid,
        TWIN_CORE_PERC_BODY_HIGH => TwinCorePercBodyMode::High,
        _ => return false,
    };
    voice.voice.set_body_mode(mode);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_get_body_mode(
    voice: *const GooeyTwinCorePercVoice,
) -> u32 {
    match voice
        .as_ref()
        .map(|voice| voice.voice.config_targets().body_mode)
    {
        Some(TwinCorePercBodyMode::Low) => TWIN_CORE_PERC_BODY_LOW,
        Some(TwinCorePercBodyMode::Mid) => TWIN_CORE_PERC_BODY_MID,
        Some(TwinCorePercBodyMode::High) => TWIN_CORE_PERC_BODY_HIGH,
        None => u32::MAX,
    }
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_noise_mode(
    voice: *mut GooeyTwinCorePercVoice,
    mode: u32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let mode = match mode {
        TWIN_CORE_PERC_NOISE_LOWPASS => TwinCorePercNoiseMode::Lowpass,
        TWIN_CORE_PERC_NOISE_HIGHPASS => TwinCorePercNoiseMode::Highpass,
        TWIN_CORE_PERC_NOISE_BODY => TwinCorePercNoiseMode::Body,
        _ => return false,
    };
    voice.voice.set_noise_mode(mode);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_get_noise_mode(
    voice: *const GooeyTwinCorePercVoice,
) -> u32 {
    match voice
        .as_ref()
        .map(|voice| voice.voice.config_targets().noise_mode)
    {
        Some(TwinCorePercNoiseMode::Lowpass) => TWIN_CORE_PERC_NOISE_LOWPASS,
        Some(TwinCorePercNoiseMode::Highpass) => TWIN_CORE_PERC_NOISE_HIGHPASS,
        Some(TwinCorePercNoiseMode::Body) => TWIN_CORE_PERC_NOISE_BODY,
        None => u32::MAX,
    }
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_seed(
    voice: *mut GooeyTwinCorePercVoice,
    seed: u32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.set_seed(seed);
    true
}

#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_midi_note(
    voice: *mut GooeyTwinCorePercVoice,
    note: u8,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    voice.voice.set_midi_note(note.min(127));
    true
}

/// Set a safety ring limit in seconds. A non-positive value disables it.
#[no_mangle]
pub unsafe extern "C" fn gooey_twin_core_perc_set_ring_limit(
    voice: *mut GooeyTwinCorePercVoice,
    seconds: f32,
) -> bool {
    let Some(voice) = voice.as_mut() else {
        return false;
    };
    let limit = if seconds.is_finite() && seconds > 0.0 {
        Some(seconds)
    } else {
        None
    };
    voice.voice.set_ring_limit_secs(limit);
    true
}

// =============================================================================
// Macros and motions
// =============================================================================
//
// A macro is one 0-1 control connected to up to MACRO_MAX_MAPPINGS
// parameters. Each mapping stores the parameter value at macro 0 ("from") and
// at macro 1 ("to"). A motion is a one-shot automation of one macro's value:
// it ramps the macro to a target over a duration along a curve, then holds,
// returns, or snaps back. A macro LFO cycles one macro's value continuously at
// a tempo-synced rate. See docs/macros-motions-abi.md.
//
// Threading: macro/motion/LFO definition edits, macro values, trigger/stop,
// and status getters go through a render-boundary queue and atomics and may be
// called while rendering. Capture begin/commit/cancel read and write
// parameters through the legacy setter paths and follow the same
// host-serialized contract as `gooey_engine_set_*_param`.

/// Number of macros.
pub const MACRO_COUNT: u32 = 16;
/// Maximum parameters one macro can drive.
pub const MACRO_MAX_MAPPINGS: u32 = 16;
/// Number of motion slots.
pub const MOTION_SLOT_COUNT: u32 = 32;
/// Returned by integer getters for an invalid macro, slot, or unconfigured motion.
pub const AUTOMATION_INVALID: u32 = 0xFFFF_FFFF;

const _: () = assert!(MACRO_COUNT as usize == crate::automation::MACRO_COUNT);
const _: () = assert!(MACRO_MAX_MAPPINGS as usize == crate::automation::MACRO_MAX_MAPPINGS);
const _: () = assert!(MOTION_SLOT_COUNT as usize == crate::automation::MOTION_SLOT_COUNT);

/// Parameter target: poly synth. `index` is 0, `param` is a POLY_PARAM_*
/// constant (waveform selectors excluded). Values are normalized 0-1.
pub const PARAM_TARGET_POLY: u32 = 0;
/// Parameter target: drum voice. `index` is the channel (INSTRUMENT_KICK..
/// INSTRUMENT_TOM by default), `param` is the *_PARAM_* constant for the
/// channel's current instrument (SNARE_PARAM_FILTER_TYPE excluded; bass
/// channels are not mappable). Values are normalized 0-1.
pub const PARAM_TARGET_DRUM: u32 = 1;
/// Parameter target: global effect. `index` is an EFFECT_* constant, `param`
/// the effect's *_PARAM_* constant. Values use the same units as
/// `gooey_engine_set_global_effect_param`. Delay timing/ping-pong and the
/// waveshapers are not mappable.
pub const PARAM_TARGET_GLOBAL_EFFECT: u32 = 2;

/// Capture commit: replace the macro's mappings with the captured changes.
pub const MACRO_CAPTURE_REPLACE: u32 = 0;
/// Capture commit: add captured changes to the macro. Parameters the macro
/// already drives keep their "from" value and take the new "to" value.
pub const MACRO_CAPTURE_MERGE: u32 = 1;
/// Capture commit error: bad macro/mode, or no capture in progress.
pub const MACRO_CAPTURE_ERROR_INVALID: i32 = -1;
/// Capture commit error: the result would exceed MACRO_MAX_MAPPINGS. The
/// capture stays open so some changes can be undone before retrying.
pub const MACRO_CAPTURE_ERROR_TOO_MANY: i32 = -2;

/// Motion curve: constant speed.
pub const MOTION_CURVE_LINEAR: u32 = 0;
/// Motion curve: slow start, fast finish.
pub const MOTION_CURVE_EASE_IN: u32 = 1;
/// Motion curve: fast start, slow finish.
pub const MOTION_CURVE_EASE_OUT: u32 = 2;
/// Motion curve: slow start and finish.
pub const MOTION_CURVE_S_CURVE: u32 = 3;

/// Motion end mode: stay at the target.
pub const MOTION_END_HOLD: u32 = 0;
/// Motion end mode: retrace back to the start over the same duration.
pub const MOTION_END_RETURN: u32 = 1;
/// Motion end mode: jump back to the start as soon as the target is reached.
pub const MOTION_END_SNAP_BACK: u32 = 2;

/// Motion duration unit: beats at the engine BPM (follows tempo changes).
pub const MOTION_DURATION_BEATS: u32 = 0;
/// Motion duration unit: milliseconds.
pub const MOTION_DURATION_MS: u32 = 1;

/// Motion start: immediately.
pub const MOTION_QUANTIZE_NONE: u32 = 0;
/// Motion start: next beat while the transport runs.
pub const MOTION_QUANTIZE_BEAT: u32 = 1;
/// Motion start: next 4-beat bar while the transport runs.
pub const MOTION_QUANTIZE_BAR: u32 = 2;

/// Motion state: not running.
pub const MOTION_STATE_IDLE: u32 = 0;
/// Motion state: waiting for a quantized start.
pub const MOTION_STATE_PENDING: u32 = 1;
/// Motion state: ramping toward the target.
pub const MOTION_STATE_RUNNING: u32 = 2;
/// Motion state: ramping back to the start (MOTION_END_RETURN).
pub const MOTION_STATE_RETURNING: u32 = 3;

const _: () = assert!(MotionPhase::Idle as u32 == MOTION_STATE_IDLE);
const _: () = assert!(MotionPhase::Pending as u32 == MOTION_STATE_PENDING);
const _: () = assert!(MotionPhase::Forward as u32 == MOTION_STATE_RUNNING);
const _: () = assert!(MotionPhase::Returning as u32 == MOTION_STATE_RETURNING);

/// Macro LFO shape: raised cosine, 0 → 1 → 0 over a cycle.
pub const MACRO_LFO_SHAPE_SINE: u32 = 0;
/// Macro LFO shape: linear 0 → 1 → 0.
pub const MACRO_LFO_SHAPE_TRIANGLE: u32 = 1;
/// Macro LFO shape: linear ramp 0 → 1, then jump back to 0.
pub const MACRO_LFO_SHAPE_SAW: u32 = 2;
/// Macro LFO shape: 0 for the first half of the cycle, 1 for the second.
pub const MACRO_LFO_SHAPE_SQUARE: u32 = 3;

/// Macro LFO state: not driving its macro.
pub const MACRO_LFO_STATE_STOPPED: u32 = 0;
/// Macro LFO state: cycling its macro.
pub const MACRO_LFO_STATE_RUNNING: u32 = 1;

const _: () = assert!(MacroLfoShape::Sine as u32 == MACRO_LFO_SHAPE_SINE);
const _: () = assert!(MacroLfoShape::Triangle as u32 == MACRO_LFO_SHAPE_TRIANGLE);
const _: () = assert!(MacroLfoShape::Saw as u32 == MACRO_LFO_SHAPE_SAW);
const _: () = assert!(MacroLfoShape::Square as u32 == MACRO_LFO_SHAPE_SQUARE);

/// Frames between macro/motion updates (~0.7 ms at 48 kHz). Parameter
/// smoothers interpolate between updates.
const AUTOMATION_CONTROL_INTERVAL: u32 = 32;

/// Minimum change, relative to a parameter's range, that capture registers.
const CAPTURE_EPSILON: f32 = 1e-4;

fn macro_slot(index: u32) -> Option<usize> {
    ((index as usize) < crate::automation::MACRO_COUNT).then_some(index as usize)
}

fn motion_slot(slot: u32) -> Option<usize> {
    ((slot as usize) < crate::automation::MOTION_SLOT_COUNT).then_some(slot as usize)
}

impl GooeyEngine {
    /// Parameters whose current value differs from the capture snapshot.
    fn macro_capture_changes(&self) -> Option<Vec<MacroMapping>> {
        let snapshot = self.macro_capture.as_ref()?;
        Some(
            snapshot
                .iter()
                .filter_map(|&(target, from)| {
                    let (min, max) = self.automation_param_range(target)?;
                    let to = self.automation_param_read(target)?;
                    ((to - from).abs() > CAPTURE_EPSILON * (max - min)).then_some(MacroMapping {
                        target,
                        from,
                        to,
                    })
                })
                .collect(),
        )
    }

    /// Edit one configured motion definition under the producer lock.
    fn edit_motion(&self, slot: u32, edit: impl FnOnce(&mut MotionDefinition) -> bool) -> bool {
        let Some(slot) = motion_slot(slot) else {
            return false;
        };
        self.automation_control
            .edit(|state| state.motions[slot].as_mut().is_some_and(edit))
            .unwrap_or(false)
    }

    fn motion_definition(&self, slot: u32) -> Option<MotionDefinition> {
        let slot = motion_slot(slot)?;
        self.automation_control
            .read(|state| state.motions[slot])
            .flatten()
    }

    fn macro_definition(&self, index: usize) -> Option<MacroDefinition> {
        self.automation_control.read(|state| state.macros[index])
    }

    /// Edit a macro LFO's settings. A running LFO takes them at the next
    /// buffer, keeping its phase.
    fn edit_macro_lfo(&self, macro_index: u32, edit: impl FnOnce(&mut MacroLfoSettings)) -> bool {
        let Some(index) = macro_slot(macro_index) else {
            return false;
        };
        self.automation_control
            .edit(|state| {
                let mut settings = state.lfos[index];
                edit(&mut settings);
                if state.lfo_running(index)
                    && !state.push(AutomationCommand::ConfigureLfo { index, settings })
                {
                    return false;
                }
                state.lfos[index] = settings;
                true
            })
            .unwrap_or(false)
    }

    fn macro_lfo_settings(&self, macro_index: u32) -> Option<MacroLfoSettings> {
        let index = macro_slot(macro_index)?;
        self.automation_control.read(|state| state.lfos[index])
    }

    /// Queue a stop for a running LFO. It holds the macro value the host last
    /// observed (published by the previous buffer), so the macro getter, the
    /// poly projection, and the rendered parameters all agree on it.
    fn stop_macro_lfo_locked(&self, state: &mut AutomationState, index: usize) -> bool {
        if !state.lfo_running(index) {
            return true;
        }
        let hold = self.automation_control.macro_value(index).unwrap_or(0.0);
        if !state.push(AutomationCommand::StopLfo { index, hold }) {
            return false;
        }
        let phase = self.automation_control.lfo_phase(index).unwrap_or(0.0);
        self.automation_control.publish_lfo(index, phase, hold);
        self.project_poly_macro_locked(state, index, hold);
        true
    }

    /// Mirror a macro's latest published value into the poly projection.
    fn project_poly_macro_current(&self, index: usize) {
        if let Some(value) = self.automation_control.macro_value(index) {
            self.project_poly_macro(index, value);
        }
    }

    /// Replace a macro definition in the projection and queue it for render.
    fn replace_macro(&self, index: usize, edit: impl FnOnce(&mut MacroDefinition) -> bool) -> bool {
        self.automation_control
            .edit(|state: &mut AutomationState| {
                if !state.has_room(1) {
                    return false;
                }
                let mut definition = state.macros[index];
                if !edit(&mut definition) {
                    return false;
                }
                state.macros[index] = definition;
                state.push(AutomationCommand::ReplaceMacro { index, definition })
            })
            .unwrap_or(false)
    }
}

// -----------------------------------------------------------------------------
// Capture
// -----------------------------------------------------------------------------

/// Begin capturing a macro. Snapshots every mappable parameter; the user then
/// adjusts parameters with the normal setters and calls
/// `gooey_engine_macro_capture_commit`. Calling again restarts the capture.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Host-serialized like `gooey_engine_set_*_param`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_capture_begin(engine: *mut GooeyEngine) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let snapshot = engine
        .automation_targets()
        .into_iter()
        .filter_map(|target| {
            engine
                .automation_param_read(target)
                .map(|value| (target, value))
        })
        .collect();
    engine.macro_capture = Some(snapshot);
    true
}

/// Whether a macro capture is in progress.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_is_capturing(engine: *const GooeyEngine) -> bool {
    engine
        .as_ref()
        .is_some_and(|engine| engine.macro_capture.is_some())
}

/// Number of parameters changed since `gooey_engine_macro_capture_begin`, or
/// -1 when no capture is in progress.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Host-serialized like `gooey_engine_set_*_param`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_capture_get_change_count(
    engine: *const GooeyEngine,
) -> i32 {
    engine
        .as_ref()
        .and_then(GooeyEngine::macro_capture_changes)
        .map_or(-1, |changes| changes.len() as i32)
}

/// Register the captured changes into `macro_index` and end the capture.
///
/// Each changed parameter becomes a mapping from its pre-capture value (macro
/// 0) to its current value (macro 1). The changed parameters revert to their
/// pre-capture values, the macro is set to 0, and motions on it stop.
///
/// Returns the macro's mapping count, MACRO_CAPTURE_ERROR_INVALID, or
/// MACRO_CAPTURE_ERROR_TOO_MANY (capture stays open, nothing changes).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Host-serialized like `gooey_engine_set_*_param`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_capture_commit(
    engine: *mut GooeyEngine,
    macro_index: u32,
    mode: u32,
) -> i32 {
    let Some(engine) = engine.as_mut() else {
        return MACRO_CAPTURE_ERROR_INVALID;
    };
    let Some(index) = macro_slot(macro_index) else {
        return MACRO_CAPTURE_ERROR_INVALID;
    };
    if mode != MACRO_CAPTURE_REPLACE && mode != MACRO_CAPTURE_MERGE {
        return MACRO_CAPTURE_ERROR_INVALID;
    }
    let Some(changes) = engine.macro_capture_changes() else {
        return MACRO_CAPTURE_ERROR_INVALID;
    };

    let committed = engine.automation_control.edit(|state| {
        if !state.has_room(2) {
            return Err(MACRO_CAPTURE_ERROR_INVALID);
        }
        let mut definition = if mode == MACRO_CAPTURE_MERGE {
            state.macros[index]
        } else {
            MacroDefinition::default()
        };
        for change in &changes {
            let mapping = match definition.find(change.target) {
                Some(existing) => MacroMapping {
                    to: change.to,
                    ..*existing
                },
                None => *change,
            };
            if !definition.upsert(mapping) {
                return Err(MACRO_CAPTURE_ERROR_TOO_MANY);
            }
        }
        state.macros[index] = definition;
        state.push(AutomationCommand::ReplaceMacro { index, definition });
        state.push(AutomationCommand::SetMacroValue { index, value: 0.0 });
        Ok(definition)
    });
    let definition = match committed {
        Some(Ok(definition)) => definition,
        Some(Err(code)) => return code,
        None => return MACRO_CAPTURE_ERROR_INVALID,
    };

    for change in &changes {
        engine.automation_param_host_write(change.target, change.from);
    }
    engine.automation_control.publish_macro_value(index, 0.0);
    engine.project_poly_macro(index, 0.0);
    engine.macro_capture = None;
    definition.len() as i32
}

/// End a capture without registering it. With `revert`, parameters changed
/// since the capture began return to their pre-capture values; otherwise the
/// changes are kept as ordinary edits.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Host-serialized like `gooey_engine_set_*_param`.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_capture_cancel(
    engine: *mut GooeyEngine,
    revert: bool,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    let Some(changes) = engine.macro_capture_changes() else {
        return false;
    };
    if revert {
        for change in &changes {
            engine.automation_param_host_write(change.target, change.from);
        }
    }
    engine.macro_capture = None;
    true
}

// -----------------------------------------------------------------------------
// Macros
// -----------------------------------------------------------------------------

/// Add a mapping to a macro, or update the mapping for the same parameter.
/// `from`/`to` are clamped to the parameter's range. Returns false for an
/// invalid macro, unmappable parameter, non-finite value, full macro, or full
/// command queue.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_add_mapping(
    engine: *const GooeyEngine,
    macro_index: u32,
    kind: u32,
    index: u32,
    param: u32,
    from: f32,
    to: f32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    let Some(slot) = macro_slot(macro_index) else {
        return false;
    };
    let target = ParamTarget::new(kind, index, param);
    let Some((min, max)) = engine.automation_param_range(target) else {
        return false;
    };
    if !from.is_finite() || !to.is_finite() {
        return false;
    }
    let mapping = MacroMapping {
        target,
        from: from.clamp(min, max),
        to: to.clamp(min, max),
    };
    engine.replace_macro(slot, |definition| definition.upsert(mapping))
}

/// Remove the mapping for one parameter from a macro.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_remove_mapping(
    engine: *const GooeyEngine,
    macro_index: u32,
    kind: u32,
    index: u32,
    param: u32,
) -> bool {
    let (Some(engine), Some(slot)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    let target = ParamTarget::new(kind, index, param);
    engine.replace_macro(slot, |definition| definition.remove(target))
}

/// Remove every mapping from a macro. Parameters keep their current values.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_clear(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> bool {
    let (Some(engine), Some(slot)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    engine.replace_macro(slot, |definition| {
        definition.clear();
        true
    })
}

/// Number of mappings in a macro (0 when invalid).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_get_mapping_count(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> u32 {
    engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, slot)| engine.macro_definition(slot))
        .map_or(0, |definition| definition.len() as u32)
}

/// Read mapping `mapping_index` of a macro into the out pointers. Any out
/// pointer may be null. Returns false when the macro or mapping is invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
/// Non-null out pointers must be valid for writes.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_get_mapping(
    engine: *const GooeyEngine,
    macro_index: u32,
    mapping_index: u32,
    out_kind: *mut u32,
    out_index: *mut u32,
    out_param: *mut u32,
    out_from: *mut f32,
    out_to: *mut f32,
) -> bool {
    let Some(mapping) = engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, slot)| engine.macro_definition(slot))
        .and_then(|definition| definition.mappings().get(mapping_index as usize).copied())
    else {
        return false;
    };
    if let Some(out) = out_kind.as_mut() {
        *out = mapping.target.kind;
    }
    if let Some(out) = out_index.as_mut() {
        *out = mapping.target.index;
    }
    if let Some(out) = out_param.as_mut() {
        *out = mapping.target.param;
    }
    if let Some(out) = out_from.as_mut() {
        *out = mapping.from;
    }
    if let Some(out) = out_to.as_mut() {
        *out = mapping.to;
    }
    true
}

/// Set a macro's position (0-1, clamped) by hand. Stops any motion or LFO
/// driving the macro, like grabbing a fader during automation. Mapped parameters
/// follow within one control interval.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_set_value(
    engine: *const GooeyEngine,
    macro_index: u32,
    value: f32,
) -> bool {
    let (Some(engine), Some(index)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    if !value.is_finite() {
        return false;
    }
    let value = value.clamp(0.0, 1.0);
    engine
        .automation_control
        .edit(|state| {
            if !state.push(AutomationCommand::SetMacroValue { index, value }) {
                return false;
            }
            engine.automation_control.publish_macro_value(index, value);
            engine.project_poly_macro_locked(state, index, value);
            true
        })
        .unwrap_or(false)
}

/// A macro's live position (animates while a motion runs), or NaN when invalid.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_get_value(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> f32 {
    engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, index)| engine.automation_control.macro_value(index))
        .unwrap_or(f32::NAN)
}

// -----------------------------------------------------------------------------
// Motions
// -----------------------------------------------------------------------------

/// Point a motion slot at a macro and target value (0-1, clamped). An
/// unconfigured slot gets defaults: 4 beats, linear, hold, start from the
/// current value, no quantize. A configured slot keeps its other settings.
/// Running instances are unaffected until the next trigger.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_configure(
    engine: *const GooeyEngine,
    slot: u32,
    macro_index: u32,
    target: f32,
) -> bool {
    let (Some(engine), Some(slot), Some(macro_index)) =
        (engine.as_ref(), motion_slot(slot), macro_slot(macro_index))
    else {
        return false;
    };
    if !target.is_finite() {
        return false;
    }
    let target = target.clamp(0.0, 1.0);
    engine
        .automation_control
        .edit(|state| {
            let definition = state.motions[slot]
                .get_or_insert_with(|| MotionDefinition::new(macro_index, target));
            definition.macro_index = macro_index;
            definition.target = target;
        })
        .is_some()
}

/// Unconfigure a motion slot and stop it.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_clear(engine: *const GooeyEngine, slot: u32) -> bool {
    let (Some(engine), Some(slot)) = (engine.as_ref(), motion_slot(slot)) else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| {
            // Leave the slot configured when the stop cannot be queued, so
            // getters never report a motion gone that is still running.
            if !state.push(AutomationCommand::StopMotion { slot }) {
                return false;
            }
            state.motions[slot] = None;
            true
        })
        .unwrap_or(false)
}

/// Whether a motion slot is configured.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_is_configured(
    engine: *const GooeyEngine,
    slot: u32,
) -> bool {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .is_some()
}

/// The macro a motion drives, or AUTOMATION_INVALID.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_macro(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(AUTOMATION_INVALID, |definition| {
            definition.macro_index as u32
        })
}

/// A motion's target macro value, or NaN when unconfigured.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_target(
    engine: *const GooeyEngine,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(f32::NAN, |definition| definition.target)
}

/// Set an explicit start value (0-1), or pass NaN to start from wherever the
/// macro is when the motion begins. An explicit start makes a Hold motion
/// repeatable: each trigger jumps to the start and ramps again.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_set_start(
    engine: *const GooeyEngine,
    slot: u32,
    start: f32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if start.is_infinite() {
        return false;
    }
    let start = (!start.is_nan()).then(|| start.clamp(0.0, 1.0));
    engine.edit_motion(slot, |definition| {
        definition.start = start;
        true
    })
}

/// A motion's explicit start value, or NaN when it starts from the current
/// value or is unconfigured.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_start(
    engine: *const GooeyEngine,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .and_then(|definition| definition.start)
        .unwrap_or(f32::NAN)
}

/// Set a motion's duration (one leg; MOTION_END_RETURN takes twice as long).
/// `unit` is MOTION_DURATION_BEATS or MOTION_DURATION_MS; `value` must be
/// finite and non-negative.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_set_duration(
    engine: *const GooeyEngine,
    slot: u32,
    unit: u32,
    value: f32,
) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    if !value.is_finite() || value < 0.0 {
        return false;
    }
    let duration = match unit {
        MOTION_DURATION_BEATS => MotionDuration::Beats(value),
        MOTION_DURATION_MS => MotionDuration::Millis(value),
        _ => return false,
    };
    engine.edit_motion(slot, |definition| {
        definition.duration = duration;
        true
    })
}

/// A motion's duration unit, or AUTOMATION_INVALID.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_duration_unit(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(AUTOMATION_INVALID, |definition| match definition.duration {
            MotionDuration::Beats(_) => MOTION_DURATION_BEATS,
            MotionDuration::Millis(_) => MOTION_DURATION_MS,
        })
}

/// A motion's duration value in its unit, or NaN.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_duration_value(
    engine: *const GooeyEngine,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(f32::NAN, |definition| match definition.duration {
            MotionDuration::Beats(value) | MotionDuration::Millis(value) => value,
        })
}

/// Set a motion's curve (MOTION_CURVE_*).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_set_curve(
    engine: *const GooeyEngine,
    slot: u32,
    curve: u32,
) -> bool {
    let (Some(engine), Some(curve)) = (engine.as_ref(), MotionCurve::from_u32(curve)) else {
        return false;
    };
    engine.edit_motion(slot, |definition| {
        definition.curve = curve;
        true
    })
}

/// A motion's curve, or AUTOMATION_INVALID.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_curve(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(AUTOMATION_INVALID, |definition| definition.curve.as_u32())
}

/// Set a motion's end mode (MOTION_END_*).
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_set_end_mode(
    engine: *const GooeyEngine,
    slot: u32,
    end_mode: u32,
) -> bool {
    let (Some(engine), Some(end_mode)) = (engine.as_ref(), MotionEndMode::from_u32(end_mode))
    else {
        return false;
    };
    engine.edit_motion(slot, |definition| {
        definition.end_mode = end_mode;
        true
    })
}

/// A motion's end mode, or AUTOMATION_INVALID.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_end_mode(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(AUTOMATION_INVALID, |definition| {
            definition.end_mode.as_u32()
        })
}

/// Set a motion's start quantization (MOTION_QUANTIZE_*). Quantization only
/// applies while the transport runs; otherwise the motion starts at once.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_set_quantize(
    engine: *const GooeyEngine,
    slot: u32,
    quantize: u32,
) -> bool {
    let (Some(engine), Some(quantize)) = (engine.as_ref(), MotionQuantize::from_u32(quantize))
    else {
        return false;
    };
    engine.edit_motion(slot, |definition| {
        definition.quantize = quantize;
        true
    })
}

/// A motion's start quantization, or AUTOMATION_INVALID.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_quantize(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.motion_definition(slot))
        .map_or(AUTOMATION_INVALID, |definition| {
            definition.quantize.as_u32()
        })
}

/// Start (or restart) a configured motion at the next render buffer. Any
/// other motion or LFO driving the same macro stops. A motion without an
/// explicit start that takes over a running LFO starts from the macro value
/// last reported by `gooey_engine_macro_get_value`. Returns false when the slot is
/// unconfigured or the command queue is full.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_trigger(
    engine: *const GooeyEngine,
    slot: u32,
) -> bool {
    let (Some(engine), Some(slot)) = (engine.as_ref(), motion_slot(slot)) else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| {
            let Some(mut definition) = state.motions[slot] else {
                return false;
            };
            // Taking over a running LFO, a motion without an explicit start
            // starts from the value the host last saw, just as an LFO stop
            // holds it. The render thread's LFO may have moved on since, so
            // this keeps the projection below equal to the rendered outcome.
            if definition.start.is_none() && state.lfo_running(definition.macro_index) {
                definition.start = engine
                    .automation_control
                    .macro_value(definition.macro_index);
            }
            if !state.push(AutomationCommand::StartMotion { slot, definition }) {
                return false;
            }
            // Project where the macro will come to rest so poly getters and
            // later preset edits agree with the motion's outcome.
            let resting = match definition.end_mode {
                MotionEndMode::Hold => Some(definition.target),
                MotionEndMode::Return | MotionEndMode::SnapBack => definition.start.or_else(|| {
                    engine
                        .automation_control
                        .macro_value(definition.macro_index)
                }),
            };
            if let Some(resting) = resting {
                engine.project_poly_macro_locked(state, definition.macro_index, resting);
            }
            true
        })
        .unwrap_or(false)
}

/// Stop a motion where it is. The macro keeps its current value.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_stop(engine: *const GooeyEngine, slot: u32) -> bool {
    let (Some(engine), Some(slot)) = (engine.as_ref(), motion_slot(slot)) else {
        return false;
    };
    let stopped = engine
        .automation_control
        .edit(|state| {
            state
                .push(AutomationCommand::StopMotion { slot })
                .then(|| state.motions[slot].map(|definition| definition.macro_index))
        })
        .flatten();
    let Some(macro_index) = stopped else {
        return false;
    };
    if let Some(index) = macro_index {
        engine.project_poly_macro_current(index);
    }
    true
}

/// Stop every motion. Macros keep their current values.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_stop_all(engine: *const GooeyEngine) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    let stopped = engine
        .automation_control
        .edit(|state| state.push(AutomationCommand::StopAll))
        .unwrap_or(false);
    if stopped {
        for index in 0..crate::automation::MACRO_COUNT {
            engine.project_poly_macro_current(index);
        }
    }
    stopped
}

/// A motion's state (MOTION_STATE_*) as of the last rendered buffer, or
/// AUTOMATION_INVALID for an invalid slot.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_state(
    engine: *const GooeyEngine,
    slot: u32,
) -> u32 {
    engine
        .as_ref()
        .zip(motion_slot(slot))
        .and_then(|(engine, slot)| engine.automation_control.motion_phase(slot))
        .unwrap_or(AUTOMATION_INVALID)
}

/// A motion's overall progress 0-1 as of the last rendered buffer (with
/// MOTION_END_RETURN the outbound leg is 0-0.5), or NaN for an invalid slot.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_motion_get_progress(
    engine: *const GooeyEngine,
    slot: u32,
) -> f32 {
    engine
        .as_ref()
        .zip(motion_slot(slot))
        .and_then(|(engine, slot)| engine.automation_control.motion_progress(slot))
        .unwrap_or(f32::NAN)
}

// -----------------------------------------------------------------------------
// Macro LFOs
// -----------------------------------------------------------------------------

/// Cycle length for a macro LFO rate: LFO_TIMING_FOUR_BARS through
/// LFO_TIMING_SIXTEENTH (LFO_TIMING_THIRTY_SECOND is not accepted).
fn macro_lfo_division(rate: u32) -> Option<MusicalDivision> {
    MusicalDivision::from_timing_constant(rate)
        .filter(|division| *division != MusicalDivision::ThirtySecond)
}

/// Set a macro LFO's shape (MACRO_LFO_SHAPE_*). Default: sine. A running LFO
/// switches shape at the next buffer without losing its phase.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_set_shape(
    engine: *const GooeyEngine,
    macro_index: u32,
    shape: u32,
) -> bool {
    let (Some(engine), Some(shape)) = (engine.as_ref(), MacroLfoShape::from_u32(shape)) else {
        return false;
    };
    engine.edit_macro_lfo(macro_index, |settings| settings.shape = shape)
}

/// A macro LFO's shape, or AUTOMATION_INVALID for an invalid macro.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_get_shape(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.macro_lfo_settings(macro_index))
        .map_or(AUTOMATION_INVALID, |settings| settings.shape.as_u32())
}

/// Set a macro LFO's cycle length as an LFO_TIMING_* constant from
/// LFO_TIMING_SIXTEENTH (1/16 note) to LFO_TIMING_FOUR_BARS. Default: one
/// bar. Cycles follow the engine BPM; a running LFO changes speed at the next
/// buffer without losing its phase.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_set_rate(
    engine: *const GooeyEngine,
    macro_index: u32,
    rate: u32,
) -> bool {
    let (Some(engine), Some(division)) = (engine.as_ref(), macro_lfo_division(rate)) else {
        return false;
    };
    engine.edit_macro_lfo(macro_index, |settings| settings.division = division)
}

/// A macro LFO's rate (LFO_TIMING_*), or AUTOMATION_INVALID for an invalid
/// macro.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_get_rate(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.macro_lfo_settings(macro_index))
        .map_or(AUTOMATION_INVALID, |settings| {
            settings.division.timing_constant()
        })
}

/// Start (or restart) a macro's LFO from phase 0 at the next render buffer.
/// The macro jumps to 0 and then cycles through its mappings continuously,
/// whether or not the transport runs. Any motion driving the macro stops.
/// Returns false for an invalid macro or a full command queue.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_start(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> bool {
    let (Some(engine), Some(index)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| {
            let settings = state.lfos[index];
            if !state.push(AutomationCommand::StartLfo { index, settings }) {
                return false;
            }
            let start = settings.shape.eval(0.0);
            engine.automation_control.publish_macro_value(index, start);
            engine.automation_control.publish_lfo(index, 0.0, start);
            engine.project_poly_macro_locked(state, index, start);
            true
        })
        .unwrap_or(false)
}

/// Stop a macro's LFO. The macro holds the value last reported by
/// `gooey_engine_macro_get_value`. Stopping an LFO that is not running
/// succeeds and changes nothing.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_stop(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> bool {
    let (Some(engine), Some(index)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| engine.stop_macro_lfo_locked(state, index))
        .unwrap_or(false)
}

/// Stop every macro LFO; each macro holds its last reported value. Stops
/// nothing and returns false when the command queue cannot take them all.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_stop_all(engine: *const GooeyEngine) -> bool {
    let Some(engine) = engine.as_ref() else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| {
            let running = (0..crate::automation::MACRO_COUNT)
                .filter(|&index| state.lfo_running(index))
                .count();
            if !state.has_room(running) {
                return false;
            }
            (0..crate::automation::MACRO_COUNT)
                .all(|index| engine.stop_macro_lfo_locked(state, index))
        })
        .unwrap_or(false)
}

/// Restart a running macro LFO's cycle at phase 0 (the macro jumps to 0)
/// without changing its settings. Does nothing when the LFO is stopped.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_reset_phase(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> bool {
    let (Some(engine), Some(index)) = (engine.as_ref(), macro_slot(macro_index)) else {
        return false;
    };
    engine
        .automation_control
        .edit(|state| {
            if !state.lfo_running(index) {
                return true;
            }
            if !state.push(AutomationCommand::ResetLfoPhase { index }) {
                return false;
            }
            let start = state.lfos[index].shape.eval(0.0);
            engine.automation_control.publish_macro_value(index, start);
            engine.automation_control.publish_lfo(index, 0.0, start);
            true
        })
        .unwrap_or(false)
}

/// A macro LFO's state (MACRO_LFO_STATE_*), or AUTOMATION_INVALID for an
/// invalid macro. Reflects start/stop calls, motion triggers, and manual
/// macro values immediately.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_get_state(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> u32 {
    engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, index)| engine.automation_control.read(|s| s.lfo_running(index)))
        .map_or(AUTOMATION_INVALID, |running| {
            if running {
                MACRO_LFO_STATE_RUNNING
            } else {
                MACRO_LFO_STATE_STOPPED
            }
        })
}

/// A macro LFO's output (0-1) as of the last rendered buffer; after a stop,
/// the held value. NaN for an invalid macro.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_get_value(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> f32 {
    engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, index)| engine.automation_control.lfo_value(index))
        .unwrap_or(f32::NAN)
}

/// A macro LFO's cycle phase (0-1) as of the last rendered buffer, or NaN for
/// an invalid macro.
///
/// # Safety
/// `engine` must be a valid pointer returned by `gooey_engine_new`, or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_macro_lfo_get_phase(
    engine: *const GooeyEngine,
    macro_index: u32,
) -> f32 {
    engine
        .as_ref()
        .zip(macro_slot(macro_index))
        .and_then(|(engine, index)| engine.automation_control.lfo_phase(index))
        .unwrap_or(f32::NAN)
}

#[cfg(test)]
mod automation_tests {
    use super::*;

    fn render(engine: &mut GooeyEngine, seconds: f32) {
        let mut buffer = [0.0_f32; 256 * 2];
        let mut frames = (seconds * engine.sample_rate) as usize;
        while frames > 0 {
            let chunk = frames.min(256);
            engine.render(&mut buffer[..chunk * 2]);
            frames -= chunk;
        }
    }

    fn live_cutoff(engine: &GooeyEngine) -> f32 {
        engine
            .poly_synth
            .params
            .target(POLY_PARAM_FILTER_CUTOFF)
            .unwrap()
    }

    #[test]
    fn poly_motion_ramps_live_synth_and_survives_preset_edits() {
        let mut engine = GooeyEngine::new(48_000.0);
        let engine_ptr: *mut GooeyEngine = &mut engine;
        unsafe {
            assert!(gooey_engine_macro_add_mapping(
                engine_ptr,
                0,
                PARAM_TARGET_POLY,
                0,
                POLY_PARAM_FILTER_CUTOFF,
                0.9,
                0.1,
            ));
            assert!(gooey_engine_motion_configure(engine_ptr, 0, 0, 1.0));
            assert!(gooey_engine_motion_set_duration(
                engine_ptr,
                0,
                MOTION_DURATION_MS,
                200.0
            ));
            assert!(gooey_engine_motion_trigger(engine_ptr, 0));
        }
        render(&mut engine, 0.1);
        assert!((live_cutoff(&engine) - 0.5).abs() < 0.02);

        // An unrelated preset edit re-applies the whole config at the next
        // buffer; the running motion reasserts its parameter.
        unsafe {
            assert!(gooey_engine_poly_set_param(
                engine_ptr,
                POLY_PARAM_VOLUME,
                0.3
            ));
        }
        render(&mut engine, 0.05);
        assert!((live_cutoff(&engine) - 0.3).abs() < 0.02);

        render(&mut engine, 0.1);
        assert!((live_cutoff(&engine) - 0.1).abs() < 1e-6);

        // After the motion, a later preset edit keeps the held value because
        // the trigger projected it into the preset bank.
        unsafe {
            assert!(gooey_engine_poly_set_param(
                engine_ptr,
                POLY_PARAM_VOLUME,
                0.4
            ));
        }
        render(&mut engine, 0.01);
        assert!((live_cutoff(&engine) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn poly_lfo_reasserts_over_preset_edits_and_holds_after_stop() {
        let mut engine = GooeyEngine::new(48_000.0);
        let engine_ptr: *mut GooeyEngine = &mut engine;
        unsafe {
            assert!(gooey_engine_macro_add_mapping(
                engine_ptr,
                0,
                PARAM_TARGET_POLY,
                0,
                POLY_PARAM_FILTER_CUTOFF,
                0.9,
                0.1,
            ));
            assert!(gooey_engine_macro_lfo_set_shape(
                engine_ptr,
                0,
                MACRO_LFO_SHAPE_TRIANGLE
            ));
            assert!(gooey_engine_macro_lfo_set_rate(
                engine_ptr,
                0,
                LFO_TIMING_HALF
            ));
            assert!(gooey_engine_macro_lfo_start(engine_ptr, 0));
        }
        render(&mut engine, 0.3);
        let mapped =
            |engine: &GooeyEngine| 0.9 - 0.8 * engine.automation_control.macro_value(0).unwrap();
        assert!((live_cutoff(&engine) - mapped(&engine)).abs() < 1e-6);

        // An unrelated preset edit re-applies the projected config (the LFO's
        // start value); the running LFO reasserts its parameter.
        unsafe {
            assert!(gooey_engine_poly_set_param(
                engine_ptr,
                POLY_PARAM_VOLUME,
                0.3
            ));
        }
        render(&mut engine, 0.05);
        assert!((live_cutoff(&engine) - mapped(&engine)).abs() < 1e-6);
        assert!(live_cutoff(&engine) < 0.8, "not snapped back to `from`");

        // After a stop, the projection matches the held value exactly, so a
        // later preset edit leaves the live parameter where it is.
        unsafe { assert!(gooey_engine_macro_lfo_stop(engine_ptr, 0)) };
        render(&mut engine, 0.01);
        let held = live_cutoff(&engine);
        assert!((held - mapped(&engine)).abs() < 1e-6);
        unsafe {
            assert!(gooey_engine_poly_set_param(
                engine_ptr,
                POLY_PARAM_VOLUME,
                0.4
            ));
        }
        render(&mut engine, 0.05);
        assert_eq!(live_cutoff(&engine), held);
    }

    #[test]
    fn return_motion_taking_over_an_lfo_returns_to_its_projected_value() {
        let mut engine = GooeyEngine::new(48_000.0);
        let engine_ptr: *mut GooeyEngine = &mut engine;
        unsafe {
            assert!(gooey_engine_macro_add_mapping(
                engine_ptr,
                0,
                PARAM_TARGET_POLY,
                0,
                POLY_PARAM_FILTER_CUTOFF,
                0.9,
                0.1,
            ));
            assert!(gooey_engine_macro_lfo_set_shape(
                engine_ptr,
                0,
                MACRO_LFO_SHAPE_TRIANGLE
            ));
            assert!(gooey_engine_macro_lfo_start(engine_ptr, 0));
        }
        render(&mut engine, 0.3);
        // A render running concurrently with the host has moved the LFO past
        // the value the host last saw.
        let seen = engine.automation_control.macro_value(0).unwrap() - 0.05;
        engine.automation_control.publish_macro_value(0, seen);
        unsafe {
            assert!(gooey_engine_motion_configure(engine_ptr, 0, 0, 1.0));
            assert!(gooey_engine_motion_set_duration(
                engine_ptr,
                0,
                MOTION_DURATION_MS,
                50.0
            ));
            assert!(gooey_engine_motion_set_end_mode(
                engine_ptr,
                0,
                MOTION_END_RETURN
            ));
            assert!(gooey_engine_motion_trigger(engine_ptr, 0));
            // The slot's own setting is untouched.
            assert!(gooey_engine_motion_get_start(engine_ptr, 0).is_nan());
        }
        let projected =
            unsafe { gooey_engine_poly_get_param(engine_ptr, POLY_PARAM_FILTER_CUTOFF) };
        assert!((projected - (0.9 - 0.8 * seen)).abs() < 1e-6);

        render(&mut engine, 0.2);
        assert_eq!(
            engine.automation_control.motion_phase(0),
            Some(MOTION_STATE_IDLE)
        );
        assert!((live_cutoff(&engine) - projected).abs() < 1e-6);
    }

    #[test]
    fn manual_macro_value_writes_live_drum_param() {
        let mut engine = GooeyEngine::new(48_000.0);
        let engine_ptr: *mut GooeyEngine = &mut engine;
        unsafe {
            assert!(gooey_engine_macro_add_mapping(
                engine_ptr,
                0,
                PARAM_TARGET_DRUM,
                INSTRUMENT_HIHAT,
                HIHAT_PARAM_TONE,
                0.0,
                1.0,
            ));
            assert!(gooey_engine_macro_set_value(engine_ptr, 0, 0.25));
        }
        render(&mut engine, 0.01);
        let tone = engine
            .voice(INSTRUMENT_HIHAT as usize)
            .unwrap()
            .instrument
            .get_param(HIHAT_PARAM_TONE);
        assert!((tone - 0.25).abs() < 1e-6);
    }
}

#[cfg(test)]
mod clip_transpose_tests {
    use super::*;

    #[test]
    fn transpose_requires_a_loaded_slot_and_a_finite_bounded_value() {
        let engine = gooey_engine_new(48_000.0);
        let samples = [0.1f32; 4_800];
        unsafe {
            assert!(!gooey_engine_clip_set_transpose(
                std::ptr::null_mut(),
                0,
                0,
                1.0
            ));
            assert!(!gooey_engine_clip_set_transpose(engine, 0, 0, 1.0));
            assert!(gooey_engine_clip_load_with_playback(
                engine,
                0,
                0,
                samples.as_ptr(),
                4_800,
                1,
                48_000.0,
                120.0,
                1.0,
                true,
            ));
            assert!(gooey_engine_clip_set_transpose(engine, 0, 0, -7.0));
            assert!(gooey_engine_clip_set_transpose(
                engine,
                0,
                0,
                CLIP_TRANSPOSE_MAX_SEMITONES
            ));
            for semitones in [f32::NAN, f32::INFINITY, 24.5, -24.5] {
                assert!(!gooey_engine_clip_set_transpose(engine, 0, 0, semitones));
            }
            assert!(!gooey_engine_clip_set_transpose(
                engine,
                CLIP_COLUMN_COUNT,
                0,
                1.0
            ));
            gooey_engine_free(engine);
        }
    }
}

#[cfg(test)]
mod output_stage_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn engine_free_waits_for_a_callback_in_the_entry_window() {
        let engine = gooey_engine_new(44_100.0);
        let entry_guard = EngineRenderEntryGuard::enter();
        let engine_address = engine as usize;
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || unsafe {
            gooey_engine_free(engine_address as *mut GooeyEngine);
            done_tx.send(()).unwrap();
        });

        std::thread::sleep(Duration::from_millis(10));
        assert!(done_rx.try_recv().is_err());
        drop(entry_guard);
        done_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn limiter_bypass_and_threshold_changes_ramp_without_a_hard_step() {
        let mut engine = GooeyEngine::new(44_100.0);
        let input = StereoFrame::mono(0.8);

        let dry = apply_limiter_mix(&engine.limiter, input, engine.limiter_mix.get());
        let fully_limited = engine.limiter.process_stereo(input);
        engine.limiter_mix.set_target(1.0);
        let first_mix = engine.limiter_mix.tick();
        let first_enabled = apply_limiter_mix(&engine.limiter, input, first_mix);
        assert!(
            (first_enabled.l - dry.l).abs() < (fully_limited.l - dry.l).abs() * 0.01,
            "first bypass step should be a small fraction of the settled change"
        );
        for _ in 0..44_100 {
            engine.limiter_mix.tick();
        }
        assert_eq!(engine.limiter_mix.get(), 1.0);
        assert_eq!(
            apply_limiter_mix(&engine.limiter, input, engine.limiter_mix.get()),
            fully_limited
        );

        let old_output = engine.limiter.process_stereo(input);
        engine.limiter_threshold.set_target(0.1);
        engine
            .limiter
            .set_threshold(engine.limiter_threshold.tick());
        let first_threshold_output = engine.limiter.process_stereo(input);
        let hard_output = SoftLimiter::new(0.1).process_stereo(input);
        assert!(
            (first_threshold_output.l - old_output.l).abs()
                < (hard_output.l - old_output.l).abs() * 0.01,
            "first threshold step should be a small fraction of the settled change"
        );
        for _ in 0..44_100 {
            engine
                .limiter
                .set_threshold(engine.limiter_threshold.tick());
        }
        assert_eq!(engine.limiter_threshold.get(), 0.1);
        assert_eq!(engine.limiter.process_stereo(input), hard_output);
    }
}

/// Worker/control endpoint for three synchronized pre-strip stereo tracks.
/// Attach only while rendering is stopped. Control calls have one producer;
/// drain has one worker consumer; feed has one worker producer. Retain endpoint
/// until workers join; engine and endpoint may be destroyed in either order.
pub struct GooeyTrackTape {
    shared: Arc<crate::track_tape::Shared>,
}
/// # Safety
/// Engine must be valid and stopped; tracks must be distinct existing mixer tracks.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_tape_new(
    engine: *mut GooeyEngine,
    a: u32,
    b: u32,
    c: u32,
) -> *mut GooeyTrackTape {
    let tracks = [a, b, c];
    gooey_engine_track_tape_new_with_tracks(engine, tracks.as_ptr(), 3)
}
/// Attach one to eight distinct pre-strip stereo buses, in interleaved lane order.
/// Configure before rendering. The legacy constructor retains its six-channel layout.
/// # Safety
/// Valid stopped engine; tracks references track_count readable u32 values.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_tape_new_with_tracks(
    engine: *mut GooeyEngine,
    tracks: *const u32,
    track_count: u32,
) -> *mut GooeyTrackTape {
    let Some(e) = engine.as_mut() else {
        return std::ptr::null_mut();
    };
    if tracks.is_null()
        || !(1..=crate::track_tape::MAX_LANES as u32).contains(&track_count)
        || e.track_tape.is_some()
    {
        return std::ptr::null_mut();
    }
    let tracks = slice::from_raw_parts(tracks, track_count as usize);
    if tracks
        .iter()
        .enumerate()
        .any(|(i, t)| *t as usize >= e.graph.track_count() || tracks[..i].contains(t))
    {
        return std::ptr::null_mut();
    }
    let mut layout = [0; crate::track_tape::MAX_LANES];
    for (i, t) in tracks.iter().enumerate() {
        layout[i] = *t as usize;
    }
    let shared = crate::track_tape::Shared::new(tracks.len() * 2);
    e.track_tape = Some(crate::track_tape::Renderer::new(shared.clone(), layout));
    Box::into_raw(Box::new(GooeyTrackTape { shared }))
}
/// Number of interleaved float channels per frame; zero for null.
/// # Safety
/// Endpoint must be valid or null.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_get_channel_count(t: *const GooeyTrackTape) -> u32 {
    t.as_ref().map_or(0, |t| t.shared.channels as u32)
}
/// # Safety
/// Endpoint must be valid; join its worker threads before freeing it.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_free(t: *mut GooeyTrackTape) {
    if !t.is_null() {
        drop(Box::from_raw(t));
    }
}
/// Queue command: 0 return to live, 1 arm at beat, 2 stop, 3 play frame count,
/// 4 arm at the next 4/4 bar computed by render.
/// Returns generation or zero on invalid arguments/full queue.
/// # Safety
/// Valid endpoint. One serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_command(
    t: *const GooeyTrackTape,
    command: u32,
    start_beat: f64,
    frames: u64,
) -> u64 {
    let Some(t) = t.as_ref() else {
        return 0;
    };
    let c = match command {
        0 => crate::track_tape::Command::Live,
        1 if start_beat.is_finite() && start_beat >= 0. => {
            crate::track_tape::Command::Arm(start_beat)
        }
        2 => crate::track_tape::Command::Stop,
        3 if frames > 0 => crate::track_tape::Command::Play(frames),
        4 => crate::track_tape::Command::ArmNextBar,
        _ => return 0,
    };
    t.shared.command(c)
}
/// State: 0 live, 1 armed, 2 recording, 3 stopped, 4 playing, 5 ended, 6 overflow, 7 underrun.
/// # Safety
/// Valid endpoint; snapshot fields use acquire atomic reads.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_get_state(t: *const GooeyTrackTape) -> u32 {
    t.as_ref()
        .map_or(0, |t| t.shared.state.load(Ordering::Acquire))
}
/// # Safety
/// Valid endpoint.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_get_frames(t: *const GooeyTrackTape) -> u64 {
    t.as_ref()
        .map_or(0, |t| t.shared.frames.load(Ordering::Acquire))
}
/// # Safety
/// Valid endpoint.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_get_applied_generation(t: *const GooeyTrackTape) -> u64 {
    t.as_ref()
        .map_or(0, |t| t.shared.applied.load(Ordering::Acquire))
}
/// Drain capture. Layout per frame: stereo pairs in constructor track order. Returns frames copied.
/// # Safety
/// Valid endpoint and output with capacity_frames * get_channel_count(t) floats. Single worker consumer.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_drain(
    t: *const GooeyTrackTape,
    out: *mut f32,
    capacity_frames: u32,
) -> u32 {
    if out.is_null() {
        return 0;
    }
    t.as_ref().map_or(0, |t| {
        t.shared.drain(std::slice::from_raw_parts_mut(
            out,
            capacity_frames as usize * t.shared.channels,
        )) as u32
    })
}
/// Feed playback; returns accepted frames. Retry remainder when queue is full.
/// # Safety
/// Valid endpoint and finite input with frames * get_channel_count(t) floats. Single worker producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_feed(
    t: *const GooeyTrackTape,
    input: *const f32,
    frames: u32,
) -> u32 {
    if input.is_null() {
        return 0;
    }
    let Some(t) = t.as_ref() else {
        return 0;
    };
    let samples = std::slice::from_raw_parts(input, frames as usize * t.shared.channels);
    if samples.iter().any(|x| !x.is_finite()) {
        return 0;
    }
    t.shared.feed(samples) as u32
}
/// Discard previous capture, only after stop/live acknowledgement and worker drain.
/// # Safety
/// Valid endpoint. Single capture consumer; must not run during active capture.
#[no_mangle]
pub unsafe extern "C" fn gooey_track_tape_discard_capture(t: *const GooeyTrackTape) {
    if let Some(t) = t.as_ref() {
        if matches!(t.shared.state.load(Ordering::Acquire), 0 | 3 | 5 | 6 | 7) {
            t.shared.discard_capture();
        }
    }
}

/// Queue a bounded primitive studio edit. See docs/track-tape.md for opcode table.
/// Invalid opcodes/nonfinite values return zero. Parameter-specific bounds use
/// the corresponding legacy setter. Only render executes the setter.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_edit(
    control: *mut GooeyLiveControl,
    op: u32,
    a: u32,
    b: u32,
    c: u32,
    x: f32,
    y: f32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !x.is_finite() || !y.is_finite() || !matches!(op,0..=15|17..=27|29..=33) {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::Edit {
            generation,
            op,
            a,
            b,
            c,
            x,
            y,
        })
        .map_or(0, |_| generation)
}
/// Prepare a drum-slot instrument and preset on control, swap on render, retire
/// old DSP on control. Preserves sequencer/mixer/tuning; resets parameter locks.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_replace_voice(
    control: *mut GooeyLiveControl,
    channel: u32,
    kind: u32,
    preset: u32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if channel >= 4 || !matches!(kind, 0..=3 | 5 | 6) || preset > 4 {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    if !control.shared.reserve_voice() {
        return 0;
    }
    let rate = control.sample_rate;
    let instrument = match kind {
        0 => ChannelInstrument::Kick(KickDrum::new(rate)),
        1 => ChannelInstrument::Snare(SnareDrum::new(rate)),
        2 => ChannelInstrument::HiHat(HiHat2::new(rate)),
        3 => ChannelInstrument::Tom(Tom2::new(rate)),
        5 => ChannelInstrument::Resonator(PercussionEngine::with_selection(
            rate,
            PercussionEngineKind::RoutingMatrix,
            PercussionPreset::ALL[preset as usize],
        )),
        6 => ChannelInstrument::TwinCore(PercussionEngine::with_selection(
            rate,
            PercussionEngineKind::TwinCore,
            PercussionPreset::ALL[preset as usize],
        )),
        _ => unreachable!(),
    };
    let prepared = Box::new((instrument, ChannelBlender::default_for_type(kind)));
    match control.shared.submit(LiveCommand::ReplaceVoice {
        generation,
        channel: channel as usize,
        prepared,
    }) {
        Ok(()) => generation,
        Err(command) => {
            drop(command);
            control.shared.release_voice_credit();
            0
        }
    }
}

/// Queue the complete nine-effect master order; limiter always remains final.
/// # Safety
/// Valid endpoint and ids points to count u32s. Serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_set_master_order(
    control: *mut GooeyLiveControl,
    ids: *const u32,
    count: u32,
) -> u64 {
    let Some(c) = control.as_mut() else {
        return 0;
    };
    c.shared.reap_retired();
    if ids.is_null() || count != 9 {
        return 0;
    }
    let input = std::slice::from_raw_parts(ids, 9);
    if input
        .iter()
        .enumerate()
        .any(|(i, x)| !is_reorderable_effect(*x) || input[..i].contains(x))
    {
        return 0;
    }
    let Some(generation) = live_generation(c) else {
        return 0;
    };
    c.shared
        .submit(LiveCommand::MasterOrder {
            generation,
            order: input.try_into().unwrap(),
        })
        .map_or(0, |_| generation)
}
/// Read render-published drum parameter target; NaN for bad channel/parameter.
/// # Safety
/// Valid endpoint. Safe to poll concurrently with rendering.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_get_channel_param(
    control: *const GooeyLiveControl,
    channel: u32,
    param: u32,
) -> f32 {
    control.as_ref().map_or(f32::NAN, |c| {
        c.shared.channel_param(channel as usize, param as usize)
    })
}

/// Apply pending tape/control commands after the host has synchronously stopped
/// its audio callback. Allows interrupted recordings to finalize without waiting
/// for a callback that the OS will not issue.
/// # Safety
/// Valid engine. Host MUST ensure no render call is active or can start.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_track_tape_flush_stopped(engine: *mut GooeyEngine) {
    if let Some(e) = engine.as_mut() {
        e.apply_live_control_commands();
        e.mixer.apply_control_commands();
        let beat = e.mixer.transport_beat();
        if let Some(t) = &mut e.track_tape {
            t.begin_buffer(beat);
        }
    }
}

// ---------------------------------------------------------------------------
// Note-loop synths: several melodic parts beside the chord synth
// ---------------------------------------------------------------------------

/// One note in a synth loop, in 96 ticks per quarter note.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GooeyNoteLoopEvent {
    pub start_tick: u32,
    pub duration_ticks: u32,
    pub note: u32,
    pub velocity: f32,
}

/// Register a note-loop synth and return its id, or -1 when all are in use.
/// Route `SOURCE_NOTE_SYNTH_BASE + id` to a mixer track afterwards. Configure
/// before rendering and before attaching live control.
/// # Safety
/// `engine` must be null or a valid engine that is not rendering.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_note_synth_register(engine: *mut GooeyEngine) -> i32 {
    let Some(engine) = engine.as_mut() else {
        return -1;
    };
    let Some(index) = engine.note_synths.iter().position(Option::is_none) else {
        return -1;
    };
    if engine.live_control.is_some()
        || !engine
            .graph
            .register_source(SOURCE_NOTE_SYNTH_BASE + index as u32)
    {
        return -1;
    }
    engine.note_synths[index] = Some(NoteSynth::new(engine.sample_rate));
    index as i32
}

/// Give one loop channel (clip column) its own source and route it to `track`.
/// The channel then leaves the shared `SOURCE_LOOPMIXER` sum. Configure before
/// rendering and before attaching live control.
/// # Safety
/// `engine` must be null or a valid engine that is not rendering.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_mixer_route_loop_channel(
    engine: *mut GooeyEngine,
    channel: u32,
    track: u32,
) -> bool {
    let Some(engine) = engine.as_mut() else {
        return false;
    };
    if channel >= LOOP_CHANNEL_COUNT
        || track as usize >= engine.graph.track_count()
        || engine.live_control.is_some()
    {
        return false;
    }
    let source = SOURCE_LOOP_CHANNEL_BASE + channel;
    engine.graph.register_source(source) && engine.graph.route(source, track as usize)
}

/// Mixer source of a registered note synth, or `u32::MAX`.
/// # Safety
/// `engine` must be null or valid.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_note_synth_get_source_id(
    engine: *const GooeyEngine,
    synth: u32,
) -> u32 {
    engine
        .as_ref()
        .and_then(|engine| engine.note_synths.get(synth as usize))
        .and_then(Option::as_ref)
        .map_or(u32::MAX, |_| SOURCE_NOTE_SYNTH_BASE + synth)
}

/// Mixer source of an individually routed loop channel, or `u32::MAX` while the
/// channel still belongs to `SOURCE_LOOPMIXER`.
/// # Safety
/// `engine` must be null or valid.
#[no_mangle]
pub unsafe extern "C" fn gooey_engine_loop_channel_get_source_id(
    engine: *const GooeyEngine,
    channel: u32,
) -> u32 {
    let source = SOURCE_LOOP_CHANNEL_BASE.saturating_add(channel);
    engine
        .as_ref()
        .filter(|engine| {
            channel < LOOP_CHANNEL_COUNT && engine.graph.source_is_active_for_control(source)
        })
        .map_or(u32::MAX, |_| source)
}

fn valid_note_synth(control: &GooeyLiveControl, synth: u32) -> bool {
    synth < NOTE_SYNTH_MAX && control.active_sources[(SOURCE_NOTE_SYNTH_BASE + synth) as usize]
}

/// Replace a synth's loop at the next render boundary. Notes may overlap and
/// ring past the loop end; an empty loop is silence. Sounding notes finish at
/// their own end. Returns the command generation, or zero when rejected.
/// # Safety
/// Valid endpoint, one serialized control producer; `events` must reference
/// `event_count` readable events, or may be null when the count is zero.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_replace_loop(
    control: *mut GooeyLiveControl,
    synth: u32,
    events: *const GooeyNoteLoopEvent,
    event_count: u32,
    length_ticks: u32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !valid_note_synth(control, synth)
        || event_count > GOOEY_NOTE_LOOP_MAX_EVENTS
        || (event_count > 0 && events.is_null())
    {
        return 0;
    }
    let source = if event_count == 0 {
        &[][..]
    } else {
        slice::from_raw_parts(events, event_count as usize)
    };
    if source.iter().any(|event| event.note > 127) {
        return 0;
    }
    let events = source
        .iter()
        .map(|event| NoteLoopEvent {
            start_tick: event.start_tick,
            duration_ticks: event.duration_ticks,
            note: event.note as u8,
            velocity: event.velocity,
        })
        .collect();
    let Some(pattern) = NoteLoop::new(events, length_ticks) else {
        return 0;
    };
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    if !control.shared.reserve_note_loop() {
        return 0;
    }
    match control.shared.submit(LiveCommand::SynthLoop {
        generation,
        synth: synth as usize,
        pattern: Box::new(pattern),
    }) {
        Ok(()) => generation,
        Err(command) => {
            drop(command);
            control.shared.release_note_loop_credit();
            0
        }
    }
}

unsafe fn submit_synth_gesture(
    control: *mut GooeyLiveControl,
    synth: u32,
    gesture: SynthGesture,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !valid_note_synth(control, synth) {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SynthNote {
            generation,
            synth: synth as usize,
            gesture,
        })
        .map_or(0, |_| generation)
}

/// Play a live note on a synth, with or without the transport running.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_note_on(
    control: *mut GooeyLiveControl,
    synth: u32,
    note: u32,
    velocity: f32,
) -> u64 {
    if note > 127 || !velocity.is_finite() {
        return 0;
    }
    let gesture = SynthGesture::On {
        note: note as u8,
        velocity: velocity.clamp(0.0, 1.0),
    };
    submit_synth_gesture(control, synth, gesture)
}

/// Release a live note.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_note_off(
    control: *mut GooeyLiveControl,
    synth: u32,
    note: u32,
) -> u64 {
    if note > 127 {
        return 0;
    }
    submit_synth_gesture(control, synth, SynthGesture::Off { note: note as u8 })
}

/// Release every note a synth is holding, live or from its loop.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_release_all(
    control: *mut GooeyLiveControl,
    synth: u32,
) -> u64 {
    submit_synth_gesture(control, synth, SynthGesture::ReleaseAll)
}

/// Load a factory `POLY_PRESET_*` with parameter overrides as one change.
/// # Safety
/// Valid endpoint, one serialized control producer; `values` must reference
/// `value_count` readable values, or may be null when the count is zero.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_set_sound(
    control: *mut GooeyLiveControl,
    synth: u32,
    preset: u32,
    values: *const GooeyPolyParamValue,
    value_count: u32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !valid_note_synth(control, synth)
        || value_count > POLY_PARAM_COUNT
        || (value_count > 0 && values.is_null())
    {
        return 0;
    }
    let Some(mut config) = factory_poly_preset_config(preset) else {
        return 0;
    };
    if value_count > 0 {
        for value in slice::from_raw_parts(values, value_count as usize) {
            if !value.value.is_finite() || !config.set_param(value.param, value.value) {
                return 0;
            }
        }
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SynthConfig {
            generation,
            synth: synth as usize,
            config,
        })
        .map_or(0, |_| generation)
}

/// Set one normalized `POLY_PARAM_*` on a synth.
/// # Safety
/// Valid endpoint, one serialized control producer.
#[no_mangle]
pub unsafe extern "C" fn gooey_live_control_synth_set_param(
    control: *mut GooeyLiveControl,
    synth: u32,
    param: u32,
    value: f32,
) -> u64 {
    let Some(control) = control.as_mut() else {
        return 0;
    };
    control.shared.reap_retired();
    if !valid_note_synth(control, synth) || param >= POLY_PARAM_COUNT || !value.is_finite() {
        return 0;
    }
    let Some(generation) = live_generation(control) else {
        return 0;
    };
    control
        .shared
        .submit(LiveCommand::SynthParam {
            generation,
            synth: synth as usize,
            param,
            value: value.clamp(0.0, 1.0),
        })
        .map_or(0, |_| generation)
}
