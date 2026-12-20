//! The JSON of the formats of fn8 that outlive a process (the config, the stored edits, the
//! status of the recorder, the answer of `fn8-update.exe --check`) and of the rules that
//! `fn8_view` reads, plus the config writes that keep the comments and keys of a user.
//!
//! The test writes sample values as JSON fixtures to `tests/fixtures/` and fails when a
//! committed fixture differs, so a change of a format is a visible change of a file. The tests of
//! `fn8_view::subtitles` and `fn8_view::speakers` read 3 of the files.
//!
//! After a deliberate change of a format: `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test
//! contract`.

use std::fs;
use std::path::{Path, PathBuf};

use fn8_games::{Game, Source};
use fn8_subtitles::{DownloadFailure, JobStep, ModelState, VoiceInfo, voice_id};
use fn8_types::budget::Resolution;
use fn8_types::clip::ClipMeta;
use fn8_types::config::{Config, GameOverride, GamesConfig, SizeMode, SubtitlesWorkspace};
use fn8_types::edit::{
    ClipEdits, Part, SPEAKER_COLORS, Slot, Speaker, Speed, SubtitleKind, SubtitleLine,
    SubtitleStyle, SubtitleWord, Subtitles, TextItem, TextSize, TrackMix, Transcript, VoiceTrack,
};
use fn8_types::events::RecorderState;
use fn8_types::highlight::{DetectionState, HighlightsStatus, LostDetection, LostReason};
use fn8_types::ipc::Status;
use fn8_types::tracks::TrackId;
use fn8_ui::backend::{default_mock_clip_folder, sample_clips, sample_status};
use fn8_ui::config_store::{parse_config, read_config_file, update_config_toml, write_config_file};
use fn8_ui::{
    Backend, BackendError, ExportOutput, ExportState, ExportTarget, GameScan, JobKind, MockBackend,
    QueuedExport, SpeakerChange, SpeakerEdit, SplitSummary, SubtitlesStep, SubtitlesTask, UiEvent,
    UpdateInfo,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The folder of the fixtures of this test.
fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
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

/// One control of Settings > Games on the settings of fn8 0.1.172, and the games settings
/// after it, as `design/v2/spec.md` section 14.5 gives them; the test
/// `old_settings_survive_the_game_controls` checks them.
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

/// The JSON of the formats that outlive a process: the config, the stored edits, the status of
/// the recorder (the IPC of `fn8.exe`, each health, disk and key press kind), the answer of
/// `fn8-update.exe --check`, and the rules that `fn8_view` reads (`subtitle_rules.json`,
/// `speakers.json`, `speaker_rules.json`).
#[test]
fn fixtures_match_the_rust_types() {
    let backend = MockBackend::new();
    let clips = sample_clips(&default_mock_clip_folder());
    let status: Status = sample_status();
    let config: Config = backend.read_config().unwrap();
    let statuses = vec![
        Status {
            state: RecorderState::Error,
            error: Some("Encoder stopped".into()),
            ..status.clone()
        },
        // The last press of the save key came while the buffer was off.
        Status {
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
        },
        // WP-U11: a buffer that starts (each health kind is in a fixture: idle, starting, ok,
        // restarting, failed).
        Status {
            health: fn8_types::ipc::BufferHealth::Starting,
            ..status.clone()
        },
        // WP-R3: no video for 5 s, the buffer restarts (the state stays buffering), then the
        // restart did not help: the short error and the reason of the health check.
        Status {
            health: fn8_types::ipc::BufferHealth::Restarting {
                reason: "no video packet for 5 s".into(),
            },
            buffer_restarts: 1,
            ..status.clone()
        },
        Status {
            state: RecorderState::Error,
            error: Some("No video".into()),
            health: fn8_types::ipc::BufferHealth::Failed {
                reason: "no video packet for 5 s after a restart".into(),
            },
            buffer_restarts: 1,
            buffer_mode: fn8_types::config::BufferMode::On,
            ..status.clone()
        },
        // WP-MD2: the drive of the clip folder is low, then full, and an F8 press found no
        // room.
        Status {
            disk: fn8_types::ipc::DiskStatus {
                state: fn8_types::ipc::DiskState::Low,
                free_bytes: 3_200_000_000,
            },
            ..status.clone()
        },
        Status {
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
        },
        // WP-MD5: push-to-talk is set and its key is up: the microphone of a clip is silent.
        Status {
            mic_held: true,
            ..status.clone()
        },
        // Highlights: the picture of the game is 4:3, so fn8 cannot read the kill feed.
        Status {
            highlights: HighlightsStatus {
                state: DetectionState::Lost,
                lost: Some(LostDetection {
                    game: "Valorant".into(),
                    since_ms: 1_796_676_240_000,
                    reason: LostReason::PictureShape,
                }),
            },
            ..status.clone()
        },
    ];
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
        check_fixture("status.json", &status),
        check_fixture("statuses.json", &statuses),
        check_fixture("config.json", &config),
        check_fixture("update_info.json", &update),
        check_fixture("subtitle_rules.json", &subtitle_rules(&backend, &clips)),
        check_fixture("speakers.json", &speakers_fixture(&clips)),
        check_fixture("speaker_rules.json", &speaker_rules()),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    assert!(
        errors.is_empty(),
        "{errors:?}. After a deliberate change of a format: `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`."
    );
}

/// One answer of the engine for one time of a clip: the line that the picture shows, and the
/// current word of `Word pop`. The test of `fn8_view::subtitles` asks the screen rules the same.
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

/// The shapes of several speakers (WP-SB4, `design/v2/spec.md` section 22), which the test of
/// `fn8_view::speakers` reads: the 4 states of the voice model, a transcript with a voice split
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
