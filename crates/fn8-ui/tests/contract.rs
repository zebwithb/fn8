//! JSON contract between the Rust commands and `ui/src/lib/types.ts`.
//!
//! This test writes sample values as JSON fixtures to `ui/src/lib/fixtures/`
//! and fails when a committed fixture differs. `bun test` in `ui/` parses the
//! same files with the TypeScript types, and the browser mock backend uses
//! them as its sample data.
//!
//! After a deliberate contract change: `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fn8_export::FontFamily;
use fn8_games::{Game, GameIndex, IndexFile, PcFolders, Source, can_be_library, paths};
use fn8_subtitles::{DownloadFailure, JobStep, ModelState, VoiceInfo, voice_id};
use fn8_types::budget::Resolution;
use fn8_types::clip::ClipMeta;
use fn8_types::config::{
    AdvancedConfig, Config, EncodeProfile, EncoderSpeed, GameOverride, GamesConfig,
    HighlightsConfig, SizeMode, SubtitlesWorkspace,
};
use fn8_types::edit::{
    ClipEdits, Part, SPEAKER_COLORS, Slot, Speaker, Speed, SubtitleKind, SubtitleLine,
    SubtitlePosition, SubtitleSize, SubtitleStyle, SubtitleWord, Subtitles, TextItem, TextSize,
    TrackMix, Transcript, VoiceTrack,
};
use fn8_types::events::RecorderState;
use fn8_types::highlight::{
    DetectionState, HighlightLabel, HighlightsStatus, LostDetection, LostReason,
};
use fn8_types::ipc::Status;
use fn8_types::tracks::TrackId;
use fn8_ui::backend::{
    default_mock_clip_folder, mock_highlight_games, sample_clips, sample_status,
};
use fn8_ui::config_store::{parse_config, read_config_file, update_config_toml, write_config_file};
use fn8_ui::highlights::expires_room;
use fn8_ui::{
    AppInfo, Backend, BackendError, ClipCopy, ClipFilter, ClipList, ClipSort, DeletedClip,
    ExportOutput, ExportPrediction, ExportPredictionRequest, ExportRequest, ExportState,
    ExportTarget, ExportTask, GameProgram, GameScan, GpuInfo, HighlightGame, HighlightsUsage,
    HotkeyTestResult, InputDevice, JobKind, LibraryClip, LogExport, LogExportError, MicHealth,
    MockBackend, PcCheck, QueuedExport, RealBackend, RealPaths, RunningProgram, SpeakerChange,
    SpeakerEdit, SplitSummary, StorageUsage, SubtitlesRequest, SubtitlesStart, SubtitlesStep,
    SubtitlesTask, TestKey, TrackAudio, UiEvent, UpdateInfo, predict_export_budget,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// One prediction case: the request, the profile, whether the recorder has AV1, the settings
/// of the config, and the Rust answer. The TypeScript port of the budget (browser mock mode)
/// must give the same answer.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PredictionCase {
    request: ExportPredictionRequest,
    profile: EncodeProfile,
    av1: bool,
    /// The settings that differ from the default config, or `None` for the default.
    settings: Option<CaseSettings>,
    prediction: ExportPrediction,
}

/// The fields of the config that the export reads (`ExportSettings::from(&config.clip_encode())`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct CaseSettings {
    /// `clip.resolution`.
    resolution: Resolution,
    /// `capture.max_fps`.
    max_fps: u32,
    /// `audio.bitrate`.
    audio_bitrate: u32,
    /// `[advanced]`.
    advanced: AdvancedConfig,
}

/// The shapes of the clip versions (WP-L2): a card with an edited version, made by a `Save`
/// of the mock backend, and the 2 answers of `copy_clip`.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct VersionsFixture {
    clip: LibraryClip,
    copies: Vec<ClipCopy>,
}

