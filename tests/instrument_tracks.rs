//! Several synths and loop channels on their own buses, through the C ABI.
use gooey::ffi::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;
use std::ptr;

const RATE: f32 = 48_000.0;

thread_local!(static COUNTING: Cell<Option<usize>> = const { Cell::new(None) });
struct CountingAllocator;
fn count() {
    let _ = COUNTING.try_with(|c| c.set(c.get().map(|n| n + 1)));
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        System.dealloc(ptr, layout)
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

unsafe fn render(e: *mut GooeyEngine, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    gooey_engine_render(e, out.as_mut_ptr(), frames as u32);
    out
}

struct Rig {
    engine: *mut GooeyEngine,
    control: *mut GooeyLiveControl,
    tape: *mut GooeyTrackTape,
}

/// Default four tracks plus two synths (4, 5) and two loop channels (6, 7).
unsafe fn rig() -> Rig {
    let engine = gooey_engine_new(RATE);
    for index in 0..4 {
        let name = CString::new(format!("Part {index}")).unwrap();
        assert_eq!(
            gooey_engine_mixer_add_track(engine, name.as_ptr()),
            4 + index
        );
    }
    for id in 0..2 {
        assert_eq!(gooey_engine_note_synth_register(engine), id);
        let source = gooey_engine_note_synth_get_source_id(engine, id as u32);
        assert_eq!(source, SOURCE_NOTE_SYNTH_BASE + id as u32);
        assert!(gooey_engine_mixer_route_source(
            engine,
            source,
            4 + id as u32
        ));
        assert!(gooey_engine_mixer_route_loop_channel(
            engine,
            id as u32,
            6 + id as u32
        ));
    }
    assert_eq!(
        gooey_engine_loop_channel_get_source_id(engine, 1),
        SOURCE_LOOP_CHANNEL_BASE + 1
    );
    assert_eq!(gooey_engine_loop_channel_get_source_id(engine, 2), u32::MAX);
    let tracks: Vec<u32> = (0..8).collect();
    let tape = gooey_engine_track_tape_new_with_tracks(engine, tracks.as_ptr(), 8);
    assert!(!tape.is_null());
    assert_eq!(gooey_track_tape_get_channel_count(tape), 16);
    let control = gooey_engine_live_control_new(engine);
    assert!(!control.is_null());
    Rig {
        engine,
        control,
        tape,
    }
}
unsafe fn free(rig: Rig) {
    gooey_live_control_free(rig.control);
    gooey_engine_free(rig.engine);
    gooey_track_tape_free(rig.tape);
}

fn note(start_tick: u32, note: u32) -> GooeyNoteLoopEvent {
    GooeyNoteLoopEvent {
        start_tick,
        duration_ticks: 48,
        note,
        velocity: 0.9,
    }
}

/// Peak of each of the eight lanes over a capture started at beat zero.
unsafe fn capture(rig: &Rig, frames: usize) -> [f32; 8] {
    gooey_live_control_edit(rig.control, 24, 0, 0, 0, 0.0, 0.0);
    gooey_track_tape_command(rig.tape, 1, 0.0, 0);
    render(rig.engine, frames);
    gooey_track_tape_command(rig.tape, 2, 0.0, 0);
    render(rig.engine, 64);
    let mut pcm = vec![0.0; frames * 16];
    assert_eq!(
        gooey_track_tape_drain(rig.tape, pcm.as_mut_ptr(), frames as u32),
        frames as u32
    );
    let mut peaks = [0.0_f32; 8];
    for frame in pcm.chunks_exact(16) {
        for lane in 0..8 {
            peaks[lane] = peaks[lane].max(frame[lane * 2].abs());
        }
    }
    peaks
}

#[test]
fn synths_and_loop_channels_land_on_their_own_lanes() {
    unsafe {
        let rig = rig();
        let loop_notes = [note(0, 60), note(0, 64), note(96, 67)];
        assert!(
            gooey_live_control_synth_replace_loop(rig.control, 1, loop_notes.as_ptr(), 3, 384) > 0
        );
        let tone: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        gooey_engine_clip_set_phase_aligned_launches(rig.engine, true);
        assert!(gooey_engine_clip_load_and_launch(
            rig.engine,
            1,
            0,
            tone.as_ptr(),
            96_000,
            1,
            RATE,
            120.0
        ));
        render(rig.engine, 512); // The stopped launch must land before the start.
        let peaks = capture(&rig, 24_000);
        for silent in [0, 1, 2, 3, 4, 6] {
            assert_eq!(peaks[silent], 0.0, "lane {silent}");
        }
        assert!(peaks[5] > 0.001);
        assert!(peaks[7] > 0.01);
        free(rig);
    }
}

#[test]
fn source_trim_is_recorded_and_live_notes_need_no_transport() {
    unsafe {
        let rig = rig();
        let loop_notes = [note(0, 60)];
        gooey_live_control_synth_replace_loop(rig.control, 0, loop_notes.as_ptr(), 1, 96);
        gooey_live_control_set_source_trim(rig.control, SOURCE_NOTE_SYNTH_BASE, 0.0);
        render(rig.engine, 24_000);
        let peaks = capture(&rig, 24_000);
        assert!(peaks[4] < 1e-4);
        gooey_live_control_edit(rig.control, 25, 0, 0, 0, 0.0, 0.0);
        assert!(gooey_live_control_synth_note_on(rig.control, 1, 60, 1.0) > 0);
        assert!(render(rig.engine, 4_800).iter().any(|x| x.abs() > 0.001));
        gooey_live_control_synth_note_off(rig.control, 1, 60);
        for _ in 0..20 {
            render(rig.engine, 48_000);
        }
        assert!(render(rig.engine, 64).iter().all(|x| x.abs() < 1e-4));
        free(rig);
    }
}

#[test]
fn invalid_requests_are_rejected() {
    unsafe {
        let rig = rig();
        let bad = [note(384, 60)];
        let good = [note(0, 60)];
        let c = rig.control;
        assert_eq!(
            gooey_live_control_synth_replace_loop(c, 0, bad.as_ptr(), 1, 384),
            0
        );
        assert_eq!(
            gooey_live_control_synth_replace_loop(c, 2, good.as_ptr(), 1, 384),
            0
        );
        assert_eq!(
            gooey_live_control_synth_replace_loop(c, 0, ptr::null(), 1, 384),
            0
        );
        assert!(gooey_live_control_synth_replace_loop(c, 0, ptr::null(), 0, 384) > 0);
        assert_eq!(gooey_live_control_synth_note_on(c, 0, 128, 1.0), 0);
        assert_eq!(gooey_live_control_synth_note_on(c, 0, 60, f32::NAN), 0);
        assert_eq!(gooey_live_control_synth_set_param(c, 0, 99, 0.5), 0);
        assert_eq!(
            gooey_live_control_synth_set_sound(c, 0, 9, ptr::null(), 0),
            0
        );
        // Layout is fixed once live control is attached.
        assert_eq!(gooey_engine_note_synth_register(rig.engine), -1);
        assert!(!gooey_engine_mixer_route_loop_channel(rig.engine, 2, 0));
        free(rig);
    }
}

#[test]
fn swapping_loops_never_allocates_or_frees_in_render() {
    unsafe {
        let rig = rig();
        gooey_live_control_edit(rig.control, 24, 0, 0, 0, 0.0, 0.0);
        let mut out = vec![0.0; 1024];
        gooey_engine_render(rig.engine, out.as_mut_ptr(), 512);
        let volume = GooeyPolyParamValue {
            param: 29,
            value: 0.5,
        };
        for pass in 0..200_u32 {
            let events = [note(pass % 96, 48 + pass % 24), note(100, 60)];
            assert!(
                gooey_live_control_synth_replace_loop(rig.control, 0, events.as_ptr(), 2, 192) > 0
            );
            assert!(gooey_live_control_synth_set_sound(rig.control, 0, pass % 5, &volume, 1) > 0);
            COUNTING.with(|c| c.set(Some(0)));
            gooey_engine_render(rig.engine, out.as_mut_ptr(), 512);
            let touched = COUNTING.with(|c| c.replace(None));
            assert_eq!(touched, Some(0), "pass {pass}");
        }
        free(rig);
    }
}

#[test]
fn starting_one_bar_early_gives_a_count_in_that_ends_on_a_loop_boundary() {
    unsafe {
        let rig = rig();
        // Two-bar loops whose only sound is their first beat.
        let first = [note(0, 60)];
        gooey_live_control_synth_replace_loop(rig.control, 0, first.as_ptr(), 1, 768);
        gooey_live_control_edit(rig.control, 6, 0, 0, 0, 1.0, 1.0);
        gooey_live_control_edit(rig.control, 24, 0, 0, 0, 28.0, 0.0);
        gooey_track_tape_command(rig.tape, 1, 32.0, 0);
        let bar = 96_000;
        render(rig.engine, bar - 512);
        assert_eq!(gooey_track_tape_get_frames(rig.tape), 0);
        assert!((gooey_engine_transport_get_beat_position(rig.engine) - 31.98).abs() < 0.03);
        render(rig.engine, 512 + 4_800);
        assert!(gooey_track_tape_get_frames(rig.tape).abs_diff(4_800) <= 2);
        let mut pcm = vec![0.0; 4_096 * 16];
        gooey_track_tape_drain(rig.tape, pcm.as_mut_ptr(), 4_096);
        // Both the drum and the synth strike right at the start of the take.
        for channel in [0, 8] {
            let peak = pcm
                .chunks_exact(16)
                .take(2_400)
                .fold(0.0_f32, |p, f| p.max(f[channel].abs()));
            assert!(peak > 0.001, "channel {channel}");
        }
        free(rig);
    }
}
