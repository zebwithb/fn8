//! The reference exports of `docs/research/export-speed.md` (WP-X3): wall time, size and VMAF.
//!
//! Run: `scripts\low.cmd cargo run --release -p fn8-export --example export_speed -- [options]`
//!
//! Options:
//! - `--runs N`: exports of each case (default 3); the table gives the median.
//! - `--cases abcde`: the cases to run (default `abcde`).
//! - `--sources av1,h264`: the 2560x1440 sources of cases a to d (default both).
//! - `--vmaf`: VMAF (`vmaf_v0.6.1`) of the last export of each case against its reference.
//! - `--keep DIR`: keeps the last export of each case in `DIR` (for a later VMAF).
//!
//! The sources are synthetic (a camera pan over a detailed test picture, with moving parts),
//! made once in `scratch/export-speed/` with the FFmpeg of `%LOCALAPPDATA%\fn8-dev`:
//! 30 s 2560x1440 60 fps at 12.5 Mbps in AV1 and in H.264 (each with a tracks file), and 5 s
//! 1280x720 60 fps AV1 for Smooth. Delete the folder after the measurement.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fn8_export::{ExportJob, ExportMode, ExportResult, ExportSettings, ExportTarget, export};
use fn8_types::config::EncodeProfile;
use fn8_types::edit::{ClipEdits, Part, Speed, TextItem, TextSize};
use fn8_types::tracks::tracks_path;

const FFMPEG_DIR: &str = "ffmpeg-8.1.3-lgpl-shared-20261130";

fn tool(name: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set");
    PathBuf::from(base)
        .join("fn8-dev")
        .join(FFMPEG_DIR)
        .join("bin")
        .join(format!("{name}.exe"))
}