/// A `Save` of the Malenia clip of the samples (60 s, 47 MB) cut to 40 s with Fit 20 MB, on
/// the mock backend.
fn versions() -> VersionsFixture {
    let backend = MockBackend::new();
    let source = backend.list_clips(&ClipFilter::default()).unwrap()[4].clone();
    let mut edits = ClipEdits::new(source.duration_ms);
    edits.end_ms = 40_000;
    backend.set_clip_edits(&source.path, Some(&edits)).unwrap();
    let task = ExportTask {
        request: ExportRequest {
            clip_path: source.path.clone(),
            edits,
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: true,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: backend.read_config().unwrap(),
    };
    let clip = backend
        .run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    let edited = clip.edited.clone().expect("a Save makes an edited version");
    VersionsFixture {
        clip,
        copies: vec![
            ClipCopy::Copied { path: edited.path },
            ClipCopy::Queued { id: 7 },
        ],
    }
}

impl CaseSettings {
    /// The default config with these settings.
    fn config(&self) -> Config {
        let mut config = Config::default();
        config.clip.resolution = self.resolution;
        config.capture.max_fps = self.max_fps;
        config.audio.bitrate = self.audio_bitrate;
        config.advanced = self.advanced.clone();
        config
    }
}

/// The settings of the extra cases: a fixed height with `Advanced` off (the hidden values of
/// `Advanced` have no effect), and 2 sets with `Advanced` on (frame rate above 60, another
/// audio bitrate, a custom floor, each encoder speed).
fn case_settings() -> Vec<CaseSettings> {
    let hidden = AdvancedConfig {
        enabled: false,
        min_bits_per_pixel: Some(0.15),
        encoder_speed: EncoderSpeed::Slow,
        ..AdvancedConfig::default()
    };
    vec![
        CaseSettings {
            resolution: Resolution::P1080,
            max_fps: 144,
            audio_bitrate: 96_000,
            advanced: hidden,
        },
        CaseSettings {
            resolution: Resolution::P1440,
            max_fps: 144,
            audio_bitrate: 96_000,
            advanced: AdvancedConfig {
                enabled: true,
                size_mode: SizeMode::Quality,
                min_bits_per_pixel: Some(0.08),
                encoder_speed: EncoderSpeed::Slow,
                ..AdvancedConfig::default()
            },
        },
        CaseSettings {
            resolution: Resolution::Auto,
            max_fps: 30,
            audio_bitrate: 192_000,
            advanced: AdvancedConfig {
                enabled: true,
                encoder_speed: EncoderSpeed::Fast,
                ..AdvancedConfig::default()
            },
        },
    ]
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/lib/fixtures")
}

/// Edits of a clip of `duration_ms` with parts that end at the given thousandths of its length.
fn edits_with(duration_ms: u32, parts: &[(u32, bool, Speed)]) -> ClipEdits {
    let mut edits = ClipEdits::new(duration_ms);
    let mut start_ms = 0;
    edits.parts = parts
        .iter()
        .map(|&(thousandths, removed, speed)| {
            let end_ms = duration_ms * thousandths / 1000;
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

/// The whole clip of `duration_ms` with the handles at `start_ms` and `end_ms`.
fn trim(duration_ms: u32, start_ms: u32, end_ms: u32) -> ClipEdits {
    let mut edits = ClipEdits::new(duration_ms);
    edits.start_ms = start_ms;
    edits.end_ms = end_ms;
    edits
}

/// A text item of 3 s from `start_ms`.
fn text_item(start_ms: u32, size: TextSize) -> TextItem {
    TextItem {
        start_ms,
        end_ms: start_ms + 3_000,
        text: "FINALLY".into(),
        x: 0.5,
        y: 0.7,
        size,
    }
}

/// The edits that a keyframe copy can make (`ClipEdits::is_cuts_only`): trims and cuts.
fn cut_edits(duration_ms: u32) -> Vec<ClipEdits> {
    vec![
        ClipEdits::new(duration_ms),
        trim(duration_ms, 1_400, duration_ms.min(9_250)),
        trim(duration_ms, 2_000, duration_ms - 500),
        // Cuts: 2 removed parts.
        edits_with(
            duration_ms,
            &[
                (200, false, Speed::Normal),
                (300, true, Speed::Normal),
                (600, false, Speed::Normal),
                (750, true, Speed::Normal),
                (1000, false, Speed::Normal),
            ],
        ),
    ]
}

/// The edits that need a re-encode: cuts with 2x and 0.5x, the 9:16 crop with a trim, 0.5x on
/// the whole clip (an export longer than the clip), 4x with the crop and a text item, and
/// Smooth with cuts, the crop and text.
fn reencode_edits(duration_ms: u32) -> Vec<ClipEdits> {
    let mixed = edits_with(
        duration_ms,
        &[
            (200, false, Speed::Double),
            (400, true, Speed::Normal),
            (700, false, Speed::Normal),
            (1000, false, Speed::Half),
        ],
    );
    let mut cropped = trim(duration_ms, 1_000, duration_ms);
    cropped.crop_9x16 = Some(0.25);
    let slow = edits_with(duration_ms, &[(1000, false, Speed::Half)]);
    let mut fast_crop_text = edits_with(
        duration_ms,
        &[(500, false, Speed::Normal), (1000, false, Speed::Quadruple)],
    );
    fast_crop_text.crop_9x16 = Some(0.8);
    fast_crop_text
        .texts
        .push(text_item(duration_ms / 2, TextSize::L));
    let mut smooth = edits_with(
        duration_ms,
        &[
            (300, false, Speed::Double),
            (500, true, Speed::Normal),
            (1000, false, Speed::Normal),
        ],
    );
    smooth.crop_9x16 = Some(0.5);
    smooth.texts.push(text_item(1_000, TextSize::M));
    smooth.smooth = true;
    vec![mixed, cropped, slow, fast_crop_text, smooth]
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
    // The targets of the `Custom` fields of WP-U6: a fixed resolution, a large limit (the
    // bits-per-pixel cap), a bitrate and a quality.
    let advanced_targets = [
        ExportTarget::Custom {
            limit_bytes: 20_000_000,
            max_height: Some(1080),
            max_fps: None,
        },
        ExportTarget::Custom {
            limit_bytes: 500_000_000,
            max_height: Some(1440),
            max_fps: Some(144),
        },
        ExportTarget::Bitrate {
            video_bitrate: 20_000_000,
            max_height: None,
            max_fps: None,
        },
        ExportTarget::Quality {
            quality: 80,
            max_height: Some(1080),
            max_fps: Some(30),
        },
    ];
    // Each case gets the next profile, and every fourth case runs without AV1, so the
    // fixture covers every profile, both orders and both quality floors.
    let profiles = [
        EncodeProfile::Fluid,
        EncodeProfile::Sharp,
        EncodeProfile::Classic,
    ];
    let mut requests: Vec<(ExportPredictionRequest, Option<CaseSettings>)> = Vec::new();
    for (index, clip) in clips.iter().enumerate() {
        let request = |edits: ClipEdits, target, keyframe_copy| ExportPredictionRequest {
            source_width: clip.width,
            source_height: clip.height,
            source_fps: clip.fps,
            source_bytes: clip.bytes,
            source_duration_ms: clip.duration_ms,
            edits,
            target,
            audio_bitrate: 128_000,
            keyframe_copy,
        };
        for edits in cut_edits(clip.duration_ms) {
            for target in targets {
                requests.push((request(edits.clone(), target, false), None));
            }
            // Save copy: the source format, snapped to whole seconds.
            requests.push((request(edits, ExportTarget::Original, true), None));
        }
        // The clips with tracks also get the edits that need a re-encode.
        if !clip.tracks.is_empty() {
            for edits in reencode_edits(clip.duration_ms) {
                for target in targets {
                    requests.push((request(edits.clone(), target, false), None));
                }
            }
        }
        // The first 6 clips: the trim and the crop with text, with each target, in the
        // default settings and in each set of `case_settings`.
        if index < 6 {
            let trimmed = cut_edits(clip.duration_ms).swap_remove(1);
            let edited = reencode_edits(clip.duration_ms).swap_remove(3);
            let all = targets.iter().skip(1).chain(&advanced_targets);
            for settings in [None]
                .into_iter()
                .chain(case_settings().into_iter().map(Some))
            {
                for edits in [&trimmed, &edited] {
                    for &target in all.clone() {
                        let skip = settings.is_none() && targets.contains(&target);
                        if !skip {
                            requests
                                .push((request(edits.clone(), target, false), settings.clone()));
                        }
                    }
                }
            }
        }
    }
    // A 1440p60 source of 30 s at 400 Mbps (a recording with no size limit): a large limit
    // stops at 0.2 bits per pixel.
    for settings in [None]
        .into_iter()
        .chain(case_settings().into_iter().map(Some))
    {
        for &target in &advanced_targets {
            let request = ExportPredictionRequest {
                source_width: 2560,
                source_height: 1440,
                source_fps: 60,
                source_bytes: 1_500_000_000,
                source_duration_ms: 30_000,
                edits: trim(30_000, 0, 30_000),
                target,
                audio_bitrate: 128_000,
                keyframe_copy: false,
            };
            requests.push((request, settings.clone()));
        }
    }
    // The same source with 320 kbps sound, in the default settings: an export lowers the sound
    // to the default audio bitrate. So this case fails when the default of the contract and
    // its copy in the UI (`ui/src/lib/budget.ts`) differ.
    requests.push((
        ExportPredictionRequest {
            source_width: 2560,
            source_height: 1440,
            source_fps: 60,
            source_bytes: 1_500_000_000,
            source_duration_ms: 30_000,
            edits: trim(30_000, 0, 30_000),
            target: advanced_targets[2],
            audio_bitrate: 320_000,
            keyframe_copy: false,
        },
        None,
    ));
    let mut cases = Vec::new();
    for (request, settings) in requests {
        let index = cases.len();
        let profile = profiles[index % profiles.len()];
        let av1 = index % 4 != 3;
        let config = settings
            .as_ref()
            .map_or_else(Config::default, CaseSettings::config);
        let prediction = predict_export_budget(
            &request,
            profile.encoding(av1),
            &fn8_export::ExportSettings::from(&config.clip_encode()),
        )
        .expect("valid sample request");
        cases.push(PredictionCase {
            request,
            profile,
            av1,
            settings,
            prediction,
        });
    }
    cases
}

/// The error texts of the export that the editor maps to its own info bar titles
/// (`ui/src/lib/format.ts` `exportFailure`), and one other export error.
fn export_errors() -> Vec<String> {
    [
        BackendError::CopyNeedsReencode,
        BackendError::SmoothUnavailable("rife-ncnn-vulkan.exe not found".into()),
        BackendError::Smooth("rife-ncnn-vulkan.exe ended with code 1".into()),
        BackendError::Text("the font Cascadia Mono is missing".into()),
        BackendError::DiskFull {
            free_bytes: 412_000_000,
            needed_bytes: 20_000_000,
        },
        BackendError::Export("the export is 21000000 bytes after 2 retries".into()),
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

/// The answers of `log_folder` and `export_logs` (WP-LG1) for the rows `Logs` and `Last F8`
/// of Settings > App (`design/v2/spec.md` section 19).
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct LogExportsFixture {
    /// The answer of `log_folder`.
    folder: PathBuf,
    /// A zip on the clipboard, and a zip that the clipboard did not take.
    exports: Vec<LogExport>,
    /// Each kind of `LogExportError`: the rejection of `export_logs`.
    errors: Vec<LogExportError>,
}

fn log_exports() -> LogExportsFixture {
    let zip = |stamp: &str| {
        PathBuf::from(format!(
            r"C:\Users\Sam\Downloads\fn8-logs-2026-12-07-{stamp}.zip"
        ))
    };
    LogExportsFixture {
        folder: PathBuf::from(r"C:\Users\Sam\AppData\Local\fn8\logs"),
        exports: vec![
            LogExport {
                path: zip("213004"),
                bytes: 184_312,
                copied: true,
            },
            LogExport {
                path: zip("213112"),
                bytes: 2_412_000,
                copied: false,
            },
        ],
        errors: vec![
            LogExportError::DiskFull,
            LogExportError::NoAccess,
            LogExportError::Other {
                message: "cannot read the logs: The process cannot access the file because it is being used by another process. (os error 32)".into(),
            },
        ],
    }
}

/// The PC check (WP-PC1): the answer of `pc_check` and `last_pc_check` with a finding in each
/// level and each group (`fn8_ui::pc_check::sample_pc_check`, invented facts), and the event
/// `pc_check` of a run with no finding.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PcCheckFixture {
    check: PcCheck,
    event: UiEvent,
}

fn pc_check() -> PcCheckFixture {
    let check = fn8_ui::pc_check::sample_pc_check();
    PcCheckFixture {
        event: UiEvent::PcCheck {
            check: PcCheck {
                at_ms: check.at_ms,
                findings: Vec::new(),
            },
        },
        check,
    }
}

/// The jobs of the export queue in each state: the Fit 20 MB of the library, done; the editor
/// export at 62%; a Fit 50 MB that waits; a failed export; a cancelled "Save copy".
fn export_jobs(clips: &[ClipMeta]) -> Vec<QueuedExport> {
    let job = |id: u64, clip: &ClipMeta, target, keyframe_copy, state| QueuedExport {
        id,
        clip_path: clip.path.clone(),
        target,
        keyframe_copy,
        // The editor export at 62% is a Save; the others are Save as new.
        output: if id == 2 {
            ExportOutput::Save
        } else {
            ExportOutput::SaveAsNew
        },
        state,
        added_unix_ms: 1_764_799_000_000 + id as i64 * 4_000,
        run_now: false,
        kind: JobKind::Export,
    };
    let made = ClipMeta {
        path: clips[1].path.with_file_name("Fit (20 MB).mp4"),
        bytes: 19_400_000,
        limit_bytes: Some(20_000_000),
        favorite: false,
        tracks: Vec::new(),
        ..clips[1].clone()
    };
    vec![
        job(
            1,
            &clips[1],
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: Box::new(LibraryClip::from(made)),
                copied: true,
            },
        ),
        job(
            2,
            &clips[0],
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: 21_100,
                total_ms: 34_000,
                step: None,
            },
        ),
        job(
            3,
            &clips[2],
            ExportTarget::Fit50Mb,
            false,
            ExportState::Queued,
        ),
        job(
            4,
            &clips[3],
            ExportTarget::Custom {
                limit_bytes: 8_000_000,
                max_height: Some(720),
                max_fps: Some(30),
            },
            false,
            ExportState::Failed {
                error: BackendError::Text("the font Cascadia Mono is missing".into()).to_string(),
            },
        ),
        job(
            5,
            &clips[0],
            ExportTarget::Original,
            true,
            ExportState::Cancelled,
        ),
    ]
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

/// One game of the samples: the folder is the root of its source and its name.
fn game(id: &str, name: &str, source: Source) -> Game {
    let root = match source {
        Source::Steam => r"D:\SteamLibrary\steamapps\common",
        Source::Epic => r"C:\Program Files\Epic Games",
        Source::Riot => r"C:\Riot Games",
        _ => r"D:\Games",
    };
    Game {
        id: id.into(),
        name: name.into(),
        source,
        folder: PathBuf::from(format!(r"{root}\{name}")),
    }
}

/// The scan of the mockup `settings-games.html`: 8 games from 3 launchers and 2 games of the
/// folder `D:\Games`, sorted by name. The browser mock shows it.
fn sample_game_scan() -> GameScan {
    let mut games = vec![
        game("steam:730", "Counter-Strike 2", Source::Steam),
        game("steam:1245620", "Elden Ring", Source::Steam),
        game("steam:1145350", "Hades II", Source::Steam),
        game("steam:553850", "Helldivers 2", Source::Steam),
        game("epic:fortnite", "Fortnite", Source::Epic),
        game("epic:sugar", "Rocket League", Source::Epic),
        game(
            "riot:league_of_legends.live",
            "League of Legends",
            Source::Riot,
        ),
        game("riot:valorant.live", "Valorant", Source::Riot),
        game(r"folder:d:\games\celeste", "Celeste", Source::Folder),
        game(
            r"folder:d:\games\hollow knight",
            "Hollow Knight",
            Source::Folder,
        ),
    ];
    games.sort_by_key(|game| game.name.to_lowercase());
    GameScan {
        games,
        missing_folders: Vec::new(),
    }
}

/// The programs of the menu `Add game` in the mockup `settings-games-add.html`.
fn sample_game_programs() -> Vec<GameProgram> {
    [
        r"C:\Program Files\Blender Foundation\Blender 4.2\blender.exe",
        r"C:\Program Files\Microsoft VS Code\Code.exe",
        r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile\PathOfExile.exe",
    ]
    .iter()
    .map(|path| GameProgram {
        exe: paths::last_part(path).to_owned(),
        path: PathBuf::from(path),
    })
    .collect()
}

/// The path compares of `fn8_games` with their answers. `ui/src/lib/games.ts` is a second
/// implementation of them; its test reads this file and must give the same answers.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PathCases {
    /// A path and its compare form (`paths::normalize`).
    normalize: Vec<(String, String)>,
    /// A path, a folder, and true if the path is the folder or below it at a folder border.
    within: Vec<(String, String, bool)>,
    /// An entry of `games.allow` or `games.deny`, the full path of a program, and true if the
    /// entry fits the program (`GameIndex::is_denied` with that entry).
    fits: Vec<(String, String, bool)>,
}

fn path_cases() -> PathCases {
    const CELESTE: &str = r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe";
    let normalize = [
        "C:/Riot Games/VALORANT/live",
        r"\\?\D:\Games\Celeste\",
        r"D:\\Games\\\Celeste",
        "\"E:\\Games\"",
        r"C:\",
        "C:/",
        "D:",
        r"\\?\UNC\server\share\Games",
        r"\\server\share\",
        "  ",
        r" D:\Games\Café ",
    ]
    .iter()
    .map(|&path| (path.to_owned(), paths::normalize(path)))
    .collect();
    let within = [
        (r"d:\games\a\a.exe", r"d:\games\a"),
        (r"d:\games\a", r"d:\games\a"),
        (r"d:\games\ab\ab.exe", r"d:\games\a"),
        (r"d:\games", r"d:\games\a"),
        (r"d:\games\a", ""),
        (
            "C:/Riot Games/VALORANT/live/x.exe",
            r"c:\riot games\valorant",
        ),
        (r"E:\Games\Celeste\Celeste.exe", "E:/GAMES/"),
        (r"\\?\D:\Games\x.exe", r"D:\Games"),
    ]
    .iter()
    .map(|&(path, folder)| {
        let answer = paths::is_within(&paths::normalize(path), &paths::normalize(folder));
        (path.to_owned(), folder.to_owned(), answer)
    })
    .collect();
    let fits = [
        ("Celeste.exe", CELESTE),
        (r"D:/SteamLibrary/steamapps/common/Celeste/", CELESTE),
        (r"D:\SteamLibrary\steamapps\common\Cel", CELESTE),
        ("notepad2.exe", r"C:\Tools\notepad2.exe"),
        (
            r"E:\Games\Celeste\Celeste.exe",
            r"E:\Games\Celeste\Celeste.exe",
        ),
        ("CHROME.EXE", r"C:\Apps\chrome.exe"),
        (r"C:\Tools", r"C:\Tools\Sub\tool.exe"),
        (r"C:\Tool", r"C:\Tools\tool.exe"),
        (r"Tools\tool.exe", r"C:\Tools\tool.exe"),
        ("", r"C:\a.exe"),
        ("  cs2.exe ", r"D:\x\cs2.exe"),
        ("cs2", r"D:\x\cs2.exe"),
        (
            r"D:\Games\Celeste\Celeste.exe",
            r"D:\Games\Celeste\Celeste2.exe",
        ),
        ("osu!.exe", r"C:\Games\osu!\osu!.exe"),
        (r"\\server\share\Games", r"\\server\share\Games\a\a.exe"),
        ("c:/tools/", r"C:\Tools\a.exe"),
    ]
    .iter()
    .map(|&(entry, program)| {
        let index = GameIndex::with_parts(
            GamesConfig {
                deny: vec![entry.to_owned()],
                ..GamesConfig::default()
            },
            IndexFile::builtin(),
            PcFolders::default(),
        );
        (
            entry.to_owned(),
            program.to_owned(),
            index.is_denied("", program),
        )
    })
    .collect();
    PathCases {
        normalize,
        within,
        fits,
    }
}

/// The folders of an invented PC and the answers of the folder rule for it. The browser mock
/// answers the folder check from this file, so the rule has one implementation.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct FolderCases {
    windows: Option<String>,
    system: Vec<String>,
    user: Vec<String>,
    /// A folder and true if it can be an entry of `games.folders`.
    cases: Vec<(String, bool)>,
}

fn folder_cases() -> FolderCases {
    let pc = PcFolders {
        windows: Some(r"C:\Windows".into()),
        system: vec![
            r"C:\Program Files".into(),
            r"C:\Program Files (x86)".into(),
            r"C:\ProgramData".into(),
            r"C:\Users\Sam".into(),
        ],
        user: [
            "Desktop",
            "Documents",
            "Downloads",
            "Music",
            "Pictures",
            "Videos",
            r"AppData\Local",
            r"AppData\Roaming",
        ]
        .iter()
        .map(|name| format!(r"C:\Users\Sam\{name}"))
        .collect(),
    };
    let cases = [
        r"D:\Games",
        r"E:\Itch",
        r"C:\",
        r"D:\",
        r"C:\Windows",
        r"C:\Windows\System32",
        r"C:\Users",
        r"C:\Users\Sam",
        r"C:\Program Files",
        r"C:\Program Files\Epic Games",
        r"C:\Users\Sam\Documents",
        r"C:\Users\Sam\Documents\Games",
        r"C:\Users\Sam\Downloads",
    ]
    .iter()
    .map(|&folder| (folder.to_owned(), can_be_library(folder, &pc)))
    .collect();
    FolderCases {
        windows: pc.windows,
        system: pc.system,
        user: pc.user,
        cases,
    }
}

/// One control of Settings > Games on the settings of fn8 0.1.172, and the games settings
/// after it, as `design/v2/spec.md` section 14.5 gives them. `ui/src/lib/games.ts` must
/// give the same lists; the test `old_settings_survive_the_game_controls` writes them.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct GameStep {
    /// `switch` (a scan game to off), `add_game` or `ignore`.
    action: String,
    /// The `id` of the scan game, or the full path of the program.
    target: String,
    /// The games settings after the control.
    games: GamesConfig,
}

/// The settings, the scan and the 3 steps of the old-settings check.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct GameSteps {
    games: GamesConfig,
    scan: GameScan,
    steps: Vec<GameStep>,
}

