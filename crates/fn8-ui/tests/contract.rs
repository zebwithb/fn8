//! JSON contract between the Rust commands and `ui/src/lib/types.ts`.
//!
//! This test writes sample values as JSON fixtures to `ui/src/lib/fixtures/`
//! and fails when a committed fixture differs. `bun test` in `ui/` parses the
//! same files with the TypeScript types, and the browser mock backend uses
//! them as its sample data.
//!
//! After a deliberate contract change: `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`.

use std::fs;
use std::path::PathBuf;

use fn8_types::clip::ClipMeta;
use fn8_types::config::{Config, EncodeProfile};
use fn8_types::edit::{ClipEdits, Part, Speed, TextItem, TextSize, TrackMix};
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
use fn8_types::tracks::TrackId;
use fn8_ui::backend::{default_mock_clip_folder, sample_clips, sample_status};
use fn8_ui::{
    AppInfo, Backend, ClipFilter, ClipSort, DeletedClip, ExportPrediction, ExportPredictionRequest,
    ExportTarget, HotkeyTestResult, InputDevice, MockBackend, RunningProgram, Segment,
    StorageUsage, TrackAudio, UiEvent, UpdateInfo, predict_export_budget,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// One prediction case: the request, the profile, whether the recorder has AV1, and the Rust
/// answer. The TypeScript port of the budget (browser mock mode) must give the same answer.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PredictionCase {
    request: ExportPredictionRequest,
    profile: EncodeProfile,
    av1: bool,
    prediction: ExportPrediction,
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/lib/fixtures")
}

/// Edits of a clip of `duration_ms` with parts that end at the given parts of its length.
fn edits_with(duration_ms: u32, parts: &[(u32, bool, Speed)]) -> ClipEdits {
    let mut edits = ClipEdits::new(duration_ms);
    let mut start_ms = 0;
    edits.parts = parts
        .iter()
        .map(|&(tenths, removed, speed)| {
            let end_ms = duration_ms * tenths / 10;
            let part = Part {
                start_ms,
                end_ms,
                removed,
                speed,
            };
            start_ms = end_ms;
            part
        })
        .collect();
    edits
}

/// The edits of the prediction cases: cuts with 2x and 0.5x, the 9:16 crop with a trim, and
/// 0.5x on the whole clip (an export longer than the clip).
fn sample_edits(duration_ms: u32) -> Vec<ClipEdits> {
    let mixed = edits_with(
        duration_ms,
        &[
            (2, false, Speed::Double),
            (4, true, Speed::Normal),
            (7, false, Speed::Normal),
            (10, false, Speed::Half),
        ],
    );
    let mut cropped = ClipEdits::new(duration_ms);
    cropped.crop_9x16 = Some(0.25);
    cropped.start_ms = 1_000;
    let slow = edits_with(duration_ms, &[(10, false, Speed::Half)]);
    vec![mixed, cropped, slow]
}

