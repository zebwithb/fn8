//! Parity of the Rust rule of Overwatch 2 with the Python rule of round 3
//! (`rules_ow3.frozen.py`, sha256 `f582315e`) on private data (WP-AC19, tests 18 and 19). The
//! data is not in the repository: the folder in the environment variable
//! `FN8_OVERWATCH_PRIVATE` holds
//!
//! - `gray_opencv.bin`: `cv2.cvtColor(COLOR_BGR2GRAY)` of each colour, index `b << 16 | g << 8
//!   | r`;
//! - `state/<clip>.json`: the numbers that `Detector.update` reads for each sample (4 each
//!   second: the death boxes, the line numbers, the step share, the stored level), and the
//!   events and the stopped signs of the reference with 4 samples each second (`4_0`) and with
//!   2 samples each second in the 2 phases (`2_0`, `2_1`), each time in quarter seconds on the
//!   clock of its session; `state/sessions.json`: the clips of one session in their order;
//! - `pictures/<clip>.notice` and `pictures/<clip>.band`: the 2 part pictures of each sample of
//!   the clips under test (BGR, 422x198 and 540x49, one sample after the other). The test of
//!   the picture part writes the Rust events of each such clip to `rust/<clip>.json`.
//!
//! The tests print counts and numbers only. Run:
//! `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored private_overwatch`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use fn8_types::Ticks;
use serde_json::{Value, json};

use super::band::gray;
use super::evidence::{OverwatchTotals, StopKind};
use super::line::{LineNumbers, line_level};
use super::notice::DeathBox;
use super::state::{Event, Numbers, State, Stop};
use super::{OverwatchDetector, OverwatchRule};
use crate::FeedPicture;

fn folder() -> PathBuf {
    PathBuf::from(
        std::env::var("FN8_OVERWATCH_PRIVATE")
            .expect("set FN8_OVERWATCH_PRIVATE to the folder of the private data"),
    )
}

/// A time in quarter seconds.
fn ticks(quarters: i64) -> Ticks {
    Ticks(quarters * Ticks::PER_SECOND / 4)
}

fn quarters(t: Ticks) -> i64 {
    assert_eq!(t.0 % (Ticks::PER_SECOND / 4), 0, "{t:?}");
    t.0 / (Ticks::PER_SECOND / 4)
}

fn milli_of(v: &Value) -> u16 {
    (v.as_f64().expect("a share") * 1000.0).round() as u16
}

fn int(v: &Value) -> i64 {
    v.as_i64().expect("an integer")
}

/// The numbers of one stored sample.
struct Stored {
    q: i64,
    boxes: Vec<DeathBox>,
    line: Option<LineNumbers>,
    step: u16,
    row: u32,
    level: u8,
}

fn stored(sample: &Value) -> Stored {
    let boxes = sample["boxes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| DeathBox {
            top: int(&b["top"]) as u32,
            bottom: int(&b["bottom"]) as u32,
            left: int(&b["left"]) as u32,
            right: int(&b["right"]) as u32,
            width: int(&b["width"]) as u32,
            cover: milli_of(&b["cover"]),
            text: milli_of(&b["text"]),
            groups: int(&b["groups"]) as u32,
        })
        .collect();
    let lq = &sample["lq"];
    let line = (!lq.is_null()).then(|| LineNumbers {
        width: int(&lq["w"]) as u32,
        left: int(&lq["xl"]) as i32,
        right: int(&lq["xr"]) as i32,
        top: int(&lq["top"]) as i32,
        bottom: int(&lq["bot"]) as i32,
        tall: int(&lq["tall"]) as u32,
        fill: milli_of(&lq["fill"]),
        star: int(&lq["star"]) as u32,
        tip: int(&lq["tip"]) as u32,
        stars_width: int(&lq["sw"]) as u32,
        side: int(&lq["left"]) as u32,
        light: milli_of(&lq["light"]),
        flat: milli_of(&lq["flat"]),
    });
    Stored {
        q: int(&sample["q"]),
        boxes,
        line,
        step: milli_of(&sample["step"]),
        row: int(&sample["row"]) as u32,
        level: int(&sample["line"]) as u8,
    }
}