/// A `config.toml` of fn8 0.1.172: file names in `allow` and `deny`, 2 folders, a value that is
/// not the default in each other section, and comments.
const CONFIG_0_1_172: &str = "\
# fn8 settings of Sam
start_with_windows = true # start in the tray

[clip]
# clip length
seconds = 45
limit_bytes = 50000000
profile = \"sharp\"
copy_to_clipboard = false

[capture]
mode = \"monitor\" # whole monitor
max_fps = 30
cursor = false

[audio]
source = \"system\"
microphone = false
microphone_device = \"{0.0.1.00000000}.{fn8-test-mic}\"
discord_voice = false
bitrate = 96000
normalize = true

[hotkey]
save_vk = 120 # F9

[confirm]
sound = false
volume = 10

[storage]
folder = 'D:\\Clips'
cap_bytes = 100000000000

# the games of Sam
[games]
auto_arm = true # games of the launchers too
allow = [\"cs2.exe\"] # added by hand
deny = [\"blender.exe\"]
folders = ['D:\\Games', 'E:\\Itch'] # 2 libraries

[ui]
theme = \"light\"

[updates]
check_online = false
";

const POE: &str = r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile\PathOfExile.exe";
const CS2: &str =
    r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";

fn game_steps() -> GameSteps {
    let games = parse_config(CONFIG_0_1_172).unwrap().games;
    let scan = GameScan {
        games: vec![
            game(r"folder:d:\games\celeste", "Celeste", Source::Folder),
            game("steam:1145350", "Hades II", Source::Steam),
            game("riot:valorant.live", "Valorant", Source::Riot),
        ],
        missing_folders: vec![PathBuf::from(r"E:\Itch")],
    };
    let strings = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let hades = r"D:\SteamLibrary\steamapps\common\Hades II";
    // Spec 14.5: the switch of a scan game to off appends its folder to `deny`.
    let switched = GamesConfig {
        deny: strings(&["blender.exe", hades]),
        ..games.clone()
    };
    // `Add game`: no entry of `deny` fits, so step 2 appends the full path to `allow`.
    let added = GamesConfig {
        allow: strings(&["cs2.exe", POE]),
        ..switched.clone()
    };
    // `Ignore` rule 2: the entry `cs2.exe` of `allow` fits, so it moves to `deny`.
    let ignored = GamesConfig {
        allow: strings(&[POE]),
        deny: strings(&["blender.exe", hades, "cs2.exe"]),
        ..added.clone()
    };
    GameSteps {
        games,
        scan,
        steps: vec![
            GameStep {
                action: "switch".into(),
                target: "steam:1145350".into(),
                games: switched,
            },
            GameStep {
                action: "add_game".into(),
                target: POE.into(),
                games: added,
            },
            GameStep {
                action: "ignore".into(),
                target: CS2.into(),
                games: ignored,
            },
        ],
    }
}

/// The keys of a config file as `section.key` (a key of the root: `key`).
fn config_keys(text: &str) -> std::collections::BTreeSet<String> {
    let table: toml::Table = text.parse().unwrap();
    let mut keys = std::collections::BTreeSet::new();
    for (name, value) in &table {
        match value.as_table() {
            Some(section) => keys.extend(section.keys().map(|key| format!("{name}.{key}"))),
            None => {
                keys.insert(name.clone());
            }
        }
    }
    keys
}

/// WP-U6 acceptance 5: one write from the new Settings (`Resolution`, `Advanced`, `Wait for
/// game`) on the settings of fn8 0.1.172 keeps each other value and each comment, and adds
/// only the new keys of the contract.
#[test]
fn old_settings_survive_the_advanced_settings() {
    let old = parse_config(CONFIG_0_1_172).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, CONFIG_0_1_172).unwrap();

    let mut config = read_config_file(&path).unwrap();
    assert_eq!(config, old);
    config.clip.resolution = Resolution::P1080;
    config.advanced.enabled = true;
    config.advanced.size_mode = SizeMode::Quality;
    config.ui.wait_for_game = false;
    write_config_file(&path, &config).unwrap();

    let reloaded = read_config_file(&path).unwrap();
    assert_eq!(reloaded, config, "the new values are in the file");
    let mut others = reloaded.clone();
    others.clip.resolution = old.clip.resolution;
    others.advanced = old.advanced.clone();
    others.ui.wait_for_game = old.ui.wait_for_game;
    assert_eq!(others, old, "each other value stays");

    let text = fs::read_to_string(&path).unwrap();
    for line in CONFIG_0_1_172.lines().filter(|line| line.contains('#')) {
        assert!(text.contains(line), "lost {line:?} in:\n{text}");
    }
    let before = config_keys(CONFIG_0_1_172);
    let after = config_keys(&text);
    assert!(before.is_subset(&after), "a key went away:\n{text}");
    let added: Vec<&str> = after.difference(&before).map(String::as_str).collect();
    assert_eq!(
        added,
        [
            "advanced.enabled",
            "advanced.encoder_speed",
            "advanced.quality",
            "advanced.size_mode",
            "advanced.video_bitrate",
            "audio.balance",
            "audio.music",
            "audio.noise_suppression",
            "audio.push_to_talk_mods",
            "audio.push_to_talk_vk",
            "capture.desktop",
            "clip.long_seconds",
            "clip.resolution",
            "highlights.ace",
            "highlights.cap_bytes",
            "highlights.clutch",
            "highlights.death",
            "highlights.enabled",
            "highlights.games_off",
            "highlights.kill",
            "highlights.multi_kill",
            "highlights.sound",
            "hotkey.bookmark_mods",
            "hotkey.bookmark_vk",
            "hotkey.long_mods",
            "hotkey.long_vk",
            "hotkey.save_mods",
            "subtitles.auto",
            "subtitles.own_name",
            "subtitles.remember_voices",
            "ui.motion",
            "ui.preview",
            "ui.subtitles_workspace",
            "ui.wait_for_game",
        ],
        "only the new keys:\n{text}"
    );
}

/// WP-U4 acceptance 6: a switch, an `Add game` and an `Ignore` on the settings of fn8 0.1.172
/// change only the entries that spec 14.5 names. Each other value and each comment stays.
#[test]
fn old_settings_survive_the_game_controls() {
    let old = parse_config(CONFIG_0_1_172).unwrap();
    let default = Config::default();
    assert_ne!(old.clip, default.clip);
    assert_ne!(old.capture, default.capture);
    assert_ne!(old.audio, default.audio);
    assert_ne!(old.hotkey, default.hotkey);
    assert_ne!(old.confirm, default.confirm);
    assert_ne!(old.storage, default.storage);
    assert_ne!(old.ui, default.ui);
    assert_ne!(old.updates, default.updates);
    assert_ne!(old.start_with_windows, default.start_with_windows);
    assert_eq!(old.games.folders.len(), 2);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, CONFIG_0_1_172).unwrap();
    let steps = game_steps();
    let mut before = old.games.clone();
    for step in &steps.steps {
        let mut config = read_config_file(&path).unwrap();
        assert_eq!(config.games, before, "{}", step.action);
        config.games = step.games.clone();
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        let expected = Config {
            games: step.games.clone(),
            ..old.clone()
        };
        assert_eq!(reloaded, expected, "{}", step.action);
        // Each comment stays. A line of another section stays as it was; a line of `[games]`
        // keeps its comment after the new value.
        let text = fs::read_to_string(&path).unwrap();
        let games_keys = ["auto_arm", "allow", "deny", "folders"];
        for line in CONFIG_0_1_172.lines().filter(|line| line.contains('#')) {
            let kept = if games_keys.iter().any(|key| line.starts_with(key)) {
                line.split_once('#').map(|(_, c)| format!("#{c}")).unwrap()
            } else {
                line.to_owned()
            };
            assert!(
                text.contains(&kept),
                "{}: lost {kept:?} in:\n{text}",
                step.action
            );
        }
        before = step.games.clone();
    }
    assert!(!Path::new(&path.with_extension("toml.part")).exists());
}

