//! Parity of the Rust rule with the Python rule of round 3 (WP-AC12, `rules3.frozen.py`, with
//! the confirm limit of the review: `Tracker2(p, deadline=3.0)`) on private test clips. The data
//! is not in the repository: the folder in the environment variable `FN8_HIGHLIGHTS_PRIVATE`
//! holds, for each clip, the kill feed pictures at 2 samples each second (`<clip>.bgr`: BGR,
//! 410 wide, the top lines that the rule reads), and the Python values of each sample: the box
//! features (`<clip>.feat`, computed for each box with a score of 0.20 or more), the layout
//! features (`<clip>.rowf`), the own rows of the rule and of the second set (`<clip>.rows`) and
//! the state of the layout test (`<clip>.lay`). `events.json` holds the Python events of both
//! sets with and with no confirm limit, the labels, and the totals of `data3.score`.
//! `lab_opencv.bin` and `hsv_opencv.bin` hold the Lab and the S and V values of OpenCV. The
//! tests print counts only.
//!
//! Run: `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored private_`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;
use serde_json::Value;

use crate::feed::OwnRow;
use crate::lab::Lab;
use crate::{BlackBarRule, FeedPicture, KillFeedDetector, KillFeedRule};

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

#[test]
#[ignore = "private data: FN8_HIGHLIGHTS_PRIVATE"]
fn private_hsv_is_bit_exact_with_opencv() {
    // `hsv_opencv.bin`: S and V of cv2.cvtColor(COLOR_BGR2HSV) of each colour, index as above.
    let opencv = std::fs::read(folder().join("hsv_opencv.bin")).expect("hsv_opencv.bin");
    assert_eq!(opencv.len(), 2 << 24);
    let detector = KillFeedDetector::default();
    let rule = KillFeedRule::default().layout;
    let (mut differ, mut white_differ) = (0usize, 0usize);
    for (i, want) in opencv.as_chunks::<2>().0.iter().enumerate() {
        let (s, v) = detector.hsv((i >> 16) as u8, (i >> 8) as u8, i as u8);
        differ += usize::from([s, v] != *want);
        let white = |s: u8, v: u8| v >= rule.white_value && s <= rule.white_saturation;
        white_differ += usize::from(white(s, v) != white(want[0], want[1]));
    }
    println!(
        "HSV: {differ} of {} colours have another S or V than OpenCV, {white_differ} another white text test",
        1 << 24
    );
    assert_eq!(differ, 0);
    assert_eq!(white_differ, 0);
}

/// Greedy one-to-one matching of labels and events (`match` of `data3.py`): (found, false).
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

/// `in_any` of `data3.py`.
fn in_any(t: f64, spans: &[(f64, f64)]) -> bool {
    spans.iter().any(|&(a, b)| a <= t && t <= b)
}

