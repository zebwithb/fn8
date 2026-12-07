//! Parity of the Rust rule with the Python rule of round 2 (WP-AC4) on private test clips. The
//! data is not in the repository: the folder in the environment variable `FN8_HIGHLIGHTS_PRIVATE`
//! holds, for each clip, the kill feed pictures at 2 samples each second (`<clip>.bgr`: BGR, 410
//! wide, the top rows that the rule reads), the box values (`<clip>.slots`) and the rows
//! (`<clip>.rows`) of the Python rule for each sample, and in `events.json` the Python events,
//! the labels and the score of `eval.py`. `lab_opencv.bin` holds the Lab values of OpenCV. The
//! tests print counts only.
//!
//! Run: `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored private_`.

use std::path::PathBuf;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;
use serde_json::Value;

use crate::feed::SlotBox;
use crate::lab::Lab;
use crate::{FeedPicture, KillFeedDetector};

fn folder() -> PathBuf {
    PathBuf::from(
        std::env::var("FN8_HIGHLIGHTS_PRIVATE")
            .expect("set FN8_HIGHLIGHTS_PRIVATE to the folder of the private data"),
    )
}

#[test]
#[ignore = "private data: FN8_HIGHLIGHTS_PRIVATE"]
fn private_lab_is_bit_exact_with_opencv() {
    // `lab_opencv.bin`: cv2.cvtColor(COLOR_BGR2LAB) of each colour, index (b << 16 | g << 8 | r).
    let opencv = std::fs::read(folder().join("lab_opencv.bin")).expect("lab_opencv.bin");
    assert_eq!(opencv.len(), 3 << 24);
    let lab = Lab::new();
    let mut differ = 0usize;
    for (i, want) in opencv.as_chunks::<3>().0.iter().enumerate() {
        let (l, a, b) = lab.lab((i >> 16) as u8, (i >> 8) as u8, i as u8);
        differ += usize::from(&[l, a, b] != want);
    }
    println!("Lab: {differ} of {} colours differ from OpenCV", 1 << 24);
    assert_eq!(differ, 0);
}

/// Greedy one-to-one matching of labels and events (`match` of `eval.py`): (found, false).
fn matched(labels: &[f64], events: &[f64], window: (f64, f64)) -> (usize, Vec<f64>) {
    let mut labels = labels.to_vec();
    labels.sort_by(f64::total_cmp);
    let mut used = vec![false; events.len()];
    let mut found = 0;
    for t in labels {
        let mut best: Option<usize> = None;
        for (j, &d) in events.iter().enumerate() {
            if !used[j]
                && window.0 <= d - t
                && d - t <= window.1
                && best.is_none_or(|b| (d - t).abs() < (events[b] - t).abs())
            {
                best = Some(j);
            }
        }
        if let Some(j) = best {
            used[j] = true;
            found += 1;
        }
    }
    let free = events
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(&d, _)| d)
        .collect();
    (found, free)
}

fn times(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| v.as_f64().expect("a number"))
        .collect()
}

fn spans(value: &Value) -> Vec<(f64, f64)> {
    value
        .as_array()
        .expect("a list of spans")
        .iter()
        .map(|s| (s[0].as_f64().unwrap(), s[1].as_f64().unwrap()))
        .collect()
}

/// `in_any` of `eval.py`.
fn in_any(t: f64, spans: &[(f64, f64)]) -> bool {
    spans.iter().any(|&(a, b)| a <= t && t <= b)
}

/// The counts of `score` of `eval.py`.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Score {
    kills: u64,
    kills_found: u64,
    kills_false: u64,
    kills_while_dead: u64,
    deaths: u64,
    deaths_found: u64,
    deaths_false: u64,
}

impl Score {
    fn add(&mut self, other: Score) {
        self.kills += other.kills;
        self.kills_found += other.kills_found;
        self.kills_false += other.kills_false;
        self.kills_while_dead += other.kills_while_dead;
        self.deaths += other.deaths;
        self.deaths_found += other.deaths_found;
        self.deaths_false += other.deaths_false;
    }

