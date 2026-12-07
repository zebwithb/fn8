//! Parity of the Rust rule with the Python rule of WP-AC1 on private test clips. The data is not in
//! the repository: the folder in the environment variable `FN8_HIGHLIGHTS_PRIVATE` holds the
//! region pictures (raw BGRA, 410x252, 2 samples each second), the box values and the events of
//! the Python rule, the labels, and the Lab values of OpenCV. The tests print counts only.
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

#[derive(Default, Debug)]
struct Score {
    kills: usize,
    kills_found: usize,
    kills_false: usize,
    deaths: usize,
    deaths_found: usize,
    deaths_false: usize,
    kills_while_dead: usize,
}

#[test]
#[ignore = "private data: FN8_HIGHLIGHTS_PRIVATE"]
fn private_parity_with_the_python_rule() {
    let dir = folder();
    let meta: Value =
        serde_json::from_slice(&std::fs::read(dir.join("events.json")).expect("events.json"))
            .expect("json");
    let (w, h) = (410usize, 252usize);
    let (mut report, mut all) = (Score::default(), Score::default());
    let (mut samples, mut slot_samples_differ, mut event_differ, mut bar_samples) =
        (0usize, 0usize, 0usize, 0usize);
    for (video, m) in meta.as_object().expect("an object") {
        let frames = std::fs::read(dir.join(format!("{video}.bgra"))).expect("frames");
        let python_slots = std::fs::read(dir.join(format!("{video}.slots"))).expect("slots");
        let count = m["samples"].as_u64().expect("samples") as usize;
        assert_eq!(frames.len(), count * w * h * 4);
        assert_eq!(python_slots.len(), count * 6 * 2 * 5 * 4);
        let step = m["step_s"].as_f64().expect("step");

        let mut detector = KillFeedDetector::default();
        let (mut kills, mut deaths) = (Vec::new(), Vec::new());
        for i in 0..count {
            let at = Ticks((i as f64 * step * Ticks::PER_SECOND as f64).round() as i64);
            let picture = FeedPicture {
                bgra: &frames[i * w * h * 4..][..w * h * 4],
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
            slot_samples_differ += usize::from(have != want);
            bar_samples += usize::from(detector.no_detection());
            samples += 1;
        }
        kills.sort_by(f64::total_cmp);
        deaths.sort_by(f64::total_cmp);
        let ignore = m["ignore_before"].as_f64().unwrap_or(0.0);
        kills.retain(|&t| t >= ignore);
        deaths.retain(|&t| t >= ignore);
        let mut py_kills = times(&m["py_kills"]);
        let mut py_deaths = times(&m["py_deaths"]);
        py_kills.retain(|&t| t >= ignore);
        py_deaths.retain(|&t| t >= ignore);
        event_differ += usize::from(kills != py_kills) + usize::from(deaths != py_deaths);

        let window = times(&m["window"]);
        let window = (window[0], window[1]);
        let kill_labels = times(&m["kills"]);
        let death_labels = times(&m["deaths"]);
        let dead: Vec<(f64, f64)> = m["dead"]
            .as_array()
            .expect("dead")
            .iter()
            .map(|span| (span[0].as_f64().unwrap(), span[1].as_f64().unwrap()))
            .collect();
        let (kills_found, kills_free) = matched(&kill_labels, &kills, window);
        let (deaths_found, deaths_free) = matched(&death_labels, &deaths, window);
        let while_dead = kills_free
            .iter()
            .filter(|&&t| dead.iter().any(|&(a, b)| a <= t && t <= b))
            .count();
        let add = |s: &mut Score| {
            s.kills += kill_labels.len();
            s.kills_found += kills_found;
            s.kills_false += kills_free.len();
            s.deaths += death_labels.len();
            s.deaths_found += deaths_found;
            s.deaths_false += deaths_free.len();
            s.kills_while_dead += while_dead;
        };
        add(&mut all);
        if m["part"] == "report" {
            add(&mut report);
        }
    }
    println!(
        "samples: {samples}; samples whose box values differ from Python: {slot_samples_differ}; event lists that differ: {event_differ}; samples with \"No detection\" (black bars): {bar_samples}"
    );
    println!(
        "report part: kills found {}/{}, false kills {}; deaths found {}/{}, false deaths {}",
        report.kills_found,
        report.kills,
        report.kills_false,
        report.deaths_found,
        report.deaths,
        report.deaths_false
    );
    println!(
        "all data: kills found {}/{}, false kills {}; deaths found {}/{}, false deaths {}; kills while dead {}",
        all.kills_found,
        all.kills,
        all.kills_false,
        all.deaths_found,
        all.deaths,
        all.deaths_false,
        all.kills_while_dead
    );
    assert_eq!(report.kills, 38);
    assert!(
        report.kills_found >= 36,
        "kills found {}/38",
        report.kills_found
    );
    assert!(
        report.kills_false <= 1,
        "false kills {}",
        report.kills_false
    );
    assert_eq!(report.deaths, 15);
    assert!(
        report.deaths_found >= 13,
        "deaths found {}/15",
        report.deaths_found
    );
    assert!(
        report.deaths_false <= 2,
        "false deaths {}",
        report.deaths_false
    );
    assert_eq!(all.kills_while_dead, 0);
    assert_eq!(
        event_differ, 0,
        "the Rust events differ from the Python events"
    );
    assert_eq!(
        slot_samples_differ, 0,
        "the Rust box values differ from the Python box values"
    );
}