fn load(path: PathBuf) -> Value {
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).expect("json")
}

/// The clips of each session in their order: the sessions of `sessions.json`, and each other
/// clip alone.
fn sessions(clips: &[String]) -> Vec<Vec<String>> {
    let many = load(folder().join("state").join("sessions.json"));
    let mut out: Vec<Vec<String>> = many
        .as_object()
        .unwrap()
        .values()
        .map(|s| {
            s["clips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect()
        })
        .collect();
    for clip in clips {
        if !out.iter().any(|s| s.contains(clip)) {
            out.push(vec![clip.clone()]);
        }
    }
    out.sort();
    out
}

fn state_clips() -> Vec<String> {
    let mut clips: Vec<String> = std::fs::read_dir(folder().join("state"))
        .expect("the state folder")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            let clip = name.strip_suffix(".json")?;
            (clip != "sessions").then(|| clip.to_owned())
        })
        .collect();
    clips.sort();
    clips
}

/// An event or a stopped sign as the reference writes it: (kind, first, sample, level), times in
/// quarter seconds on the clock of the session.
type Row = (String, i64, i64, i64);

fn rows(value: &Value) -> Vec<Row> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r[0].as_str().unwrap().to_owned(),
                int(&r[1]),
                int(&r[2]),
                int(&r[3]),
            )
        })
        .collect()
}

fn event_row(event: &Event, at: Ticks) -> Row {
    match *event {
        Event::Multi {
            first, at, level, ..
        } => ("M".into(), quarters(first), quarters(at), i64::from(level)),
        Event::Death { first, .. } => ("D".into(), quarters(first), quarters(at), 0),
    }
}

fn stop_row(stop: &Stop) -> Row {
    let what = match stop.kind {
        StopKind::MultiKillInView => "M in a view",
        StopKind::MultiKillTooLate => "M too late",
        StopKind::DeathInView => "D in a view",
    };
    (
        what.into(),
        quarters(stop.first),
        quarters(stop.at),
        i64::from(stop.level),
    )
}

#[test]
#[ignore = "private data: FN8_OVERWATCH_PRIVATE"]
fn private_overwatch_gray_is_bit_exact_with_opencv() {
    let opencv = std::fs::read(folder().join("gray_opencv.bin")).expect("gray_opencv.bin");
    assert_eq!(opencv.len(), 1 << 24);
    let differ = opencv
        .iter()
        .enumerate()
        .filter(|&(i, &want)| gray((i >> 16) as u8, (i >> 8) as u8, i as u8) != want)
        .count();
    println!("Gray: {differ} of {} colours differ from OpenCV", 1 << 24);
    assert_eq!(differ, 0);
}

