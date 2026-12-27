# Instrument tracks: several melodic parts and loops on separate buses

A host such as Tide lets a player add several synths and sample loops, each with its own mixer strip, effect rack and recorded lane. These calls add that without changing any existing behavior.

## Setup

Do this once, before rendering and before `gooey_engine_live_control_new`:

1. Add tracks with `gooey_engine_mixer_add_track`.
2. `gooey_engine_note_synth_register` returns a synth id, up to `NOTE_SYNTH_MAX` (4). Get its source with `gooey_engine_note_synth_get_source_id` and route that with `gooey_engine_mixer_route_source`.
3. `gooey_engine_mixer_route_loop_channel(engine, channel, track)` gives one loop channel (clip column) its own source. `gooey_engine_loop_channel_get_source_id` returns that source. Channels that are not routed this way stay in `SOURCE_LOOPMIXER`.
4. Attach a tape across up to eight tracks with `gooey_engine_track_tape_new_with_tracks`.

Unused parts cost little: a silent note synth skips its DSP.

## Playing

All of these use the serialized live-control endpoint and return a command generation, or zero when rejected.

| Call | Effect |
|---|---|
| `gooey_live_control_synth_replace_loop` | Swap the whole loop at the next buffer. 96 ticks per quarter note, up to 512 notes, overlaps allowed. Sounding notes finish at their own end. |
| `gooey_live_control_synth_note_on` / `_note_off` / `_release_all` | Live playing, with or without the transport |
| `gooey_live_control_synth_set_sound` | Factory `POLY_PRESET_*` plus overrides, applied as one change |
| `gooey_live_control_synth_set_param` | One normalized `POLY_PARAM_*` |

Live and loop notes are owned separately: ending one never cuts the other, even at the same pitch. A live note lasts at least 15 ms, so a tap inside one buffer is heard. When all six voices are busy, a fading one is reused before a held one.

Unloading a sounding clip takes effect on the next bar. If the transport stops first, the unload completes at the next start.

The loop phase is the shared transport beat modulo the loop length, so loops of different lengths stay aligned to beat zero. Swing does not affect note loops.

`gooey_live_control_set_source_trim` works on these sources and sits before the tape, so a host can use it for mutes that belong to the recorded performance. Track mute and gain sit after the tape.

## Validation

`cargo test --no-default-features --features ios --test instrument_tracks`