/// WP-MD7: the panel `Settings` of a game on the settings of fn8 0.1.172 writes only the key
/// `games.overrides`: each other value, line and comment is as after a write without it. Reset
/// (the map is empty again) removes the key.
#[test]
fn a_game_override_writes_only_its_key() {
    let old = parse_config(CONFIG_0_1_172).unwrap();
    let plain = update_config_toml(CONFIG_0_1_172, &old).unwrap();
    let mut own = old.clone();
    own.games.overrides.insert(
        r"D:\Games\Celeste".into(),
        GameOverride {
            clip_seconds: Some(90),
            microphone: Some(true),
            ..GameOverride::default()
        },
    );
    let text = update_config_toml(CONFIG_0_1_172, &own).unwrap();
    assert_eq!(parse_config(&text).unwrap(), own);
    let added: Vec<&str> = text
        .lines()
        .filter(|line| !plain.lines().any(|kept| kept == *line))
        .collect();
    assert_eq!(added.len(), 1, "one new line:\n{text}");
    assert!(added[0].starts_with("overrides = "), "{text}");
    assert!(
        plain
            .lines()
            .all(|line| text.lines().any(|now| now == line)),
        "a line changed:\n{text}"
    );

    let reset = update_config_toml(&text, &old).unwrap();
    assert_eq!(reset, plain);
}