/// Test 18: the state part on the stored numbers of each sample gives the events and the
/// stopped signs of the reference, with 4 samples each second and with 2 samples each second
/// in the 2 phases; the clips of a session run in their order with one state.
#[test]
#[ignore = "private data: FN8_OVERWATCH_PRIVATE"]
fn private_overwatch_state_part_gives_the_events_of_the_reference() {
    let rule = OverwatchRule::default();
    let clips = state_clips();
    let data: BTreeMap<String, Value> = clips
        .iter()
        .map(|c| {
            (
                c.clone(),
                load(folder().join("state").join(format!("{c}.json"))),
            )
        })
        .collect();
    let (mut samples, mut level_differ, mut runs) = (0usize, 0usize, 0usize);
    let (mut events, mut event_differ, mut stopped, mut stop_differ) = (0usize, 0, 0usize, 0);
    for clip in &clips {
        for s in data[clip]["samples"].as_array().unwrap() {
            let s = stored(s);
            samples += 1;
            level_differ += usize::from(line_level(&rule, s.line.as_ref()) != s.level);
        }
    }
    for session in sessions(&clips) {
        for (key, step, phase) in [("4_0", 1, 0), ("2_0", 2, 0), ("2_1", 2, 1)] {
            let mut state = State::default();
            let mut totals = OverwatchTotals::default();
            for clip in &session {
                let run = &data[clip]["runs"][key];
                let offset = int(&run["offset"]);
                let (mut got, mut stops) = (Vec::new(), Vec::new());
                let mut count = 0;
                for s in data[clip]["samples"].as_array().unwrap() {
                    let s = stored(s);
                    if s.q.rem_euclid(step) != phase {
                        continue;
                    }
                    count += 1;
                    let at = ticks(s.q + offset);
                    let numbers = Numbers {
                        boxes: &s.boxes,
                        line: s.line.as_ref(),
                        step: s.step,
                    };
                    let (mut ev, mut st) = (Vec::new(), Vec::new());
                    state.update(&rule, at, numbers, &mut ev, &mut st, &mut totals);
                    got.extend(ev.iter().map(|e| event_row(e, at)));
                    stops.extend(st.iter().map(stop_row));
                }
                assert_eq!(count, int(&run["samples"]) as usize, "{clip} {key}");
                let want = rows(&run["events"]);
                let want_stops = rows(&run["stopped"]);
                runs += 1;
                events += want.len();
                stopped += want_stops.len();
                if got != want {
                    event_differ += 1;
                    println!("{clip} {key}: events differ: rust {got:?}, python {want:?}");
                }
                if stops != want_stops {
                    stop_differ += 1;
                    println!(
                        "{clip} {key}: stopped signs differ: rust {stops:?}, python {want_stops:?}"
                    );
                }
            }
        }
    }
    println!(
        "state part: {} clips, {samples} samples (4 each second), {level_differ} samples with another level; {runs} runs (4 each second, 2 each second in 2 phases), {events} events, {stopped} stopped signs; {event_differ} runs with other events, {stop_differ} runs with other stopped signs",
        clips.len()
    );
    assert_eq!(level_differ, 0);
    assert_eq!(event_differ, 0);
    assert_eq!(stop_differ, 0);
}

/// The counts of the differences of the picture part, by number.
#[derive(Debug, Default)]
struct Differ {
    boxes: usize,
    line: usize,
    level: usize,
    step: usize,
    row: usize,
}

