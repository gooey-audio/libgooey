//! `gooey` command-line tool.
//!
//!   cargo run --release --no-default-features --features cli -- render in.mid out.wav
//!
//! `render` plays a Standard MIDI File through the engine's synths and writes
//! a stereo WAV. `tracks` shows what a file contains and which instrument each
//! track would get. `voices` lists the instruments and presets.
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use gooey::midi_render::{
    render_song, write_stereo_wav, BassPreset, MidiSong, PolyPreset, RenderOptions, VoiceKind,
};

#[derive(Parser)]
#[command(name = "gooey", about = "Offline tools for the gooey audio engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a MIDI file to a stereo WAV through the engine's synths
    Render(RenderArgs),
    /// List a MIDI file's tracks and the instrument each would be rendered with
    Tracks {
        /// MIDI file to inspect
        input: PathBuf,
        #[command(flatten)]
        instruments: InstrumentArgs,
    },
    /// List the available instruments and presets
    Voices,
}

/// Instrument selection, shared by `render` and `tracks`.
#[derive(Args)]
struct InstrumentArgs {
    /// Instrument for matching tracks, e.g. `chords=poly:pad`, `ch2=bass:sub`,
    /// `melody=mute`. TRACK is a track-name substring or `ch<N>` for a MIDI
    /// channel. Repeatable; the first match wins.
    #[arg(long = "voice", value_name = "TRACK=VOICE", value_parser = parse_voice_rule)]
    voices: Vec<(String, VoiceKind)>,

    /// Instrument for tracks no --voice matches, instead of choosing by track
    /// name (bass -> bass, melody/lead -> mono:pluck, pad/string -> poly:pad,
    /// otherwise poly:keys)
    #[arg(long, value_name = "VOICE", value_parser = VoiceKind::parse)]
    default_voice: Option<VoiceKind>,
}

#[derive(Args)]
struct RenderArgs {
    /// MIDI file to render
    input: PathBuf,
    /// WAV file to write
    output: PathBuf,

    #[command(flatten)]
    instruments: InstrumentArgs,

    /// Linear gain for matching tracks, e.g. `bass=0.7`. Repeatable.
    #[arg(long = "gain", value_name = "TRACK=GAIN", value_parser = parse_gain_rule)]
    gains: Vec<(String, f32)>,

    /// Times to play the file, each pass padded to a whole bar
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    loops: u32,

    /// Seconds rendered after the last note so tails ring out
    #[arg(long, default_value_t = 1.5)]
    tail: f64,

    /// Plate reverb wet mix, 0-1 (0 turns it off)
    #[arg(long, default_value_t = 0.12)]
    reverb: f32,

    /// Output sample rate in Hz
    #[arg(long, default_value_t = 44_100, value_parser = clap::value_parser!(u32).range(8_000..=192_000))]
    sample_rate: u32,

    /// Output bit depth
    #[arg(long, default_value_t = 16, value_parser = parse_bit_depth)]
    bit_depth: u16,
}

fn parse_bit_depth(text: &str) -> Result<u16, String> {
    match text {
        "16" => Ok(16),
        "24" => Ok(24),
        _ => Err("use 16 or 24".into()),
    }
}

fn split_rule(text: &str) -> Result<(&str, &str), String> {
    match text.split_once('=') {
        Some((track, value)) if !track.is_empty() && !value.is_empty() => Ok((track, value)),
        _ => Err(format!("expected TRACK=VALUE, got '{text}'")),
    }
}

fn parse_voice_rule(text: &str) -> Result<(String, VoiceKind), String> {
    let (track, voice) = split_rule(text)?;
    Ok((track.to_string(), VoiceKind::parse(voice)?))
}

fn parse_gain_rule(text: &str) -> Result<(String, f32), String> {
    let (track, gain) = split_rule(text)?;
    match gain.parse::<f32>() {
        Ok(gain) if gain.is_finite() && gain >= 0.0 => Ok((track.to_string(), gain)),
        _ => Err(format!("'{gain}' is not a gain (a number, 0 or more)")),
    }
}

fn describe(voice: VoiceKind) -> String {
    let preset = |name: String| name.to_lowercase();
    match voice {
        VoiceKind::Poly(p) => format!("poly:{}", preset(format!("{p:?}"))),
        VoiceKind::Mono(p) => format!("mono:{}", preset(format!("{p:?}"))),
        VoiceKind::Bass(p) => format!("bass:{}", preset(format!("{p:?}"))),
        VoiceKind::Mute => "mute".into(),
    }
}

fn print_tracks(song: &MidiSong, options: &RenderOptions) {
    println!("{:<20} {:>4} {:>6}  voice", "track", "ch", "notes");
    for track in &song.tracks {
        println!(
            "{:<20} {:>4} {:>6}  {}",
            track.name,
            track.channel + 1,
            track.notes.len(),
            describe(options.voice_for(track))
        );
    }
}

fn instrument_options(args: InstrumentArgs) -> RenderOptions {
    RenderOptions {
        voices: args.voices,
        default_voice: args.default_voice,
        ..RenderOptions::default()
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Render(args) => {
            let options = RenderOptions {
                sample_rate: args.sample_rate as f32,
                loops: args.loops as usize,
                tail_secs: args.tail,
                reverb_mix: args.reverb,
                gains: args.gains,
                ..instrument_options(args.instruments)
            };
            let song = MidiSong::load(&args.input)?;
            print_tracks(&song, &options);
            if song
                .tracks
                .iter()
                .all(|t| options.voice_for(t) == VoiceKind::Mute)
            {
                return Err(
                    "nothing to render: every track is muted or the file has no notes".into(),
                );
            }
            let frames = render_song(&song, &options);
            write_stereo_wav(&args.output, &frames, options.sample_rate, args.bit_depth)?;
            println!(
                "{} ({:.1}s)",
                args.output.display(),
                frames.len() as f32 / options.sample_rate
            );
        }
        Command::Tracks { input, instruments } => {
            print_tracks(&MidiSong::load(&input)?, &instrument_options(instruments));
        }
        Command::Voices => {
            println!(
                "poly:<preset>  polyphonic synth   {}",
                PolyPreset::NAMES.join(", ")
            );
            println!(
                "mono:<preset>  monophonic synth   {}",
                PolyPreset::NAMES.join(", ")
            );
            println!(
                "bass:<preset>  bass synth         {}",
                BassPreset::NAMES.join(", ")
            );
            println!("mute           track is not rendered");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
