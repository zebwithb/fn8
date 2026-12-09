//! Runs `Balance` (WP-A8) on the tracks of one tracks file and prints the report as 1 JSON
//! line. With `--out <file.wav>` it also writes the mix (32-bit float WAV, 2 channels).
//!
//! ```text
//! cargo run -p fn8-media --example balance_file -- <clip name>.tracks.m4a [--out <file.wav>]
//! ```
//!
//! Each track starts at its time in the file (an edit list moves a track that starts late).
//! The window ends at the end of the longest track. The tool reads the file only.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fn8_media::{BalanceReport, BalanceRule, SourcePcm, balance, decode_track, read_tracks};
use fn8_types::Ticks;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut input, mut out) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = args.next().map(PathBuf::from),
            _ if input.is_none() => input = Some(PathBuf::from(arg)),
            _ => {
                eprintln!("usage: balance_file <tracks file> [--out <file.wav>]");
                return ExitCode::from(2);
            }
        }
    }
    let Some(input) = input else {
        eprintln!("usage: balance_file <tracks file> [--out <file.wav>]");
        return ExitCode::from(2);
    };
    match run(&input, out.as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("balance_file: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(input: &Path, out: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    let file = read_tracks(input)?;
    let decoded = file
        .tracks
        .iter()
        .map(|t| decode_track(input, t.id))
        .collect::<Result<Vec<_>, _>>()?;
    let Some(sample_rate) = decoded.first().map(|t| t.sample_rate) else {
        return Err("the file has no track".into());
    };
    let frames = decoded
        .iter()
        .map(|t| {
            let start =
                i128::from(t.start.0) * i128::from(t.sample_rate) / i128::from(Ticks::PER_SECOND);
            start as usize + t.samples.len() / usize::from(t.info.channels.max(1))
        })
        .max()
        .unwrap_or(0);
    let sources: Vec<SourcePcm<'_>> = decoded
        .iter()
        .map(|t| SourcePcm::from_decoded(t, Ticks::ZERO))
        .collect();
    let balanced = balance(&sources, sample_rate, frames, &BalanceRule::default())?;
    let name = input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    println!("{}", json(&name, &balanced.report));
    if let Some(out) = out {
        write_wav(out, &balanced.mix, sample_rate)?;
    }
    Ok(())
}

/// A JSON number, or `null` for `None`.
fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "null".to_string(), |v| format!("{v}"))
}

/// The JSON string of `text`.
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The report in the form of the reference: the sources by title, then the mix.
fn json(file: &str, r: &BalanceReport) -> String {
    let sources: Vec<String> = r
        .sources
        .iter()
        .map(|s| {
            format!(
                "{}: {{\"lufs\": {}, \"floor\": {}, \"seconds\": {}, \"real\": {}, \"gain\": {}}}",
                string(s.id.title()),
                number(s.lufs),
                s.floor_db,
                s.seconds,
                s.real,
                s.gain_db
            )
        })
        .collect();
    let shares: Vec<String> = r
        .mix
        .shares
        .iter()
        .map(|s| format!("{{\"share\": {}, \"complete\": {}}}", s.share, s.complete))
        .collect();
    format!(
        "{{\"file\": {}, \"sources\": {{{}}}, \"mix\": {{\"before\": {}, \"gain\": {}, \"steps\": {}, \"shares\": [{}], \"lufs\": {}, \"peak\": {}}}}}",
        string(file),
        sources.join(", "),
        number(r.mix.sum_lufs),
        r.mix.gain_db,
        r.mix.steps,
        shares.join(", "),
        number(r.mix.lufs),
        number(r.mix.peak_dbfs)
    )
}

/// Writes `samples` (2 channels) as a 32-bit float WAV file.
fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) -> std::io::Result<()> {
    let data = u32::try_from(samples.len() * 4).unwrap_or(u32::MAX);
    let mut w = BufWriter::new(File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&3u16.to_le_bytes())?; // IEEE float
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&(sample_rate * 8).to_le_bytes())?;
    w.write_all(&8u16.to_le_bytes())?;
    w.write_all(&32u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())?;
    for s in samples {
        w.write_all(&s.to_le_bytes())?;
    }
    w.flush()
}