    fn from_json(v: &Value) -> Score {
        let n = |k: &str| v[k].as_u64().expect(k);
        Score {
            kills: n("kills"),
            kills_found: n("kills_found"),
            kills_false: n("kills_false"),
            kills_while_dead: n("kills_while_dead"),
            deaths: n("deaths"),
            deaths_found: n("deaths_found"),
            deaths_false: n("deaths_false"),
        }
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: kills found {}/{}, false kills {}; deaths found {}/{}, false deaths {}; false kills while dead {}",
            self.kills_found,
            self.kills,
            self.kills_false,
            self.deaths_found,
            self.deaths,
            self.deaths_false,
            self.kills_while_dead
        );
    }
}

/// `score` of `eval.py` for one clip, with the kill and death events of the rule (seconds).
fn score(m: &Value, kills: &[f64], deaths: &[f64]) -> Score {
    let ignore = m["ignore_before"].as_f64().unwrap();
    let window = times(&m["window"]);
    let window = (window[0], window[1]);
    let ignore_kills = spans(&m["ignore_kills"]);
    let ignore_deaths = spans(&m["ignore_deaths"]);
    let dead = spans(&m["dead"]);
    let kills_pre = m["kills_pre"].as_bool().unwrap();
    // A row in the last 1.0 s cannot show in enough samples: its label is not required.
    let end = m["duration_s"].as_f64().unwrap() - 1.0;

    let kills: Vec<f64> = kills
        .iter()
        .copied()
        .filter(|&t| t >= ignore && !in_any(t, &ignore_kills))
        .collect();
    let kill_labels: Vec<f64> = times(&m["kills"])
        .into_iter()
        .filter(|&t| t <= end)
        .collect();
    let (kills_found, mut kills_free) = matched(&kill_labels, &kills, window);
    kills_free.retain(|&t| !(kills_pre && t <= 1.5));
    let deaths: Vec<f64> = deaths
        .iter()
        .copied()
        .filter(|&t| t >= ignore && !in_any(t, &ignore_deaths))
        .collect();
    let death_labels = times(&m["deaths"]);
    let (deaths_found, deaths_free) = matched(&death_labels, &deaths, window);
    Score {
        kills: kill_labels.len() as u64,
        kills_found: kills_found as u64,
        kills_false: kills_free.len() as u64,
        kills_while_dead: kills_free.iter().filter(|&&t| in_any(t, &dead)).count() as u64,
        deaths: death_labels.len() as u64,
        deaths_found: deaths_found as u64,
        deaths_false: deaths_free.len() as u64,
    }
}

