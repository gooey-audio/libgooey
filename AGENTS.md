# libgooey — Architecture Guide

Real-time audio synthesis engine in Rust. Drum synthesizers, sequencing, LFO modulation, and effects processing. Targets native desktop (CPAL) and iOS (C FFI).

## Module Map

```
src/
├── engine/              # Central coordinator: tick loop, instrument/effect ownership
│   ├── mod.rs           # Engine struct, Instrument + Effect + Modulatable traits
│   ├── engine_output.rs # CPAL audio thread integration (native only)
│   └── lfo.rs           # LFO: BPM-synced or Hz-based sine modulator
│
├── sequencer/           # 16-step sequencer with sample-accurate timing
│   └── sequencer.rs     # Step triggers, parameter blending via PresetBlender
│
├── instruments/         # Drum synthesizers (all implement Instrument + Modulatable)
│   ├── kick.rs          # Pitch-swept FM + noise + resonators
│   ├── snare.rs         # Noise + pitched oscillators + resonators
│   ├── hihat2.rs        # Metallic oscillators + click (closed/open modes)
│   ├── tom2.rs          # Pitched percussion with frequency/decay control
│   ├── note_synth.rs    # Registerable poly synth with its own transport-locked note loop
│   └── fm_snap.rs       # FM phase modulator utility
│
├── gen/                 # Signal generators
│   ├── oscillator.rs    # Wavetable oscillator (sine, tri, square, saw)
│   ├── morph_osc.rs     # Blends between waveforms
│   ├── click_osc.rs     # Transient click/pop generator
│   ├── pink_noise.rs    # 1/f noise
│   └── waveform.rs      # Waveform lookup tables
│
├── filters/             # DSP filters
│   ├── state_variable.rs / state_variable_tpt.rs
│   ├── resonant_lowpass.rs / resonant_highpass.rs
│   ├── biquad_bandpass.rs / biquad_highpass.rs
│   └── membrane_resonator.rs
│
├── effects/             # Audio effects (all implement Effect)
│   ├── compressor.rs    # Tube compressor
│   ├── delay.rs         # Delay with feedback
│   ├── saturation.rs    # Tube saturation / waveshaping
│   ├── lowpass_filter.rs
│   ├── waveshaper.rs
│   └── limiter.rs       # Brick-wall limiter
│
├── automation/          # Macros (one 0-1 control → many params) + motions (one-shot macro automation) + macro LFOs
│   ├── macros.rs        # ParamTarget, MacroMapping/Definition, render-owned MacroBank
│   ├── motion.rs        # MotionDefinition, curves/end modes/quantize, MotionRunner pool
│   ├── lfo.rs           # Per-macro tempo-synced LFO (sine/tri/saw/square), MacroLfoRunner
│   └── control.rs       # Host→render command queue + published values (C ABI in ffi.rs)
│
├── utils/
│   ├── smoother.rs      # SmoothedParam: bounded param with ~15ms exponential smoothing
│   └── blendable.rs     # PresetBlender: cross-fade between parameter sets
│
├── envelope.rs          # ADSR envelope with curve shaping
├── metronome.rs         # Optional transport-locked monitor click (post-limiter by default)
├── dsl.rs               # Line-based DSL for declarative instrument setup
├── track_tape.rs        # Bounded configurable-bus dry capture/replay for C hosts
├── ffi.rs               # C FFI bindings for iOS/Swift integration
└── visualization.rs     # Waveform display (feature-gated)
```

## Core Traits

- **`Instrument`** (`Send`): `trigger()`, `tick(time) -> f32`, `is_active()`, optional `as_modulatable()`
- **`Effect`** (`Send`): `process(input: f32) -> f32`
- **`Modulatable`**: `modulatable_parameters() -> Vec<&str>`, `apply_modulation(param, value)`

## Signal Flow (per sample)

```
Sequencer ──trigger──▶ Instruments ──tick──▶ Sum ──▶ Master Gain ──▶ Effects Chain ──▶ Limiter ──▶ (+) ──▶ Output
     ▲                      ▲                                                                      ▲
     │                      │                                                                      │
  BPM clock            LFO modulation                                          Metronome (monitor click, off by default)
```

The metronome taps in *after* the limiter deliberately: it is a monitoring aid,
so enabling it must not alter the material being auditioned, and it is bypassed
entirely during offline bounce.

The C ABI also exposes an opt-in final-output stage. When enabled, the live
metronome is summed after tonal effects, then smoothed final gain is applied,
and the existing optional limiter runs last. This alternate topology is off by
default so the signal flow above remains the backward-compatible behavior.

For UI waveforms, `gooey_engine_read_output_scope` returns a lock-free
min/max envelope of the post-limiter output (`src/output_scope.rs`):
`OUTPUT_SCOPE_POINT_COUNT` (1024) bins covering about one second, captured on
the render thread next to the final-output peak telemetry. Offline bounce does
not feed it.

## Key Patterns

- **Config / Params split**: `Config` structs hold static presets (with named constructors like `punchy()`). `Params` structs hold runtime `SmoothedParam` instances for real-time control.
- **0–1 normalization**: Legacy indexed parameters use normalized 0–1 ranges and instruments denormalize internally. Explicitly named dB-native C APIs are additive exceptions for controls that require exact engineering units.
- **Precision**: Audio samples are `f32`. Time accumulation uses `f64` to prevent drift.
- **Thread safety**: `Engine` wrapped in `Arc<Mutex<>>` for audio thread. Trigger queue decouples main/audio threads.
- **Click prevention**: `SmoothedParam` (~15ms smoothing) used on all real-time parameter changes.

## Planning Conventions

- Store execution plans in `./plans/` (the repo-root `plans/` directory). Plans are committed so they can be referenced, continued, and pulled up across PRs.
- Use dash-separated lowercase filenames for plans, for example `granulator-original-design-gap-plan.md`.
- When writing an ExecPlan, follow `.agent/PLANS.md` and keep the plan self-contained.

## Feature Flags

| Feature | Description |
|---------|-------------|
| `native` | Desktop audio via CPAL (default) |
| `ios` | iOS target — engine only, no audio output |
| `crossterm` | Terminal UI for examples |
| `visualization` | Waveform display (glfw, gl, rustfft) |
| `midi` | MIDI input support (midir) |

## Mobile studio tape

The additive tape endpoint captures one to four pre-strip stereo buses and substitutes dry PCM on replay. See `docs/track-tape.md` and `plans/mobile-track-tape.md`. Workers own storage; render owns alignment and state acknowledgements. Prepared voice/rack DSP retires on control. Queued runtime transport edits apply directly on render without entering the legacy mutex-backed host mixer queue.