/// The counts of `score` of `data3.py`.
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

    /// The row of the document: (kills found, kills, false kills, deaths found, deaths, false
    /// deaths).
    fn row(&self) -> (u64, u64, u64, u64, u64, u64) {
        (
            self.kills_found,
            self.kills,
            self.kills_false,
            self.deaths_found,
            self.deaths,
            self.deaths_false,
        )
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

/// `score` of `data3.py` for one clip, with the kill and death events of a rule (seconds).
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

/// The own rows of one set as the export holds them: 6 rows of (y, plate boundary, side,
/// strong), y = -1 for none.
fn exported_rows(rows: &[OwnRow]) -> Vec<[i16; 4]> {
    let mut out: Vec<[i16; 4]> = rows
        .iter()
        .map(|r| {
            [
                r.y as i16,
                r.plate as i16,
                r.side as i16,
                i16::from(r.strong),
            ]
        })
        .collect();
    out.resize(6.max(out.len()), [-1, 0, 0, 0]);
    out
}

/// The events of one detector: (kills, deaths) in seconds.
#[derive(Default)]
struct Events {
    kills: Vec<f64>,
    deaths: Vec<f64>,
}

impl Events {
    fn add(&mut self, kind: HighlightKind, at: Ticks) {
        match kind {
            HighlightKind::Kill => self.kills.push(at.as_secs_f64()),
            _ => self.deaths.push(at.as_secs_f64()),
        }
    }

    fn sorted(mut self) -> (Vec<f64>, Vec<f64>) {
        self.kills.sort_by(f64::total_cmp);
        self.deaths.sort_by(f64::total_cmp);
        (self.kills, self.deaths)
    }
}

/// WP-AC13 tests 11 to 14: the Rust rule gives the box features, the own rows of both sets, the
/// layout test and the events of the Python rule of round 3 in each sample, and the rows of the
/// document.
#[test]
#[ignore = "private data: FN8_HIGHLIGHTS_PRIVATE"]
fn private_parity_with_the_python_rule_of_round_3() {
    let dir = folder();
    let meta: Value =
        serde_json::from_slice(&std::fs::read(dir.join("events.json")).expect("events.json"))
            .expect("json");
    let (w, h) = (410usize, 252usize);
    let mut bgra = vec![255u8; w * h * 4];
    // The 4 detectors: the rule and the second set (one detector gives both), with the confirm
    // limit of 3.0 s and with no limit.
    let sets = ["rule 3.0", "second 3.0", "rule None", "second None"];
    let mut scores: BTreeMap<(&str, &str), Score> = BTreeMap::new();
    let (mut clips, mut samples, mut data_bytes) = (0usize, 0usize, 0u64);
    let (mut features_differ, mut ties, mut layout_features_differ) = (0usize, 0usize, 0usize);
    let (mut rows_differ, mut second_rows_differ, mut layout_differ) = (0usize, 0usize, 0usize);
    let (mut events_differ, mut event_counts) = (0usize, [0usize; 4]);
    let mut first_difference: Option<String> = None;
    let groups = meta["groups"].as_object().expect("groups");
    for (clip, m) in meta["videos"].as_object().expect("videos") {
        let read = |ext: &str| std::fs::read(dir.join(format!("{clip}.{ext}"))).expect(ext);
        let (frames, feat, rowf, rows_py, lay) = (
            read("bgr"),
            read("feat"),
            read("rowf"),
            read("rows"),
            read("lay"),
        );
        let count = m["samples"].as_u64().expect("samples") as usize;
        let lines = m["rows"].as_u64().expect("rows") as usize;
        let step = m["step_s"].as_f64().expect("step");
        assert_eq!(frames.len(), count * lines * w * 3);
        assert_eq!(feat.len(), count * 6 * 2 * 16 * 4);
        assert_eq!(rowf.len(), count * 3 * 4 * 4);
        assert_eq!(rows_py.len(), count * 2 * 6 * 4 * 2);
        assert_eq!(lay.len(), count);
        data_bytes += [&frames, &feat, &rowf, &rows_py, &lay]
            .iter()
            .map(|v| v.len() as u64)
            .sum::<u64>();
        let f32s = |bytes: &[u8]| -> Vec<f32> {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| f32::from_le_bytes(b))
                .collect()
        };
        let i16s = |bytes: &[u8]| -> Vec<i16> {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b))
                .collect()
        };
        let (feat, rowf, rows_py) = (f32s(&feat), f32s(&rowf), i16s(&rows_py));

        let mut limited = KillFeedDetector::default();
        let mut open = KillFeedDetector::new(
            KillFeedRule {
                confirm_within: None,
                ..KillFeedRule::default()
            },
            BlackBarRule::default(),
        );
        assert!(lines >= limited.rule().rows_used());
        let mut events: [Events; 4] = Default::default();
        for i in 0..count {
            let frame = &frames[i * lines * w * 3..][..lines * w * 3];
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
            for (k, detector) in [&mut limited, &mut open].into_iter().enumerate() {
                for found in detector.sample(&picture).expect("a valid picture") {
                    events[2 * k].add(found.kind, found.at);
                }
                for (found, _) in detector.second_set() {
                    events[2 * k + 1].add(found.kind, found.at);
                }
            }

            // The box features.
            let want = &feat[i * 192..][..192];
            let have: Vec<f32> = limited
                .boxes()
                .iter()
                .flatten()
                .flat_map(|b| b.python())
                .collect();
            if have != want {
                // A plate boundary 1 px off with every other value equal is a tie of the float
                // rounding (test 12); any other difference is a difference.
                let only_ties = have.iter().zip(want).enumerate().all(|(j, (a, b))| {
                    a == b || (matches!(j % 16, 8 | 13) && (a - b).abs() == 1.0)
                });
                if only_ties {
                    ties += 1;
                } else {
                    features_differ += 1;
                }
                if first_difference.is_none() {
                    let j = (0..192).find(|&j| have[j] != want[j]).unwrap();
                    first_difference = Some(format!(
                        "clip {clip} sample {i}, row place {}, zone {}, value {}: Rust {}, Python {}",
                        j / 32,
                        j / 16 % 2,
                        j % 16,
                        have[j],
                        want[j]
                    ));
                }
            }
            // The layout features and the state of the layout test.
            let have: Vec<f32> = limited
                .layout_features()
                .iter()
                .flatten()
                .copied()
                .collect();
            layout_features_differ += usize::from(have != rowf[i * 12..][..12]);
            layout_differ += usize::from(limited.layout_lost() != (lay[i] == 1));
            // The own rows of both sets.
            let (rule_rows, second_rows) = limited.own_rows();
            let want = &rows_py[i * 48..][..48];
            let flat = |rows: &[OwnRow]| -> Vec<i16> {
                exported_rows(rows).into_iter().flatten().collect()
            };
            rows_differ += usize::from(flat(rule_rows) != want[..24]);
            second_rows_differ += usize::from(flat(second_rows) != want[24..]);
            samples += 1;
        }
        for (set, events) in sets.iter().zip(events) {
            let (kills, deaths) = events.sorted();
            let py = &m["events"][*set];
            let differ = kills != times(&py["kills"]) || deaths != times(&py["deaths"]);
            events_differ += usize::from(differ);
            if differ && first_difference.is_none() {
                first_difference = Some(format!("clip {clip}: the events of {set} differ"));
            }
            let index = sets.iter().position(|s| s == set).unwrap();
            event_counts[index] += kills.len() + deaths.len();
            let s = score(m, &kills, &deaths);
            for (group, clips) in groups {
                if clips.as_array().unwrap().iter().any(|c| c == clip.as_str()) {
                    scores.entry((set, group.as_str())).or_default().add(s);
                }
            }
        }
        clips += 1;
    }
    println!(
        "clips: {clips}; samples: {samples}; exported data: {data_bytes} bytes; events (rule, second set, rule with no limit, second set with no limit): {event_counts:?}"
    );
    println!(
        "samples whose box features differ from Python: {features_differ} (and {ties} with only a plate boundary 1 px off); whose layout features differ: {layout_features_differ}; whose own rows differ: {rows_differ} (rule), {second_rows_differ} (second set); whose layout test differs: {layout_differ}; event lists that differ: {events_differ}"
    );
    if let Some(first) = &first_difference {
        println!("first difference: {first}");
    }
    let mut scores_differ = 0;
    for ((set, group), s) in &scores {
        let want = Score::from_json(&meta["totals"][format!("{set} {group}")]);
        scores_differ += usize::from(*s != want);
        s.print(&format!("{set}, {group}"));
    }
    // Test 14: the exported data stays under 4 GB.
    assert!(data_bytes < 4_000_000_000, "{data_bytes} bytes");
    assert_eq!(
        features_differ, 0,
        "the Rust box features differ from Python"
    );
    assert_eq!(layout_features_differ, 0, "the Rust layout features differ");
    assert_eq!(
        rows_differ, 0,
        "the Rust own rows of the rule differ from Python"
    );
    assert_eq!(
        second_rows_differ, 0,
        "the Rust own rows of the second set differ"
    );
    assert_eq!(layout_differ, 0, "the Rust layout test differs from Python");
    assert_eq!(events_differ, 0, "the Rust events differ from Python");
    assert_eq!(scores_differ, 0, "a score differs from data3.score");
    // Test 13: the rows of the document (section 38).
    let row = |set: &str, group: &str| scores[&(set, group)].row();
    assert_eq!(row("rule 3.0", "report_full"), (59, 60, 2, 31, 36, 0));
    assert_eq!(row("rule 3.0", "all"), (228, 237, 3, 52, 58, 1));
    assert_eq!(row("rule None", "all").0, 229);
    assert_eq!(row("rule 3.0", "tune_all"), (103, 106, 0, 19, 20, 1));
    assert_eq!(row("rule 3.0", "private"), (8, 8, 0, 1, 1, 0));
    assert_eq!(row("second 3.0", "report_full"), (60, 60, 1, 34, 36, 1));
    assert_eq!(row("second 3.0", "all"), (229, 237, 1, 56, 58, 1));
    assert_eq!(row("second 3.0", "tune_all"), (101, 106, 0, 20, 20, 0));
}