/// WP-AC11 tests 6, 7 and 8: the Rust rule gives the box values, the rows and the events of the
/// Python rule of round 2 in each sample, and the rows of section 14 of the research document.
#[test]
#[ignore = "private data: FN8_HIGHLIGHTS_PRIVATE"]
fn private_parity_with_the_python_rule_of_round_2() {
    let dir = folder();
    let meta: Value =
        serde_json::from_slice(&std::fs::read(dir.join("events.json")).expect("events.json"))
            .expect("json");
    let (w, h) = (410usize, 252usize);
    let mut bgra = vec![255u8; w * h * 4];
    let (mut report, mut all) = (Score::default(), Score::default());
    let (mut clips, mut samples, mut picture_bytes) = (0usize, 0usize, 0u64);
    let (mut slots_differ, mut rows_differ, mut events_differ, mut scores_differ) =
        (0usize, 0usize, 0usize, 0usize);
    let (mut bar_samples, mut kill_events, mut death_events) = (0usize, 0usize, 0usize);
    for (clip, m) in meta["videos"].as_object().expect("videos") {
        let frames = std::fs::read(dir.join(format!("{clip}.bgr"))).expect("pictures");
        let python_slots = std::fs::read(dir.join(format!("{clip}.slots"))).expect("slots");
        let python_rows = std::fs::read(dir.join(format!("{clip}.rows"))).expect("rows");
        let count = m["samples"].as_u64().expect("samples") as usize;
        let rows = m["rows"].as_u64().expect("rows") as usize;
        let step = m["step_s"].as_f64().expect("step");
        assert!(rows <= h);
        assert_eq!(frames.len(), count * rows * w * 3);
        assert_eq!(python_slots.len(), count * 6 * 2 * 5 * 4);
        assert_eq!(python_rows.len(), count * 2 * 6 * 2);
        picture_bytes += frames.len() as u64;

        let mut detector = KillFeedDetector::default();
        assert!(rows >= detector.rule().rows_used());
        let (mut kills, mut deaths) = (Vec::new(), Vec::new());
        for i in 0..count {
            let frame = &frames[i * rows * w * 3..][..rows * w * 3];
            for (dst, src) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(frame.as_chunks::<3>().0)
            {
                dst[..3].copy_from_slice(src);
            }
            let at = Ticks((i as f64 * step * Ticks::PER_SECOND as f64).round() as i64);
            let picture = FeedPicture {
                bgra: &bgra,
                width: w as u32,
                height: h as u32,
                stride: w * 4,
                at,
            };
            for found in detector.sample(&picture).expect("a valid picture") {
                let t = found.at.as_secs_f64();
                match found.kind {
                    HighlightKind::Kill => kills.push(t),
                    _ => deaths.push(t),
                }
            }
            let want: Vec<f32> = python_slots[i * 240..][..240]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| f32::from_le_bytes(b))
                .collect();
            let have: Vec<f32> = detector
                .slots()
                .iter()
                .flat_map(|slot: &[SlotBox; 2]| {
                    slot.iter()
                        .flat_map(|b| [b.score, b.x, b.ally, b.side, b.top])
                })
                .collect();
            slots_differ += usize::from(have != want);
            let want: Vec<i32> = python_rows[i * 24..][..24]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i32::from(i16::from_le_bytes(b)))
                .collect();
            let (kill_rows, death_rows) = detector.rows();
            let mut have: Vec<i32> = Vec::with_capacity(12);
            for side_rows in [kill_rows, death_rows] {
                have.extend(
                    side_rows
                        .iter()
                        .copied()
                        .chain(std::iter::repeat(-1))
                        .take(6),
                );
            }
            rows_differ += usize::from(have != want || kill_rows.len() > 6 || death_rows.len() > 6);
            bar_samples += usize::from(detector.no_detection());
            samples += 1;
        }
        // Both lists are in the order of the samples that confirm the rows (`track_events` of
        // Python appends each event when its row is confirmed), not sorted by time.
        kill_events += kills.len();
        death_events += deaths.len();
        events_differ += usize::from(kills != times(&m["py_kills"]))
            + usize::from(deaths != times(&m["py_deaths"]));
        clips += 1;

        let s = score(m, &kills, &deaths);
        scores_differ += usize::from(s != Score::from_json(&m["py_score"]));
        if m["rates"].as_bool().unwrap() {
            all.add(s);
            if m["part"] == "report" {
                report.add(s);
            }
        }
    }
    println!(
        "clips: {clips}; samples: {samples}; picture data: {picture_bytes} bytes; Rust events: {kill_events} kills, {death_events} deaths"
    );
    println!(
        "samples whose box values differ from Python: {slots_differ}; samples whose rows differ: {rows_differ}; event lists that differ: {events_differ}; clips whose score differs: {scores_differ}; samples with \"No detection\" (black bars): {bar_samples}"
    );
    report.print("report part");
    all.print("all data");
    // Test 8: the exported pictures stay under 3 GB.
    assert!(picture_bytes < 3_000_000_000, "{picture_bytes} bytes");
    assert_eq!(slots_differ, 0, "the Rust box values differ from Python");
    assert_eq!(rows_differ, 0, "the Rust rows differ from Python");
    assert_eq!(events_differ, 0, "the Rust events differ from Python");
    assert_eq!(scores_differ, 0, "a score of a clip differs from eval.py");
    assert_eq!(report, Score::from_json(&meta["totals"]["report"]));
    assert_eq!(all, Score::from_json(&meta["totals"]["all"]));
    // Test 7: the rows of section 14 of the research document.
    let row = |s: &Score| {
        (
            s.kills_found,
            s.kills,
            s.kills_false,
            s.deaths_found,
            s.deaths,
            s.deaths_false,
        )
    };
    assert_eq!(row(&report), (98, 107, 3, 15, 17, 1), "report part");
    assert_eq!(row(&all), (184, 201, 5, 25, 29, 1), "all data");
}
