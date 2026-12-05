//! The settings of one run: the config file values with the flags on top.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use fn8_types::config::{AudioConfig, AudioSource, CaptureMode, Config, GamesConfig};
use fn8_types::media::VideoCodec;

use crate::cli::Args;

/// Folder name under `%APPDATA%` and `%LOCALAPPDATA%`.
const APP_DIR: &str = "fn8";

/// Clip folder name for a buffer without a game (started from the tray).
pub const DESKTOP_NAME: &str = "Desktop";

/// Everything one run of `fn8.exe` needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct RunSettings {
    /// Game detection rules of the config. `--game` adds its exe to `allow`.
    pub games: GamesConfig,
    /// Window or monitor capture: `capture.mode`, or `--capture`.
    pub capture_mode: CaptureMode,
    /// Arm on the window that has focus when fn8 starts, whatever it is (`--capture-foreground`).
    pub capture_foreground: bool,
    /// Clip length and ring length in seconds.
    pub seconds: u32,
    /// Size limit of a clip in bytes.
    pub limit_bytes: u64,
    /// Encoding profile of the clips: `clip.profile`. It picks the codec and the output order.
    pub profile: EncodeProfile,
    /// Highest output frame rate.
    pub max_fps: u32,
    /// Capture the mouse cursor.
    pub cursor: bool,
    /// Audio settings of the config, with `--mic`, `--discord` and `--normalize` applied.
    /// `--synthetic` ignores the capture sources and records a test tone.
    pub audio: AudioConfig,
    /// Windows virtual-key code of the save key.
    pub save_vk: u16,
    /// Play the save and error sounds.
    pub sound: bool,
    /// Sound volume, 0 to 100.
    pub volume: u8,
    /// Put each saved clip on the clipboard.
    pub clipboard: bool,
    /// Clip folder (absolute).
    pub out_dir: PathBuf,
    /// Clip index file (absolute).
    pub library_db: PathBuf,
    /// Test pattern and test tone instead of the screen and the audio.
    pub synthetic: bool,
    /// Save one clip this long after the buffer started (`--save-after`).
    pub save_after: Option<Duration>,
    /// Stop this long after the buffer started (`--run-for`).
    pub run_for: Option<Duration>,
}

/// `%APPDATA%\fn8\config.toml`, or `None` if `APPDATA` is not set.
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join(APP_DIR).join("config.toml"))
}

/// Reads the config file. A missing file gives the defaults.
pub fn load_config(path: Option<&Path>) -> anyhow::Result<Config> {
    let Some(path) = path else {
        return Ok(Config::default());
    };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            toml::from_str(&text).with_context(|| format!("cannot read {}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("cannot open {}", path.display())),
    }
}

/// The folder and the file name part for clips of `exe`: `Overwatch.exe` gives `Overwatch`.
pub fn game_name(exe: &str) -> String {
    let name = exe.trim();
    let split = name
        .len()
        .checked_sub(4)
        .and_then(|i| name.get(i..).map(|ext| (i, ext)));
    let stem = match split {
        Some((i, ext)) if i > 0 && ext.eq_ignore_ascii_case(".exe") => &name[..i],
        _ => name,
    };
    stem.to_string()
}

/// Combines the config and the flags. `env` reads an environment variable (`USERPROFILE`,
/// `LOCALAPPDATA`); `absolute` makes a path absolute.
pub fn resolve(
    config: &Config,
    args: &Args,
    env: impl Fn(&str) -> Option<PathBuf>,
    absolute: impl Fn(&Path) -> PathBuf,
) -> anyhow::Result<RunSettings> {
    let out_dir = match (&args.out_dir, &config.storage.folder) {
        (Some(dir), _) | (None, Some(dir)) => dir.clone(),
        (None, None) => env("USERPROFILE")
            .context("USERPROFILE is not set: give --out-dir")?
            .join("Videos")
            .join(APP_DIR),
    };
    let library_db = match &args.library_db {
        Some(path) => path.clone(),
        None => env("LOCALAPPDATA")
            .context("LOCALAPPDATA is not set: give --library-db")?
            .join(APP_DIR)
            .join("library.db"),
    };
    let mut audio = config.audio.clone();
    if let Some(mic) = args.mic {
        audio.microphone = mic;
    }
    if let Some(discord) = args.discord {
        audio.discord_voice = discord;
    }
    if let Some(normalize) = args.normalize {
        audio.normalize = normalize;
    }
    let limit_bytes = args.limit_bytes.unwrap_or(config.clip.limit_bytes);
    anyhow::ensure!(
        limit_bytes > 0,
        "clip.limit_bytes in the config must not be 0"
    );
    let seconds = args.seconds.unwrap_or(config.clip.seconds);
    anyhow::ensure!(
        (1..=crate::cli::MAX_SECONDS).contains(&seconds),
        "clip.seconds in the config must be 1 to {}",
        crate::cli::MAX_SECONDS
    );
    let mut games = config.games.clone();
    if let Some(exe) = &args.game
        && !games.allow.iter().any(|e| e.eq_ignore_ascii_case(exe))
    {
        games.allow.push(exe.clone());
    }
    Ok(RunSettings {
        games,
        capture_mode: args.capture.unwrap_or(config.capture.mode),
        capture_foreground: args.capture_foreground,
        seconds,
        limit_bytes,
        max_fps: config.capture.max_fps.clamp(1, 240),
        profile: config.clip.profile,
        cursor: config.capture.cursor,
        audio,
        save_vk: config.hotkey.save_vk,
        sound: config.confirm.sound && !args.no_sound,
        volume: config.confirm.volume.min(100),
        clipboard: config.clip.copy_to_clipboard && !args.no_clipboard,
        out_dir: absolute(&out_dir),
        library_db: absolute(&library_db),
        synthetic: args.synthetic,
        save_after: args.save_after,
        run_for: args.run_for,
    })
}

/// What a config reload must change in a running fn8 (`docs/PLAN.md` section 5.9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReloadPlan {
    /// The buffer must start again with new encoder settings: the clip length, the size
    /// limit, the profile, the frame rate, the cursor, the capture mode or the audio track
    /// (on, off or its bitrate) changed. The clips in the ring are lost.
    pub rebuild: bool,
    /// Only the audio sources changed (game or system audio, Discord voice, microphone, the
    /// microphone device): the audio capture starts again with them. The video ring stays.
    pub restart_audio: bool,
    /// The clip folder changed: the library index opens again with the new folder.
    pub reopen_library: bool,
    /// The save key changed.
    pub save_key: bool,
}