fn scratch() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/export-speed");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("start the FFmpeg tool");
    assert!(
        output.status.success(),
        "{command:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

/// A camera pan over a detailed 3840x2160 test picture (static fine noise, moving parts),
/// cropped to `width` x `height`.
fn picture(width: u32, height: u32, seconds: u32) -> String {
    let (w2, h2) = (width * 3 / 2, height * 3 / 2);
    format!(
        "testsrc2=s={w2}x{h2}:r=60:d={seconds},noise=alls=24:allf=u,\
         crop={width}:{height}:x='(iw-ow)/2+(iw-ow)/2*sin(t*0.9)':y='(ih-oh)/2+(ih-oh)/2*sin(t*0.6)'"
    )
}

/// Makes a source once: `codec` (`av1_nvenc` or `h264_nvenc`) at 12.5 Mbps, 1 s GOP, no
/// B-frames, AAC 128 kb/s, and a tracks file (Game, Discord, Mic) next to it.
fn source(name: &str, codec: &str, width: u32, height: u32, seconds: u32) -> PathBuf {
    let path = scratch().join(format!("{name}.mp4"));
    if !path.exists() {
        let tmp = scratch().join(format!("{name}.tmp.mp4"));
        let tone = "0.2*sin(2*PI*440*t)+0.1*sin(2*PI*1000*t)*lt(mod(t,1.7),0.3)";
        let mut command = Command::new(tool("ffmpeg"));
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(picture(width, height, seconds))
            .args(["-f", "lavfi", "-i"])
            .arg(format!(
                "aevalsrc=exprs='{tone}|{tone}':s=48000:d={seconds}"
            ))
            .args(["-c:v", codec, "-preset", "p5", "-tune", "hq", "-rc", "vbr"])
            .args(["-b:v", "12.5M", "-maxrate", "12.5M", "-bufsize", "12.5M"])
            .args([
                "-g",
                "60",
                "-bf",
                "0",
                "-forced-idr",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .args(["-color_primaries", "bt709", "-color_trc", "bt709"])
            .args(["-colorspace", "bt709", "-c:a", "aac", "-b:a", "128k"])
            .args(["-movflags", "+faststart"])
            .arg(&tmp);
        run(&mut command);
        std::fs::rename(&tmp, &path).unwrap();
    }
    let tracks = tracks_path(&path);
    if !tracks.exists() {
        let tmp = scratch().join(format!("{name}.tmp.m4a"));
        let stereo = |f: u32| {
            format!("aevalsrc=exprs='0.1*sin(2*PI*{f}*t)|0.1*sin(2*PI*{f}*t)':s=48000:d={seconds}")
        };
        run(Command::new(tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", &stereo(440)])
            .args(["-f", "lavfi", "-i", &stereo(1000)])
            .args(["-f", "lavfi", "-i"])
            .arg(format!(
                "aevalsrc=exprs='0.1*sin(2*PI*2500*t)':s=48000:d={seconds}"
            ))
            .args([
                "-map", "0", "-map", "1", "-map", "2", "-c:a", "aac", "-b:a", "96k",
            ])
            .args(["-metadata:s:a:0", "handler_name=Game"])
            .args(["-metadata:s:a:1", "handler_name=Discord"])
            .args(["-metadata:s:a:2", "handler_name=Mic"])
            .args(["-metadata", "fn8_gain_db=+0.00"])
            .args(["-movflags", "+faststart+use_metadata_tags", "-f", "mp4"])
            .arg(&tmp));
        std::fs::rename(&tmp, &tracks).unwrap();
    }
    path
}

fn fit(limit_bytes: u64) -> ExportTarget {
    ExportTarget::Fit {
        limit_bytes,
        max_height: None,
        max_fps: None,
    }
}

/// Case b: 2 cuts (8-12 s and 18-21 s removed), 12-18 s at 0.5x, the 9:16 crop at the
/// center and 2 text items.
fn edits_b() -> ClipEdits {
    let part = |start_ms, end_ms, removed, speed| Part {
        start_ms,
        end_ms,
        removed,
        speed,
    };
    let mut edits = ClipEdits {
        parts: vec![
            part(0, 8_000, false, Speed::Normal),
            part(8_000, 12_000, true, Speed::Normal),
            part(12_000, 18_000, false, Speed::Half),
            part(18_000, 21_000, true, Speed::Normal),
            part(21_000, 30_000, false, Speed::Normal),
        ],
        ..ClipEdits::new(30_000)
    };
    edits.crop_9x16 = Some(0.5);
    edits.texts.push(TextItem {
        start_ms: 2_000,
        end_ms: 6_000,
        text: "GG".into(),
        x: 0.5,
        y: 0.2,
        size: TextSize::L,
    });
    edits.texts.push(TextItem {
        start_ms: 22_000,
        end_ms: 27_000,
        text: "ACE".into(),
        x: 0.5,
        y: 0.8,
        size: TextSize::M,
    });
    edits
}

struct Case {
    name: String,
    job: ExportJob,
    /// The FFmpeg filters that make the VMAF reference from the source, before the scale to
    /// the output size. `None`: no VMAF for this case.
    reference: Option<String>,
}

fn cases(selected: &str, sources: &[(&str, PathBuf)]) -> Vec<Case> {
    let out = |name: &str| scratch().join(format!("out_{name}.mp4"));
    let mut cases = Vec::new();
    for (label, path) in sources {
        let job = |edits: ClipEdits, target, profile| ExportJob {
            source: path.clone(),
            out: PathBuf::new(),
            edits,
            target,
            mode: ExportMode::Reencode,
            profile,
            settings: ExportSettings::default(),
        };
        let mut add = |id: char, mut job: ExportJob, reference: Option<&str>| {
            if selected.contains(id) {
                let name = format!("{id}_{label}");
                job.out = out(&name);
                cases.push(Case {
                    name,
                    job,
                    reference: reference.map(str::to_string),
                });
            }
        };
        let whole = ClipEdits::new(30_000);
        add(
            'a',
            job(whole.clone(), fit(20_000_000), EncodeProfile::Fluid),
            Some("null"),
        );
        add(
            'b',
            job(edits_b(), fit(20_000_000), EncodeProfile::Fluid),
            None,
        );
        add(
            'c',
            job(whole.clone(), fit(50_000_000), EncodeProfile::Classic),
            Some("null"),
        );
        add(
            'd',
            job(whole, ExportTarget::Original, EncodeProfile::Fluid),
            Some("null"),
        );
    }
    if selected.contains('e') {
        let path = source("smooth_720p_5s_av1", "av1_nvenc", 1280, 720, 5);
        let mut edits = ClipEdits::new(5_000);
        edits.smooth = true;
        cases.push(Case {
            name: "e_smooth".into(),
            job: ExportJob {
                source: path,
                out: out("e_smooth"),
                edits,
                target: fit(20_000_000),
                mode: ExportMode::Reencode,
                profile: EncodeProfile::Fluid,
                settings: ExportSettings::default(),
            },
            reference: None,
        });
    }
    cases
}

/// VMAF of `dist` against `reference`: `filters` on the source, then a bicubic scale to the
/// size and frame rate of the export.
fn vmaf(dist: &Path, source: &Path, filters: &str, result: &ExportResult) -> f64 {
    let graph = format!(
        "[0:v]setpts=PTS-STARTPTS[d];[1:v]{filters},scale={}:{}:flags=bicubic,fps={},\
         setpts=PTS-STARTPTS[r];[d][r]libvmaf=n_threads=8",
        result.width, result.height, result.fps
    );
    let text = run(Command::new(tool("ffmpeg"))
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(dist)
        .arg("-i")
        .arg(source)
        .args(["-lavfi", &graph, "-f", "null", "-"]));
    text.lines()
        .find_map(|l| l.split("VMAF score: ").nth(1))
        .and_then(|v| v.trim().parse().ok())
        .expect("VMAF score in the FFmpeg output")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |key: &str| {
        args.iter()
            .position(|a| a == key)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let runs: usize = value("--runs").map_or(3, |v| v.parse().unwrap());
    let selected = value("--cases").unwrap_or_else(|| "abcde".into());
    let wanted = value("--sources").unwrap_or_else(|| "av1,h264".into());
    let with_vmaf = args.iter().any(|a| a == "--vmaf");
    let keep = value("--keep").map(PathBuf::from);
    let mut sources = Vec::new();
    if wanted.contains("av1") {
        sources.push((
            "av1",
            source("ref_1440p_30s_av1", "av1_nvenc", 2560, 1440, 30),
        ));
    }
    if wanted.contains("h264") {
        sources.push((
            "h264",
            source("ref_1440p_30s_h264", "h264_nvenc", 2560, 1440, 30),
        ));
    }
    println!("| case | median s | runs s | bytes | format | retries | held | VMAF |");
    println!("|---|---|---|---|---|---|---|---|");
    for case in cases(&selected, &sources) {
        let mut times = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let started = Instant::now();
            let result = export(&case.job, &|_| {}, &AtomicBool::new(false)).expect("export");
            times.push(started.elapsed().as_secs_f64());
            last = Some(result);
        }
        let result = last.expect("at least one run");
        let mut sorted = times.clone();
        sorted.sort_by(f64::total_cmp);
        let score = match (&case.reference, with_vmaf) {
            (Some(filters), true) => format!(
                "{:.2}",
                vmaf(&case.job.out, &case.job.source, filters, &result)
            ),
            _ => "-".into(),
        };
        println!(
            "| {} | {:.2} | {} | {} | {:?} {}x{}@{} {:.2} Mbps | {} | {} | {score} |",
            case.name,
            sorted[sorted.len() / 2],
            times
                .iter()
                .map(|t| format!("{t:.2}"))
                .collect::<Vec<_>>()
                .join(" "),
            result.bytes,
            result.codec,
            result.width,
            result.height,
            result.fps,
            f64::from(result.video_bitrate.unwrap_or(0)) / 1e6,
            result.retries,
            result.frames_held,
        );
        match &keep {
            Some(dir) => {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::rename(&case.job.out, dir.join(format!("{}.mp4", case.name))).unwrap();
            }
            None => std::fs::remove_file(&case.job.out).unwrap(),
        }
    }
}