/// Test 19: the picture part. For each clip of `pictures/`, each sample gives the stored death
/// boxes, line numbers, level, step share and line of the step, and the events of the
/// reference (4 samples each second). The Rust events go to `rust/<clip>.json`.
#[test]
#[ignore = "private data: FN8_OVERWATCH_PRIVATE"]
fn private_overwatch_picture_part_gives_the_numbers_of_the_reference() {
    let rule = OverwatchRule::default();
    let (nw, nh) = rule.notice_size;
    let (bw, bh) = rule.band_size;
    let notice_bytes = nw as usize * nh as usize * 3;
    let band_bytes = bw as usize * bh as usize * 3;
    let pictures = folder().join("pictures");
    let present: Vec<String> = state_clips()
        .into_iter()
        .filter(|c| pictures.join(format!("{c}.notice")).exists())
        .collect();
    assert!(!present.is_empty(), "no pictures in {pictures:?}");
    std::fs::create_dir_all(folder().join("rust")).unwrap();
    let mut total = Differ::default();
    let (mut samples, mut event_differ) = (0usize, 0usize);
    let bgra = |bgr: &[u8]| -> Vec<u8> {
        bgr.as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect()
    };
    for session in sessions(&present) {
        if !session.iter().any(|c| present.contains(c)) {
            continue;
        }
        assert!(
            session.iter().all(|c| present.contains(c)),
            "export each clip of the session {session:?}"
        );
        let mut detector = OverwatchDetector::default();
        for clip in &session {
            let data = load(folder().join("state").join(format!("{clip}.json")));
            let run = &data["runs"]["4_0"];
            let offset = int(&run["offset"]);
            let notices = std::fs::read(pictures.join(format!("{clip}.notice"))).unwrap();
            let bands = std::fs::read(pictures.join(format!("{clip}.band"))).unwrap();
            let stored_samples = data["samples"].as_array().unwrap();
            assert_eq!(notices.len(), stored_samples.len() * notice_bytes, "{clip}");
            assert_eq!(bands.len(), stored_samples.len() * band_bytes, "{clip}");
            let mut differ = Differ::default();
            let mut shown = 0;
            let (mut got, mut kills) = (Vec::new(), Vec::new());
            for (i, s) in stored_samples.iter().enumerate() {
                let s = stored(s);
                let at = ticks(s.q + offset);
                let notice = bgra(&notices[i * notice_bytes..][..notice_bytes]);
                let band = bgra(&bands[i * band_bytes..][..band_bytes]);
                fn picture(bgra: &[u8], w: u32, h: u32, at: Ticks) -> FeedPicture<'_> {
                    FeedPicture {
                        bgra,
                        width: w,
                        height: h,
                        stride: w as usize * 4,
                        at,
                    }
                }
                let found = detector
                    .sample(&picture(&notice, nw, nh, at), &picture(&band, bw, bh, at))
                    .unwrap();
                kills.extend(
                    found
                        .iter()
                        .map(|h| json!([format!("{:?}", h.kind), quarters(h.at) - offset])),
                );
                got.extend(detector.events().iter().map(|e| event_row(e, at)));
                let (boxes, line, level, (step, row)) = detector.features_of_last();
                let this = [
                    boxes != s.boxes.as_slice(),
                    line != s.line,
                    level != s.level,
                    step != s.step,
                    row != s.row,
                ];
                differ.boxes += usize::from(this[0]);
                differ.line += usize::from(this[1]);
                differ.level += usize::from(this[2]);
                differ.step += usize::from(this[3]);
                differ.row += usize::from(this[4]);
                if this.iter().any(|&d| d) && shown < 1 {
                    shown += 1;
                    println!(
                        "{clip} sample {i} (t {:.2} s): rust boxes {boxes:?} line {line:?} level {level} step {step} row {row}; python boxes {:?} line {:?} level {} step {} row {}",
                        s.q as f64 / 4.0,
                        s.boxes,
                        s.line,
                        s.level,
                        s.step,
                        s.row
                    );
                }
            }
            let want = rows(&run["events"]);
            event_differ += usize::from(got != want);
            println!(
                "{clip}: {} samples, differences: boxes {}, line numbers {}, level {}, step {}, line of the step {}; events {} (python {}), {}",
                stored_samples.len(),
                differ.boxes,
                differ.line,
                differ.level,
                differ.step,
                differ.row,
                got.len(),
                want.len(),
                if got == want { "equal" } else { "DIFFERENT" }
            );
            samples += stored_samples.len();
            total.boxes += differ.boxes;
            total.line += differ.line;
            total.level += differ.level;
            total.step += differ.step;
            total.row += differ.row;
            let local: Vec<Value> = got
                .iter()
                .map(|(k, a, b, lv)| json!([k, a - offset, b - offset, lv]))
                .collect();
            let out = json!({
                "clip": clip,
                "samples": stored_samples.len(),
                "events": local,
                "highlights": kills,
            });
            std::fs::write(
                folder().join("rust").join(format!("{clip}.json")),
                serde_json::to_string(&out).unwrap(),
            )
            .unwrap();
        }
    }
    println!(
        "picture part: {} clips, {samples} samples; differences: boxes {}, line numbers {}, level {}, step {}, line of the step {}; {event_differ} clips with other events",
        present.len(),
        total.boxes,
        total.line,
        total.level,
        total.step,
        total.row
    );
    assert_eq!(event_differ, 0);
    assert_eq!(total.level, 0);
}