impl ReloadPlan {
    /// The changes from `old` to `new`.
    pub fn between(old: &RunSettings, new: &RunSettings) -> ReloadPlan {
        let track = |s: &RunSettings| match s.audio.source {
            AudioSource::Off => 0,
            _ => s.audio.bitrate,
        };
        let rebuild = old.seconds != new.seconds
            || old.limit_bytes != new.limit_bytes
            || old.profile != new.profile
            || old.max_fps != new.max_fps
            || old.cursor != new.cursor
            || old.capture_mode != new.capture_mode
            || track(old) != track(new);
        let sources_changed = old.audio.source != new.audio.source
            || old.audio.microphone != new.audio.microphone
            || old.audio.discord_voice != new.audio.discord_voice
            || old.audio.microphone_device != new.audio.microphone_device;
        ReloadPlan {
            rebuild,
            restart_audio: sources_changed && !rebuild,
            reopen_library: old.out_dir != new.out_dir,
            save_key: old.save_vk != new.save_vk,
        }
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::config::VK_F8;

    use super::*;

    fn env(name: &str) -> Option<PathBuf> {
        match name {
            "USERPROFILE" => Some(PathBuf::from(r"C:\Users\owner")),
            "LOCALAPPDATA" => Some(PathBuf::from(r"C:\Users\owner\AppData\Local")),
            _ => None,
        }
    }

    fn same(path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    #[test]
    fn defaults_follow_the_plan() {
        let s = resolve(&Config::default(), &Args::default(), env, same).unwrap();
        assert_eq!(s.out_dir, PathBuf::from(r"C:\Users\owner\Videos\fn8"));
        assert_eq!(
            s.library_db,
            PathBuf::from(r"C:\Users\owner\AppData\Local\fn8\library.db")
        );
        assert_eq!((s.seconds, s.limit_bytes), (30, 20_000_000));
        assert_eq!(s.save_vk, fn8_types::config::VK_F8);
        assert_eq!(s.audio, AudioConfig::default());
        assert_eq!(s.games, GamesConfig::default());
        assert_eq!(s.capture_mode, CaptureMode::Window);
        assert!(!s.capture_foreground);
        assert!(s.sound && s.clipboard);
    }

    #[test]
    fn flags_override_the_config() {
        let mut config = Config::default();
        config.clip.seconds = 60;
        config.storage.folder = Some(PathBuf::from(r"D:\clips"));
        let args = Args {
            game: Some("Overwatch.exe".into()),
            seconds: Some(15),
            limit_bytes: Some(50_000_000),
            no_sound: true,
            no_clipboard: true,
            mic: Some(false),
            ..Args::default()
        };
        let s = resolve(&config, &args, env, same).unwrap();
        assert_eq!((s.seconds, s.limit_bytes), (15, 50_000_000));
        assert_eq!(s.out_dir, PathBuf::from(r"D:\clips"));
        assert!(!s.audio.microphone);
        assert_eq!(s.games.allow, vec!["Overwatch.exe".to_string()]);
        assert!(!s.sound && !s.clipboard);
    }

    #[test]
    fn mic_flag_turns_the_microphone_on() {
        let mut config = Config::default();
        config.audio.microphone = false;
        let args = Args {
            mic: Some(true),
            ..Args::default()
        };
        assert!(resolve(&config, &args, env, same).unwrap().audio.microphone);
    }

    #[test]
    fn discord_flag_overrides_the_config() {
        let config = Config::default();
        assert!(config.audio.discord_voice);
        let args = Args {
            discord: Some(false),
            ..Args::default()
        };
        assert!(
            !resolve(&config, &args, env, same)
                .unwrap()
                .audio
                .discord_voice
        );
    }

    #[test]
    fn normalize_flag_overrides_the_config() {
        let mut config = Config::default();
        assert!(config.audio.normalize);
        let off = Args {
            normalize: Some(false),
            ..Args::default()
        };
        assert!(!resolve(&config, &off, env, same).unwrap().audio.normalize);

        config.audio.normalize = false;
        let on = Args {
            normalize: Some(true),
            ..Args::default()
        };
        assert!(resolve(&config, &on, env, same).unwrap().audio.normalize);
    }

    #[test]
    fn config_switches_stay_off_without_flags() {
        let mut config = Config::default();
        config.audio.source = AudioSource::Off;
        config.audio.microphone = false;
        config.clip.copy_to_clipboard = false;
        config.confirm.sound = false;
        let args = Args {
            game: Some("cs2.exe".into()),
            ..Args::default()
        };
        let s = resolve(&config, &args, env, same).unwrap();
        assert_eq!(s.audio.source, AudioSource::Off);
        assert!(!s.audio.microphone);
        assert!(!s.sound && !s.clipboard);
    }

    #[test]
    fn game_flag_joins_the_allow_list_once_and_capture_flag_overrides_the_mode() {
        let mut config = Config::default();
        config.games.allow = vec!["cs2.exe".into(), "OVERWATCH.EXE".into()];
        config.games.deny = vec!["chrome.exe".into()];
        config.capture.mode = CaptureMode::Window;
        let args = Args {
            game: Some("Overwatch.exe".into()),
            capture: Some(CaptureMode::Monitor),
            ..Args::default()
        };
        let s = resolve(&config, &args, env, same).unwrap();
        assert_eq!(s.games.allow, config.games.allow);
        assert_eq!(s.games.deny, config.games.deny);
        assert_eq!(s.capture_mode, CaptureMode::Monitor);

        let args = Args {
            game: Some("eldenring.exe".into()),
            ..Args::default()
        };
        let s = resolve(&config, &args, env, same).unwrap();
        assert_eq!(
            s.games.allow.last().map(String::as_str),
            Some("eldenring.exe")
        );
        assert_eq!(s.capture_mode, CaptureMode::Window);
    }

    #[test]
    fn game_name_strips_only_the_exe_extension() {
        assert_eq!(game_name("Overwatch.exe"), "Overwatch");
        assert_eq!(game_name("cs2.EXE"), "cs2");
        assert_eq!(game_name("game"), "game");
    }

    #[test]
    fn missing_config_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let config = load_config(Some(&dir.path().join("config.toml"))).unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn broken_config_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[clip]\nseconds = \"long\"\n").unwrap();
        assert!(load_config(Some(&path)).is_err());
    }