fn prediction_cases(clips: &[ClipMeta]) -> Vec<PredictionCase> {
    let targets = [
        ExportTarget::Original,
        ExportTarget::Fit20Mb,
        ExportTarget::Fit50Mb,
        ExportTarget::Custom {
            limit_bytes: 8_000_000,
            max_height: None,
            max_fps: None,
        },
        ExportTarget::Custom {
            limit_bytes: 100_000,
            max_height: None,
            max_fps: None,
        },
        ExportTarget::Custom {
            limit_bytes: 25_000_000,
            max_height: Some(720),
            max_fps: Some(30),
        },
    ];
    let seg = |start_ms, end_ms| Segment { start_ms, end_ms };
    let trims = |duration_ms: u32| {
        [
            vec![seg(0, duration_ms)],
            vec![seg(1_400, duration_ms.min(9_250))],
            vec![seg(2_000, duration_ms - 500)],
            // Cuts: 2 removed parts.
            vec![
                seg(0, duration_ms / 5),
                seg(duration_ms * 3 / 10, duration_ms * 6 / 10),
                seg(duration_ms * 3 / 4, duration_ms),
            ],
        ]
    };
    // Each case gets the next profile, and every fourth case runs without AV1, so the
    // fixture covers every profile, both orders and both quality floors.
    let profiles = [
        EncodeProfile::Fluid,
        EncodeProfile::Sharp,
        EncodeProfile::Classic,
    ];
    let mut requests = Vec::new();
    for clip in clips {
        let request =
            |segments: Vec<Segment>, edits: Option<ClipEdits>, target| ExportPredictionRequest {
                source_width: clip.width,
                source_height: clip.height,
                source_fps: clip.fps,
                source_bytes: clip.bytes,
                source_duration_ms: clip.duration_ms,
                segments,
                edits,
                target,
                audio_bitrate: 128_000,
            };
        for segments in trims(clip.duration_ms) {
            for target in targets {
                requests.push(request(segments.clone(), None, target));
            }
        }
        // The clips with tracks also get edits.
        if !clip.tracks.is_empty() {
            for edits in sample_edits(clip.duration_ms) {
                for target in targets {
                    requests.push(request(Vec::new(), Some(edits.clone()), target));
                }
            }
        }
    }
    let mut cases = Vec::new();
    for request in requests {
        let index = cases.len();
        let profile = profiles[index % profiles.len()];
        let av1 = index % 4 != 3;
        let prediction =
            predict_export_budget(&request, profile.encoding(av1)).expect("valid sample request");
        cases.push(PredictionCase {
            request,
            profile,
            av1,
            prediction,
        });
    }
    cases
}

/// Compare (or, with `FN8_UPDATE_FIXTURES=1`, write) one fixture, then read
/// it back into the Rust type.
fn check_fixture<T>(name: &str, value: &T) -> Result<(), String>
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let path = fixture_dir().join(name);
    let expected = serde_json::to_string_pretty(value).unwrap() + "\n";
    if std::env::var_os("FN8_UPDATE_FIXTURES").is_some_and(|v| v == "1") {
        fs::create_dir_all(fixture_dir()).unwrap();
        fs::write(&path, &expected).unwrap();
    }
    let actual = fs::read_to_string(&path)
        .map_err(|err| format!("{name}: {err}"))?
        .replace("\r\n", "\n");
    if actual != expected {
        return Err(format!("{name} is out of date"));
    }
    let parsed: T = serde_json::from_str(&actual).map_err(|err| format!("{name}: {err}"))?;
    if &parsed != value {
        return Err(format!("{name} does not read back to the same value"));
    }
    Ok(())
}