#[test]
fn fixtures_match_the_rust_types() {
    let backend = MockBackend::new();
    let clips = sample_clips(&default_mock_clip_folder());
    let status: Status = sample_status();
    let config: Config = backend.read_config().unwrap();
    let storage: StorageUsage = backend.storage_usage().unwrap();
    let hotkey: HotkeyTestResult = backend.test_hotkey(TestKey::Save).unwrap();
    let first = backend.list_clips(&ClipFilter::default()).unwrap()[0]
        .path
        .clone();
    let deleted: DeletedClip = backend.delete_clip(&first).unwrap();
    let filter = ClipFilter {
        game: Some("Valorant".into()),
        favorites_only: true,
        query: Some("clutch".into()),
        sort: ClipSort::Largest,
        list: Some(ClipList::Highlights),
    };
    let highlights = default_mock_clip_folder().join("Highlights");
    let events = vec![
        UiEvent::Status {
            status: Some(Status {
                state: RecorderState::Error,
                error: Some("Encoder stopped".into()),
                ..status.clone()
            }),
        },
        // The last press of the save key came while the buffer was off.
        UiEvent::Status {
            status: Some(Status {
                state: RecorderState::Off,
                game: None,
                game_path: None,
                watching: true,
                last_press: Some(fn8_types::ipc::KeyPress {
                    key: "F8".into(),
                    at_ms: 1_796_676_000_000,
                    buffer_on: false,
                    result: fn8_types::ipc::PressResult::BufferOff,
                }),
                health: fn8_types::ipc::BufferHealth::Idle,
                ..status.clone()
            }),
        },
        // WP-U11: a buffer that starts (each health kind is in a fixture: idle, starting, ok,
        // restarting, failed).
        UiEvent::Status {
            status: Some(Status {
                health: fn8_types::ipc::BufferHealth::Starting,
                ..status.clone()
            }),
        },
        // WP-R3: no video for 5 s, the buffer restarts (the state stays buffering), then the
        // restart did not help: the short error and the reason of the health check.
        UiEvent::Status {
            status: Some(Status {
                health: fn8_types::ipc::BufferHealth::Restarting {
                    reason: "no video packet for 5 s".into(),
                },
                buffer_restarts: 1,
                ..status.clone()
            }),
        },
        UiEvent::Status {
            status: Some(Status {
                state: RecorderState::Error,
                error: Some("No video".into()),
                health: fn8_types::ipc::BufferHealth::Failed {
                    reason: "no video packet for 5 s after a restart".into(),
                },
                buffer_restarts: 1,
                buffer_mode: fn8_types::config::BufferMode::On,
                ..status.clone()
            }),
        },
        // WP-MD2: the drive of the clip folder is low, then full, and an F8 press found no
        // room.
        UiEvent::Status {
            status: Some(Status {
                disk: fn8_types::ipc::DiskStatus {
                    state: fn8_types::ipc::DiskState::Low,
                    free_bytes: 3_200_000_000,
                },
                ..status.clone()
            }),
        },
        UiEvent::Status {
            status: Some(Status {
                disk: fn8_types::ipc::DiskStatus {
                    state: fn8_types::ipc::DiskState::Full,
                    free_bytes: 412_000_000,
                },
                last_press: Some(fn8_types::ipc::KeyPress {
                    key: "F8".into(),
                    at_ms: 1_796_676_000_000,
                    buffer_on: true,
                    result: fn8_types::ipc::PressResult::DiskFull {
                        free_bytes: 412_000_000,
                    },
                }),
                ..status.clone()
            }),
        },
        // WP-MD5: push-to-talk is set and its key is up: the microphone of a clip is silent.
        UiEvent::Status {
            status: Some(Status {
                mic_held: true,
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
        UiEvent::Exports {
            jobs: export_jobs(&clips)[1..3].to_vec(),
        },
        UiEvent::UpdateProgress {
            done_bytes: 12_400_000,
            total_bytes: 31_800_000,
        },
        // Highlights: the picture of the game is 4:3, so fn8 cannot read the kill feed.
        UiEvent::Status {
            status: Some(Status {
                highlights: HighlightsStatus {
                    state: DetectionState::Lost,
                    lost: Some(LostDetection {
                        game: "Valorant".into(),
                        since_ms: 1_796_676_240_000,
                        reason: LostReason::PictureShape,
                    }),
                },
                ..status.clone()
            }),
        },
        // Highlights: fn8 saved a clip by itself. The clip replaced 1 older clip of the list,
        // and 2 clips went to the Recycle Bin for the cap.
        UiEvent::HighlightSaved {
            path: highlights.join("Valorant 2026-12-07 21-44-12.mp4"),
            bytes: 18_900_000,
            replaced: vec![highlights.join("Valorant 2026-12-07 21-44-03.mp4")],
            expired: 2,
        },
        // WP-U14: the worker made the picture of a card.
        UiEvent::ThumbReady {
            path: first.clone(),
            thumb: PathBuf::from(
                r"C:\Users\Sam\AppData\Local\fn8\thumbs\3f9a1c27b84e60d5a2c1e9f07b3d8a46.jpg",
            ),
        },
        // WP-U15: the mic meter of the app, while Settings > Audio shows (spec section 25).
        UiEvent::MicLevel {
            health: MicHealth::Open,
            peak_db: -9,
        },
        UiEvent::MicLevel {
            health: MicHealth::Reopening,
            peak_db: -60,
        },
    ];
    let info = AppInfo {
        version: "0.1.412".into(),
        sha: Some("fc74e60".into()),
        config_path: Some(PathBuf::from(
            r"C:\Users\Sam\AppData\Roaming\fn8\config.toml",
        )),
    };
    // Six notes: the info bar shows 5 lines or fewer. An online release: no package folder yet.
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
        package: None,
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
    let gpus: Vec<GpuInfo> = backend.list_gpus().unwrap();

    // Edits with every field set: 3 parts (one removed, one at 2x), a crop, a text item,
    // 2 track lanes and Smooth.
    let mut edits = edits_with(
        30_000,
        &[
            (300, false, Speed::Normal),
            (500, true, Speed::Normal),
            (1000, false, Speed::Double),
        ],
    );
    edits.start_ms = 1_000;
    edits.end_ms = 29_000;
    edits.crop_9x16 = Some(0.5);
    edits.texts.push(text_item(2_000, TextSize::M));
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
        check_fixture(
            "clips.json",
            &clips
                .iter()
                .cloned()
                .map(LibraryClip::from)
                .collect::<Vec<_>>(),
        ),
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
        check_fixture("export_errors.json", &export_errors()),
        check_fixture("log_exports.json", &log_exports()),
        check_fixture("pc_check.json", &pc_check()),
        check_fixture("export_jobs.json", &export_jobs(&clips)),
        check_fixture("game_scan.json", &sample_game_scan()),
        check_fixture("game_programs.json", &sample_game_programs()),
        check_fixture("game_paths.json", &path_cases()),
        check_fixture("game_folders.json", &folder_cases()),
        check_fixture("game_steps.json", &game_steps()),
        check_fixture("gpus.json", &gpus),
        check_fixture("versions.json", &versions()),
        check_fixture("subtitles.json", &subtitles_fixture(&backend, &clips)),
        check_fixture("subtitle_rules.json", &subtitle_rules(&backend, &clips)),
        check_fixture("speakers.json", &speakers_fixture(&clips)),
        check_fixture("speaker_rules.json", &speaker_rules()),
        check_fixture("highlights.json", &highlights_fixture()),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    assert!(
        errors.is_empty(),
        "{errors:?}. Run `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`, then `bun test` in ui/."
    );
}

/// The shapes of the subtitles (WP-SB2) for `ui/src/lib/types.ts`: the 4 model states, a
/// request and the 2 answers of `start_subtitles`, a transcript, edits with subtitles, the
/// subtitles jobs of the queue, the model event and 2 font families.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SubtitlesFixture {
    models: Vec<ModelState>,
    request: SubtitlesRequest,
    starts: Vec<SubtitlesStart>,
    transcript: Transcript,
    edits: ClipEdits,
    jobs: Vec<QueuedExport>,
    events: Vec<UiEvent>,
    fonts: Vec<FontFamily>,
}

/// The subtitles of the Malenia clip of the samples (60 s, all 4 tracks) on the mock backend.
fn subtitles_fixture(backend: &MockBackend, clips: &[ClipMeta]) -> SubtitlesFixture {
    let clip = &clips[4];
    let task = SubtitlesTask {
        clip_path: clip.path.clone(),
        duration_ms: clip.duration_ms,
        auto: false,
        split_only: false,
        style: SubtitleStyle::default(),
    };
    let transcript = backend
        .run_subtitles(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    let mut edits = ClipEdits::new(clip.duration_ms);
    edits.subtitles = transcript.subtitles(SubtitleStyle {
        kind: SubtitleKind::Pop,
        size: SubtitleSize::L,
        font: "Impact".into(),
        color: "#FFFFFF".into(),
        highlight: "#FFE600".into(),
        position: Some(SubtitlePosition { x: 0.5, y: 0.7 }),
    });
    assert_eq!(edits.validate(clip.duration_ms), Ok(()));
    let job = |id: u64, kind: JobKind, state: ExportState| QueuedExport {
        id,
        clip_path: clip.path.clone(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::Save,
        state,
        added_unix_ms: 1_764_799_100_000 + id as i64 * 4_000,
        run_now: false,
        kind,
    };
    let jobs = vec![
        job(
            11,
            JobKind::Subtitles,
            ExportState::Running {
                done_ms: 37_200,
                total_ms: 60_000,
                step: Some(SubtitlesStep {
                    step: JobStep::Transcribing,
                    track: VoiceTrack::Discord,
                    done_ms: 14_400,
                    total_ms: 60_000,
                }),
            },
        ),
        job(12, JobKind::AutoSubtitles, ExportState::Queued),
        job(
            13,
            JobKind::AutoSubtitles,
            ExportState::Transcribed {
                lines: 7,
                written: true,
                split: None,
            },
        ),
        job(
            14,
            JobKind::AutoSubtitles,
            ExportState::Transcribed {
                lines: 0,
                written: false,
                split: None,
            },
        ),
        job(
            15,
            JobKind::Subtitles,
            ExportState::Failed {
                error: BackendError::Subtitles("the speech model stopped".into()).to_string(),
            },
        ),
    ];
    let models = vec![
        ModelState::None {
            download_bytes: 487_855_297,
            disk_bytes: 671_220_638,
        },
        ModelState::Downloading {
            done_bytes: 212_000_000,
            total_bytes: 487_855_297,
        },
        ModelState::Failed {
            reason: DownloadFailure::DiskFull,
            download_bytes: 487_855_297,
            disk_bytes: 671_220_638,
        },
        ModelState::Ready {
            disk_bytes: 671_220_638,
        },
    ];
    SubtitlesFixture {
        events: vec![UiEvent::SubtitleModel { model: models[1] }],
        models,
        request: SubtitlesRequest {
            clip_path: clip.path.clone(),
        },
        starts: vec![
            SubtitlesStart::Transcript {
                edits: Box::new(edits.clone()),
            },
            SubtitlesStart::Queued { id: 11 },
        ],
        transcript,
        edits,
        jobs,
        fonts: vec![
            FontFamily {
                name: "Cascadia Mono".into(),
                bold: true,
            },
            FontFamily {
                name: "Comic Sans MS".into(),
                bold: true,
            },
        ],
    }
}

/// One answer of the engine for one time of a clip: the line that the picture shows, and the
/// current word of `Word pop`. `ui/src/lib/subtitles.test.ts` asks the screen rules the same.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SubtitleRuleCase {
    /// What the case shows.
    name: String,
    edits: ClipEdits,
    at_ms: u32,
    /// The index of the line in `edits.subtitles.lines` that the picture shows, or `None`.
    line: Option<usize>,
    /// `Word pop` only: the index of the word in the highlight color.
    current_word: Option<usize>,
}

/// The engine's answer for `edits` at the clip time `at_ms`. The line: a line of
/// `ClipEdits::shown_lines` (a muted track hides it) that holds the time, when the time is in
/// one of `ClipEdits::kept_segments` (a removed part or a time outside the handles has no
/// frame in the export). The current word: the rule of `SubtitleOverlay::state_at` in
/// `crates/fn8-export/src/text.rs` (the last word of the line that started at or before the
/// time, else the first word; the groups start at their first word, so the groups do not
/// change it).
fn subtitle_rule(name: &str, edits: &ClipEdits, at_ms: u32) -> SubtitleRuleCase {
    let subtitles = edits.subtitles.as_ref().expect("a case has subtitles");
    let kept = edits
        .kept_segments()
        .iter()
        .any(|s| (s.start_ms..s.end_ms).contains(&at_ms));
    let shown = edits
        .shown_lines()
        .find(|l| (l.start_ms..l.end_ms).contains(&at_ms))
        .filter(|_| kept);
    let line = shown.and_then(|s| subtitles.lines.iter().position(|l| std::ptr::eq(l, s)));
    let current_word = shown
        .filter(|_| subtitles.style.kind == SubtitleKind::Pop)
        .map(|l| {
            l.words
                .iter()
                .rposition(|w| w.start_ms <= at_ms)
                .unwrap_or(0)
        });
    SubtitleRuleCase {
        name: name.into(),
        edits: edits.clone(),
        at_ms,
        line,
        current_word,
    }
}

/// The cases of the 3 screen rules that repeat an engine rule (WP-U9 acceptance 3): a muted
/// track hides its lines, a line in a removed part hides, and the current word of `Word pop`.
fn subtitle_rules(backend: &MockBackend, clips: &[ClipMeta]) -> Vec<SubtitleRuleCase> {
    let clip = &clips[4];
    let task = SubtitlesTask {
        clip_path: clip.path.clone(),
        duration_ms: clip.duration_ms,
        auto: false,
        split_only: false,
        style: SubtitleStyle::default(),
    };
    let transcript = backend
        .run_subtitles(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    let mut line = ClipEdits::new(clip.duration_ms);
    line.subtitles = transcript.subtitles(SubtitleStyle::default());
    let mut pop = line.clone();
    pop.subtitles.as_mut().unwrap().style.kind = SubtitleKind::Pop;
    let lines = &transcript.lines;
    let mic = lines
        .iter()
        .find(|l| l.track == VoiceTrack::Mic)
        .expect("a Mic line");
    let discord = lines
        .iter()
        .find(|l| l.track == VoiceTrack::Discord)
        .expect("a Discord line");
    let long = lines
        .iter()
        .find(|l| l.words.len() >= 3)
        .expect("a line of 3 words");
    let mid = |l: &fn8_types::edit::SubtitleLine| (l.start_ms + l.end_ms) / 2;
    let mut muted = line.clone();
    muted.tracks = vec![TrackMix {
        id: TrackId::Mic,
        gain_db: 0,
        muted: true,
    }];
    let mut removed = line.clone();
    let (a, b) = (discord.start_ms - 100, discord.end_ms + 100);
    removed.parts = vec![
        Part {
            start_ms: 0,
            end_ms: a,
            removed: false,
            speed: Speed::Normal,
        },
        Part {
            start_ms: a,
            end_ms: b,
            removed: true,
            speed: Speed::Normal,
        },
        Part {
            start_ms: b,
            end_ms: clip.duration_ms,
            removed: false,
            speed: Speed::Half,
        },
    ];
    let mut handles = line.clone();
    handles.start_ms = lines[1].start_ms;
    let mut old = line.clone();
    for l in &mut old.subtitles.as_mut().unwrap().lines {
        l.track = VoiceTrack::Mix;
    }
    old.mix_muted = true;
    let w = &long.words;
    let last = &lines[lines.len() - 1];
    let cases = vec![
        subtitle_rule("a Mic line shows", &line, mid(mic)),
        subtitle_rule("the muted Mic hides its line", &muted, mid(mic)),
        subtitle_rule("a Discord line stays with Mic muted", &muted, mid(discord)),
        subtitle_rule("a line in a removed part hides", &removed, mid(discord)),
        subtitle_rule(
            "a line after the removed part at 0.5x shows",
            &removed,
            mid(last),
        ),
        subtitle_rule(
            "a line before the start handle hides",
            &handles,
            mid(&lines[0]),
        ),
        subtitle_rule("between 2 lines nothing shows", &line, lines[0].end_ms),
        subtitle_rule(
            "the muted Mix of an old clip hides each line",
            &old,
            mid(&lines[0]),
        ),
        subtitle_rule(
            "Word pop: before the first word, the first word",
            &pop,
            long.start_ms,
        ),
        subtitle_rule("Word pop: at the start of word 2", &pop, w[1].start_ms),
        subtitle_rule(
            "Word pop: between word 2 and word 3, word 2",
            &pop,
            w[1].end_ms + 10,
        ),
        subtitle_rule(
            "Word pop: the last word until the end",
            &pop,
            long.end_ms - 1,
        ),
        subtitle_rule("Line: no current word", &line, w[1].start_ms),
    ];
    for case in &cases {
        assert_eq!(
            case.edits.validate(clip.duration_ms),
            Ok(()),
            "{}",
            case.name
        );
    }
    cases
}

/// One change of the speakers and its answer (`edit_speakers`), on the edits of
/// [`SpeakersFixture::edits`].
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SpeakerChangeCase {
    name: String,
    change: SpeakerChange,
    result: SpeakerEdit,
}

/// The shapes of several speakers (WP-SB4, `design/v2/spec.md` section 22) for
/// `ui/src/lib/types.ts`: the 4 states of the voice model, a transcript with a voice split
/// (a recognized voice, a line that is not sure), its edits, each change of the speakers with
/// its answer, the list `Voices`, the jobs, the event of the voice model, the 7 start colors
/// and a layout of the workspace.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SpeakersFixture {
    voice_models: Vec<ModelState>,
    transcript: Transcript,
    edits: ClipEdits,
    changes: Vec<SpeakerChangeCase>,
    voices: Vec<VoiceInfo>,
    jobs: Vec<QueuedExport>,
    events: Vec<UiEvent>,
    colors: Vec<String>,
    workspace: SubtitlesWorkspace,
}

/// The speakers of the Malenia clip of the samples (60 s, all 4 tracks) on the mock backend:
/// the speech part and the split of the mock, with a stored voice `Mira` that the split
/// recognizes (an invented print).
fn speakers_fixture(clips: &[ClipMeta]) -> SpeakersFixture {
    let backend = MockBackend::new();
    let clip = &clips[4];
    let cancel = std::sync::atomic::AtomicBool::new(false);
    // A voice `Mira` from an earlier clip: its print is the mock print of the first voice.
    let mira = backend.voices().voice_for_name("Mira", "#B8A1FF").unwrap();
    let mut earlier = Subtitles::from_lines(
        SubtitleStyle::default(),
        vec![SubtitleLine {
            start_ms: 1_000,
            end_ms: 2_000,
            words: vec![SubtitleWord {
                text: "gg".into(),
                start_ms: 1_000,
                end_ms: 1_300,
            }],
            track: VoiceTrack::Discord,
            speaker: 2,
            unsure: None,
            share: None,
        }],
    );
    let speaker = earlier.speaker_mut(2).unwrap();
    speaker.name = Some("Mira".into());
    speaker.voice = Some(mira.clone());
    speaker.found = vec![2];
    let mut print = vec![0.0f32; 16];
    print[0] = 1.0;
    let earlier_transcript = Transcript {
        lines: earlier.lines.clone(),
        tracks: vec![VoiceTrack::Discord],
        split: Some(fn8_types::edit::VoiceSplit {
            voices_found: 1,
            speakers: vec![fn8_types::edit::FoundSpeaker {
                number: 2,
                track: VoiceTrack::Discord,
                speech_ms: 1_000,
                print,
                voice: None,
            }],
            segments: Vec::new(),
        }),
    };
    backend
        .voices()
        .sync_clip(
            "clips/Earlier.mp4",
            Some(&earlier),
            Some(&earlier_transcript),
            "You",
        )
        .unwrap();

    let task = SubtitlesTask {
        clip_path: clip.path.clone(),
        duration_ms: clip.duration_ms,
        auto: false,
        split_only: false,
        style: SubtitleStyle::default(),
    };
    let mut transcript = backend.run_subtitles(&task, &|_| {}, &cancel).unwrap();
    let mut lines = transcript.lines.clone();
    let split = backend
        .run_split(
            &task,
            &mut lines,
            &backend.voices().candidates(),
            &[],
            &|_| {},
            &cancel,
        )
        .unwrap();
    transcript.lines = lines;
    transcript.split = Some(split);
    let mut edits = ClipEdits::new(clip.duration_ms);
    edits.subtitles = transcript.subtitles(SubtitleStyle::default());
    assert_eq!(edits.validate(clip.duration_ms), Ok(()));
    backend
        .set_transcript(&clip.path, Some(&transcript))
        .unwrap();
    let subs = edits.subtitles.as_ref().unwrap();
    let recognized = subs
        .speakers
        .iter()
        .find(|s| s.recognized)
        .expect("the split recognizes Mira")
        .number;
    assert!(
        subs.lines.iter().any(|l| l.unsure.is_some()),
        "a line is not sure"
    );
    let discord = subs
        .lines
        .iter()
        .position(|l| l.track == VoiceTrack::Discord && l.speaker != recognized)
        .expect("a Discord line of an other speaker");
    let long = subs
        .lines
        .iter()
        .position(|l| l.words.len() >= 4)
        .expect("a line of 4 words");
    let other = subs
        .speakers
        .iter()
        .map(|s| s.number)
        .find(|&n| n > 1 && n != recognized)
        .expect("a second Discord speaker");
    let change = |name: &str, change: SpeakerChange| {
        let result =
            fn8_ui::speakers::edit_speakers(&backend, &clip.path, edits.clone(), change.clone())
                .unwrap();
        assert_eq!(result.edits.validate(clip.duration_ms), Ok(()), "{name}");
        SpeakerChangeCase {
            name: name.into(),
            change,
            result,
        }
    };
    let changes = vec![
        change(
            "the key of the recognized speaker",
            SpeakerChange::MoveLines {
                lines: vec![discord],
                speaker: recognized,
            },
        ),
        change(
            "New",
            SpeakerChange::NewSpeaker {
                lines: vec![discord],
            },
        ),
        change(
            "Merge into Mira",
            SpeakerChange::Merge {
                from: other,
                into: recognized,
            },
        ),
        change(
            "Split at word 2",
            SpeakerChange::SplitLine {
                line: long,
                word: 2,
            },
        ),
        change(
            "a name for a speaker with a voice print",
            SpeakerChange::Rename {
                speaker: other,
                name: "Kai".into(),
            },
        ),
        change(
            "the name of a stored voice",
            SpeakerChange::TakeVoice {
                speaker: other,
                voice: mira.clone(),
            },
        ),
        change(
            "Not Mira",
            SpeakerChange::NotVoice {
                speaker: recognized,
            },
        ),
        change(
            "Hide",
            SpeakerChange::Hide {
                speaker: other,
                hidden: true,
            },
        ),
        change(
            "Show only the owner",
            SpeakerChange::ShowOnly { speaker: 1 },
        ),
        change(
            "a color of the wheel",
            SpeakerChange::Color {
                speaker: other,
                color: "#ff9a3d".into(),
            },
        ),
    ];
    let job = |id: u64, kind: JobKind, state: ExportState| QueuedExport {
        id,
        clip_path: clip.path.clone(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::Save,
        state,
        added_unix_ms: 1_764_799_100_000 + id as i64 * 4_000,
        run_now: false,
        kind,
    };
    let jobs = vec![
        job(
            21,
            JobKind::Subtitles,
            ExportState::Running {
                done_ms: 50_400,
                total_ms: 60_000,
                step: Some(SubtitlesStep {
                    step: JobStep::Splitting,
                    track: VoiceTrack::Discord,
                    done_ms: 48_200,
                    total_ms: 60_000,
                }),
            },
        ),
        job(
            22,
            JobKind::Subtitles,
            ExportState::Transcribed {
                lines: 22,
                written: true,
                split: Some(SplitSummary {
                    speakers: 7,
                    voices_found: 9,
                    recognized: 2,
                }),
            },
        ),
        job(23, JobKind::SplitVoices, ExportState::Queued),
        job(
            24,
            JobKind::SplitVoices,
            ExportState::Failed {
                error: BackendError::Split("the voice model stopped".into()).to_string(),
            },
        ),
    ];
    let voice_models = vec![
        ModelState::None {
            download_bytes: 36_555_423,
            disk_bytes: 35_589_892,
        },
        ModelState::Downloading {
            done_bytes: 13_000_000,
            total_bytes: 36_555_423,
        },
        ModelState::Failed {
            reason: DownloadFailure::Check,
            download_bytes: 36_555_423,
            disk_bytes: 35_589_892,
        },
        ModelState::Ready {
            disk_bytes: 35_589_892,
        },
    ];
    // The list `Voices` of the mockups: invented names and days.
    let info = |name: &str, own: bool, clips: u32, day: i64| VoiceInfo {
        id: if own {
            fn8_subtitles::OWN_VOICE_ID.into()
        } else {
            voice_id(name)
        },
        name: name.into(),
        color: if own {
            "#FFFFFF".into()
        } else {
            "#33E0FF".into()
        },
        own,
        clips,
        last_unix_ms: 1_764_892_800_000 - day * 86_400_000,
    };
    SpeakersFixture {
        events: vec![UiEvent::VoiceModel {
            model: voice_models[1],
        }],
        voice_models,
        transcript,
        edits,
        changes,
        voices: vec![
            info("You", true, 31, 0),
            info("Jonas", false, 9, 1),
            info("Kai", false, 2, 6),
            info("Lena", false, 4, 3),
            info("Mira", false, 14, 0),
        ],
        jobs,
        colors: SPEAKER_COLORS.iter().map(|c| c.to_string()).collect(),
        workspace: SubtitlesWorkspace {
            clip_lanes_unfolded: false,
            unfolded_speakers: vec![2],
        },
    }
}

/// One line that the picture shows in a case of `speaker_rules.json`.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct ShownLine {
    /// The index of the line in `edits.subtitles.lines`.
    line: usize,
    /// `lower` or `upper`.
    slot: Slot,
    /// The line shares its time with a different line: `Line` shows 1 row at a time.
    shared: bool,
    /// When the line shows on the picture (later than its start for a third line that
    /// waited).
    start_ms: u32,
    /// The color of the speaker.
    color: String,
    /// `Word pop` only: the index of the current word.
    current_word: Option<usize>,
    /// `Word pop` only: the color of the current word (the highlight color, or white for a
    /// speaker in the highlight color). A group of 1 word keeps the speaker color when 2 or
    /// more speakers show: the player applies that with its own groups.
    word_color: Option<String>,
}

/// The answer of the engine for one time of a clip with several speakers: the 2 slots of
/// `design/v2/spec.md` section 22.8 (`ClipEdits::placed_lines`, the rule of the export). The
/// player must give the same answer (decision 8 of section 22.18).
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SpeakerRuleCase {
    name: String,
    edits: ClipEdits,
    at_ms: u32,
    /// The lower line first.
    shows: Vec<ShownLine>,
}

fn speaker_rule(name: &str, edits: &ClipEdits, at_ms: u32) -> SpeakerRuleCase {
    let subtitles = edits.subtitles.as_ref().expect("a case has subtitles");
    let kept = edits
        .kept_segments()
        .iter()
        .any(|s| (s.start_ms..s.end_ms).contains(&at_ms));
    let mut shows: Vec<ShownLine> = edits
        .placed_lines()
        .into_iter()
        .filter(|p| kept && (p.start_ms..p.end_ms).contains(&at_ms))
        .map(|p| {
            let line = &subtitles.lines[p.line];
            let color = subtitles.color_of(line.speaker).to_string();
            let pop = subtitles.style.kind == SubtitleKind::Pop;
            let current_word = pop.then(|| {
                line.words
                    .iter()
                    .rposition(|w| w.start_ms <= at_ms)
                    .unwrap_or(0)
            });
            let highlight = &subtitles.style.highlight;
            let word_color = pop.then(|| {
                if color.eq_ignore_ascii_case(highlight) {
                    "#FFFFFF".to_string()
                } else {
                    highlight.clone()
                }
            });
            ShownLine {
                line: p.line,
                slot: p.slot,
                shared: p.shared,
                start_ms: p.start_ms,
                color,
                current_word,
                word_color,
            }
        })
        .collect();
    shows.sort_by_key(|s| s.slot == Slot::Upper);
    SpeakerRuleCase {
        name: name.into(),
        edits: edits.clone(),
        at_ms,
        shows,
    }
}

/// Edits of 30 s with the lines `(speaker, start, end, words)` and the speakers 1 to 4 in the
/// colors of their numbers; speaker 1 is the owner on the `Mic` track.
fn party(lines: &[(u8, u32, u32, &str)]) -> ClipEdits {
    let lines = lines
        .iter()
        .map(|&(speaker, start_ms, end_ms, text)| SubtitleLine {
            start_ms,
            end_ms,
            words: text
                .split_whitespace()
                .enumerate()
                .map(|(i, w)| SubtitleWord {
                    text: w.into(),
                    start_ms: start_ms + 300 * i as u32,
                    end_ms: start_ms + 300 * i as u32 + 250,
                })
                .collect(),
            track: if speaker == 1 {
                VoiceTrack::Mic
            } else {
                VoiceTrack::Discord
            },
            speaker,
            unsure: None,
            share: None,
        })
        .collect();
    let mut subtitles = Subtitles::from_lines(SubtitleStyle::default(), lines);
    subtitles.speakers = (1..=4)
        .map(|n| {
            Speaker::new(
                n,
                if n == 1 {
                    VoiceTrack::Mic
                } else {
                    VoiceTrack::Discord
                },
            )
        })
        .collect();
    let edits = ClipEdits {
        subtitles: Some(subtitles),
        ..ClipEdits::new(30_000)
    };
    assert_eq!(edits.validate(30_000), Ok(()));
    edits
}

/// The cases of the 2 slots (section 22.8): 2 lines, the slot that a line keeps, the same
/// start, a third line that waits or does not show, the lines that take no slot (a hidden
/// speaker, a muted track, a removed part), and `Word pop` with 2 current words.
fn speaker_rules() -> Vec<SpeakerRuleCase> {
    let two = party(&[
        (2, 1_000, 4_000, "he is low"),
        (1, 2_000, 6_000, "i got him"),
        (3, 5_000, 7_000, "nice"),
    ]);
    let same = party(&[(3, 1_000, 3_000, "push now"), (2, 1_000, 2_500, "go go")]);
    let three = party(&[
        (1, 1_000, 3_000, "on me"),
        (2, 1_200, 5_000, "he is one shot"),
        (3, 1_500, 4_000, "behind you"),
    ]);
    let short = party(&[
        (1, 1_000, 3_000, "on me"),
        (2, 1_200, 5_000, "he is one shot"),
        (3, 1_500, 3_400, "behind you"),
    ]);
    let mut hidden = two.clone();
    hidden
        .subtitles
        .as_mut()
        .unwrap()
        .speaker_mut(2)
        .unwrap()
        .hidden = true;
    let mut muted = two.clone();
    muted.tracks = vec![TrackMix {
        id: TrackId::Mic,
        gain_db: 0,
        muted: true,
    }];
    let mut removed = two.clone();
    removed.parts = vec![
        Part {
            start_ms: 0,
            end_ms: 500,
            removed: false,
            speed: Speed::Normal,
        },
        Part {
            start_ms: 500,
            end_ms: 4_500,
            removed: true,
            speed: Speed::Normal,
        },
        Part {
            start_ms: 4_500,
            end_ms: 30_000,
            removed: false,
            speed: Speed::Normal,
        },
    ];
    let mut pop = two.clone();
    let subs = pop.subtitles.as_mut().unwrap();
    subs.style.kind = SubtitleKind::Pop;
    subs.speaker_mut(1).unwrap().color = "#FFE600".into();
    vec![
        speaker_rule("1 line alone is in the lower slot", &two, 1_500),
        speaker_rule("2 speakers: the first line is the lower line", &two, 2_500),
        speaker_rule(
            "the upper line keeps its slot, a new line takes the lower slot",
            &two,
            5_500,
        ),
        speaker_rule(
            "the same start: the lower number is the lower line",
            &same,
            1_200,
        ),
        speaker_rule("a third line waits", &three, 2_000),
        speaker_rule(
            "the third line takes the slot that frees first",
            &three,
            3_500,
        ),
        speaker_rule(
            "a third line with less than 0.5 s left does not show",
            &short,
            3_200,
        ),
        speaker_rule("a hidden speaker takes no slot", &hidden, 2_500),
        speaker_rule("a muted track takes no slot", &muted, 2_500),
        speaker_rule("a line in a removed part takes no slot", &removed, 5_500),
        speaker_rule(
            "Word pop: 2 lines, 2 current words; the speaker in the highlight color gets white",
            &pop,
            2_400,
        ),
    ]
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

/// The highlights of the list `Highlights` (WP-AC8) for `ui/src/lib/types.ts` and the rules of
/// the screens that repeat an engine rule (`ui/src/lib/highlights.test.ts`).
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct HighlightsFixture {
    /// Cards of a real library: each label in the list `Highlights`, a kept clip and an F8
    /// clip with a label in the list `Clips`. Newest first.
    cards: Vec<LibraryClip>,
    /// `highlights_usage` of the real backend with a room that marks the 2 oldest clips.
    usage: HighlightsUsage,
    /// `Library::expiring_highlights` for the list of `cards`.
    expiry: Vec<ExpiryCase>,
    /// `expires_room` for a limit and for no limit.
    rooms: Vec<RoomCase>,
    /// `HighlightLabel::text` of each label.
    labels: Vec<LabelCase>,
    /// The games with a detector of this build, and of the mock.
    games: GameLists,
    /// `fn8_highlights::watch_state` for each state of the highlights.
    states: Vec<StateCase>,
    /// A status in each state, and the info bar `No detection` with each reason.
    statuses: Vec<HighlightsStatus>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct ExpiryCase {
    cap_bytes: u64,
    room_bytes: u64,
    /// The clips that expire next, oldest first.
    expiring: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct RoomCase {
    /// `clip.limit_bytes`.
    limit_bytes: u64,
    /// `advanced.size_mode` with Advanced on, or `None` for Advanced off.
    size_mode: Option<SizeMode>,
    /// The size of the newest clip of the list.
    newest_bytes: u64,
    room_bytes: u64,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct LabelCase {
    label: HighlightLabel,
    text: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct GameLists {
    real: Vec<HighlightGame>,
    mock: Vec<HighlightGame>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct StateCase {
    config: HighlightsConfig,
    /// The game that records, as `Status.game`.
    game: Option<String>,
    state: DetectionState,
}

/// The clip folder of the samples, in the place of the temp folder of the test.
fn invented_paths<T: Serialize + DeserializeOwned>(value: &T, temp: &Path) -> T {
    let json = serde_json::to_string(value).unwrap();
    let escape = |path: &Path| {
        let quoted = serde_json::to_string(&path.display().to_string()).unwrap();
        quoted[1..quoted.len() - 1].to_string()
    };
    let json = json.replace(&escape(temp), &escape(&default_mock_clip_folder()));
    serde_json::from_str(&json).unwrap()
}

fn highlights_fixture() -> HighlightsFixture {
    use fn8_types::highlight::{HighlightKind::*, HighlightMark};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("clips");
    let paths = RealPaths {
        config: dir.path().join("config.toml"),
        library_db: dir.path().join("library.db"),
        default_clip_folder: root.clone(),
        pipe: format!("fn8-ui-contract-{}", std::process::id()),
    };
    let library = fn8_library::Library::open(&paths.library_db, &root).unwrap();
    let folder = library.highlights_folder();
    fs::create_dir_all(&folder).unwrap();
    let mark = |kind, at_ms| HighlightMark { kind, at_ms };
    // 4 December 2026, 21:02:33 to 21:44:12 in Amsterdam, oldest first.
    let list = [
        (
            "21-02-33",
            17_700_000,
            HighlightLabel::Death,
            vec![mark(Death, 26_000)],
        ),
        (
            "21-09-33",
            18_000_000,
            HighlightLabel::Kill,
            vec![mark(Kill, 26_000)],
        ),
        (
            "21-15-33",
            18_400_000,
            HighlightLabel::Kills { count: 2 },
            vec![mark(Kill, 17_000), mark(Kill, 26_000)],
        ),
        (
            "21-22-33",
            18_800_000,
            HighlightLabel::Clutch,
            vec![mark(Clutch, 26_000)],
        ),
        (
            "21-30-33",
            19_100_000,
            HighlightLabel::Ace,
            vec![mark(Kill, 9_000), mark(Kill, 18_000), mark(Ace, 26_000)],
        ),
        (
            "21-41-33",
            18_600_000,
            HighlightLabel::Kills { count: 3 },
            vec![mark(Kill, 19_000), mark(Kill, 22_400), mark(Kill, 26_000)],
        ),
        (
            "21-44-12",
            18_900_000,
            HighlightLabel::Kills { count: 3 },
            vec![mark(Kill, 20_000), mark(Death, 24_500), mark(Kill, 26_000)],
        ),
    ];
    // `day` 4 is 4 December 2026; `time` is the time in Amsterdam (UTC+1) of the file name.
    let meta = |path: PathBuf, day: i64, time: &str, bytes: u64| {
        let [hours, minutes, seconds] =
            [0, 1, 2].map(|at| time.split('-').nth(at).unwrap().parse::<i64>().unwrap());
        let seconds = (day - 4) * 86_400 + (hours - 1) * 3_600 + minutes * 60 + seconds;
        ClipMeta {
            path,
            game: "Valorant".into(),
            created_unix_ms: 1_796_342_400_000 + seconds * 1_000,
            duration_ms: 30_000,
            bytes,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        }
    };
    for (time, bytes, label, marks) in &list {
        let path = folder.join(format!("Valorant 2026-12-04 {time}.mp4"));
        fs::write(&path, b"clip").unwrap();
        library
            .add_highlight(&meta(path, 4, time, *bytes), *label, marks)
            .unwrap();
    }
    // An F8 clip of the day before with a label: a clip of the list `Clips`.
    let f8 = root
        .join("Valorant")
        .join("Valorant 2026-12-03 20-11-33.mp4");
    fs::create_dir_all(f8.parent().unwrap()).unwrap();
    fs::write(&f8, b"clip").unwrap();
    library
        .add(&meta(f8.clone(), 3, "20-11-33", 19_400_000))
        .unwrap();
    let four = (0..4)
        .map(|k| mark(Kill, 14_000 + k * 4_000))
        .collect::<Vec<_>>();
    library
        .set_highlights(&f8, Some(HighlightLabel::Kills { count: 4 }), &four)
        .unwrap();

    // The room of 5 clips that marks the 2 oldest clips under a cap of 1 GB: Advanced on, a
    // limit of 183.88 MB.
    let backend = RealBackend::new(paths, Arc::new(fn8_ui::RecordingRecycler::new())).unwrap();
    let mut config = Config::default();
    config.highlights.cap_bytes = 1_000_000_000;
    config.advanced.enabled = true;
    config.clip.limit_bytes = 183_880_000;
    backend.write_config(&config).unwrap();
    let kept = backend
        .keep_clip(&folder.join("Valorant 2026-12-04 21-41-33.mp4"))
        .unwrap();
    assert!(kept.highlight.as_ref().is_some_and(|h| h.kept));
    let cards = backend.list_clips(&ClipFilter::default()).unwrap();
    let usage = backend.highlights_usage().unwrap();
    assert_eq!(usage.expiring.len(), 2);
    assert_eq!(usage.clip_count, 6);

    let expiry = [
        (10_000_000_000, 100_000_000),
        (100_000_000, 100_000_000),
        (130_000_000, 20_000_000),
        // The clips over the cap now (the info bar `Clips expire`): no room.
        (100_000_000, 0),
        (1_000_000_000, 1_000_000_000),
    ]
    .into_iter()
    .map(|(cap_bytes, room_bytes)| ExpiryCase {
        cap_bytes,
        room_bytes,
        expiring: library.expiring_highlights(cap_bytes, room_bytes).unwrap(),
    })
    .collect();

    let rooms = [
        (20_000_000, None, 18_900_000),
        (50_000_000, None, 18_900_000),
        (500_000_000, Some(SizeMode::Limit), 18_900_000),
        (20_000_000, Some(SizeMode::Bitrate), 31_200_000),
        (20_000_000, Some(SizeMode::Quality), 0),
    ]
    .into_iter()
    .map(|(limit_bytes, size_mode, newest_bytes)| {
        let mut config = Config::default();
        config.clip.limit_bytes = limit_bytes;
        if let Some(mode) = size_mode {
            config.advanced.enabled = true;
            config.advanced.size_mode = mode;
        }
        RoomCase {
            limit_bytes,
            size_mode,
            newest_bytes,
            room_bytes: expires_room(&config, newest_bytes),
        }
    })
    .collect();

    let labels = [
        HighlightLabel::Kill,
        HighlightLabel::Kills { count: 2 },
        HighlightLabel::Kills { count: 5 },
        HighlightLabel::Kills { count: 12 },
        HighlightLabel::Ace,
        HighlightLabel::Clutch,
        HighlightLabel::Death,
    ]
    .into_iter()
    .map(|label| LabelCase {
        label,
        text: label.text(),
    })
    .collect();

    let on = HighlightsConfig {
        enabled: true,
        ..HighlightsConfig::default()
    };
    let states = [
        (HighlightsConfig::default(), Some("VALORANT")),
        (on.clone(), None),
        (on.clone(), Some("ELDEN RING")),
        (
            HighlightsConfig {
                games_off: vec!["Valorant".into()],
                ..on.clone()
            },
            Some("VALORANT"),
        ),
        (on.clone(), Some("VALORANT")),
        // No kind of the detector of step 1 (kills and deaths) has its switch on.
        (
            HighlightsConfig {
                multi_kill: false,
                ..on.clone()
            },
            Some("VALORANT"),
        ),
    ]
    .into_iter()
    .map(|(config, game)| StateCase {
        state: fn8_highlights::watch_state(&config, game),
        game: game.map(str::to_string),
        config,
    })
    .collect();

    let lost = |reason| LostDetection {
        game: "VALORANT".into(),
        since_ms: 1_796_376_240_000,
        reason,
    };
    let statuses = vec![
        HighlightsStatus {
            state: DetectionState::Watching,
            lost: None,
        },
        HighlightsStatus {
            state: DetectionState::Lost,
            lost: Some(lost(LostReason::PictureShape)),
        },
        HighlightsStatus {
            state: DetectionState::Lost,
            lost: Some(lost(LostReason::BlackBars)),
        },
        // The game closed: the info bar stays (spec 20.6, info bar, rule 4).
        HighlightsStatus {
            state: DetectionState::Idle,
            lost: Some(lost(LostReason::PictureShape)),
        },
    ];

    HighlightsFixture {
        cards: invented_paths(&cards, &root),
        usage: invented_paths(&usage, &root),
        expiry: invented_paths(&expiry, &root),
        rooms,
        labels,
        games: GameLists {
            real: fn8_ui::highlights::detector_games(),
            mock: mock_highlight_games(),
        },
        states,
        statuses,
    }
}