    fn settings(config: &Config) -> RunSettings {
        resolve(config, &Args::default(), env, same).unwrap()
    }

    #[test]
    fn reload_rebuilds_for_encoder_changes_only() {
        let old_config = Config::default();
        let old = settings(&old_config);
        assert_eq!(ReloadPlan::between(&old, &old), ReloadPlan::default());

        let changes: [fn(&mut Config); 8] = [
            |c| c.clip.seconds = 10,
            |c| c.clip.limit_bytes = 50_000_000,
            |c| c.clip.profile = EncodeProfile::Classic,
            |c| c.clip.profile = EncodeProfile::Sharp,
            |c| c.capture.max_fps = 30,
            |c| c.capture.cursor = false,
            |c| c.capture.mode = CaptureMode::Monitor,
            |c| c.audio.source = AudioSource::Off,
        ];
        for change in changes {
            let mut config = old_config.clone();
            change(&mut config);
            let plan = ReloadPlan::between(&old, &settings(&config));
            assert!(plan.rebuild, "{config:?}");
            assert!(!plan.restart_audio, "{config:?}");
        }
    }

    #[test]
    fn reload_restarts_only_the_audio_for_source_switches() {
        let old_config = Config::default();
        let old = settings(&old_config);
        let changes: [fn(&mut Config); 4] = [
            |c| c.audio.microphone = false,
            |c| c.audio.discord_voice = false,
            |c| c.audio.source = AudioSource::System,
            |c| c.audio.microphone_device = Some("{0.0.1.00000000}.{fn8-test-mic}".into()),
        ];
        for change in changes {
            let mut config = old_config.clone();
            change(&mut config);
            let plan = ReloadPlan::between(&old, &settings(&config));
            assert!(plan.restart_audio && !plan.rebuild, "{config:?}");
        }

        // Loudness, sound, clipboard and games apply without a restart of anything.
        let mut config = old_config.clone();
        config.audio.normalize = false;
        config.confirm.sound = false;
        config.clip.copy_to_clipboard = false;
        config.games.auto_arm = false;
        assert_eq!(
            ReloadPlan::between(&old, &settings(&config)),
            ReloadPlan::default()
        );

        config.hotkey.save_vk = VK_F8 + 1;
        config.storage.folder = Some(PathBuf::from(r"D:\clips"));
        let plan = ReloadPlan::between(&old, &settings(&config));
        assert!(plan.save_key && plan.reopen_library && !plan.rebuild);
    }
}