#[test]
fn fixtures_match_the_rust_types() {
    let backend = MockBackend::new();
    let clips = sample_clips(&default_mock_clip_folder());
    let status: Status = sample_status();
    let config: Config = backend.read_config().unwrap();
    let storage: StorageUsage = backend.storage_usage().unwrap();
    let hotkey: HotkeyTestResult = backend.test_hotkey().unwrap();
    let first = backend.list_clips(&ClipFilter::default()).unwrap()[0]
        .path
        .clone();
    let deleted: DeletedClip = backend.delete_clip(&first).unwrap();
    let filter = ClipFilter {
        game: Some("Valorant".into()),
        favorites_only: true,
        query: Some("clutch".into()),
        sort: ClipSort::Largest,
    };
    let events = vec![
        UiEvent::Status {
            status: Some(Status {
                state: RecorderState::Error,
                error: Some("Encoder stopped".into()),
                ..status.clone()
            }),
        },
        UiEvent::Status { status: None },
        UiEvent::ClipSaved {
            path: first.clone(),
            bytes: 20_600_000,
        },
        UiEvent::RecorderError {
            message: "Disk full".into(),
        },
        UiEvent::ExportProgress {
            done_ms: 21_100,
            total_ms: 34_000,
        },
    ];
    let info = AppInfo {
        version: "0.1.412".into(),
        sha: Some("fc74e60".into()),
        config_path: Some(PathBuf::from(
            r"C:\Users\Sam\AppData\Roaming\fn8\config.toml",
        )),
    };
    // Six notes: the info bar shows 5 lines or fewer.
    let update = UpdateInfo {
        version: "0.1.418".into(),
        sha: "9b1c2d3".into(),
        built_at: "2026-12-05T14:03:22Z".into(),
        notes: vec![
            "Merge WP-UP1: install folder, one shortcut, in-app update".into(),
            "Merge WP-D5: F8 app icon".into(),
            "Merge WP-A5: choose the microphone (input device)".into(),
            "Merge WP-Q2: measurement, 1080p60 inside 20 MB".into(),
            "Merge WP-X1: export engine and editor cuts".into(),
            "Merge WP-U2F: whole playhead drag, removable split".into(),
        ],
        package: PathBuf::from(r"C:\Users\Sam\AppData\Local\fn8\updates\0.1.418+9b1c2d3"),
    };
    let programs = vec![
        RunningProgram {
            exe: "cs2.exe".into(),
            window: true,
        },
        RunningProgram {
            exe: "Medal.exe".into(),
            window: false,
        },
    ];
    let input_devices: Vec<InputDevice> = backend.list_input_devices().unwrap();

    // Edits with every field set: 3 parts (one removed, one at 2x), a crop, a text item,
    // 2 track lanes and Smooth.
    let mut edits = edits_with(
        30_000,
        &[
            (3, false, Speed::Normal),
            (5, true, Speed::Normal),
            (10, false, Speed::Double),
        ],
    );
    edits.start_ms = 1_000;
    edits.end_ms = 29_000;
    edits.crop_9x16 = Some(0.5);
    edits.texts.push(TextItem {
        start_ms: 2_000,
        end_ms: 5_000,
        text: "FINALLY".into(),
        x: 0.5,
        y: 0.7,
        size: TextSize::M,
    });
    edits.tracks = vec![
        TrackMix {
            id: TrackId::Discord,
            gain_db: -6,
            muted: false,
        },
        TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        },
    ];
    edits.smooth = true;
    assert_eq!(edits.validate(30_000), Ok(()));

    let errors: Vec<String> = [
        check_fixture("edits.json", &edits),
        check_track_audio(),
        check_fixture("status.json", &status),
        check_fixture("clips.json", &clips),
        check_fixture("config.json", &config),
        check_fixture("storage.json", &storage),
        check_fixture("hotkey.json", &hotkey),
        check_fixture("deleted.json", &deleted),
        check_fixture("predictions.json", &prediction_cases(&clips)),
        check_fixture("filter.json", &filter),
        check_fixture("events.json", &events),
        check_fixture("app_info.json", &info),
        check_fixture("update_info.json", &update),
        check_fixture("programs.json", &programs),
        check_fixture("input_devices.json", &input_devices),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    assert!(
        errors.is_empty(),
        "{errors:?}. Run `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`, then `bun test` in ui/."
    );
}

/// The bytes of the command `decode_track` for a small [`TrackAudio`]: `bun test` reads them
/// with `ui/src/lib/audio.ts`.
fn check_track_audio() -> Result<(), String> {
    let audio = TrackAudio {
        sample_rate: 48_000,
        channels: 2,
        start_ms: 12.5,
        gain_db: -3.25,
        samples: vec![0.5, -0.25, 1.0, 0.0],
    };
    let path = fixture_dir().join("track_audio.bin");
    let expected = audio.to_bytes();
    if std::env::var_os("FN8_UPDATE_FIXTURES").is_some_and(|v| v == "1") {
        fs::write(&path, &expected).unwrap();
    }
    match fs::read(&path) {
        Ok(actual) if actual == expected => Ok(()),
        Ok(_) => Err("track_audio.bin is out of date".into()),
        Err(err) => Err(format!("track_audio.bin: {err}")),
    }
}
