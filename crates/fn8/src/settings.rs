//! The settings of one run: the config file values with the flags on top.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Context;
use fn8_types::config::{AudioConfig, Config};

use crate::cli::Args;

/// Folder name under `%APPDATA%` and `%LOCALAPPDATA%`.
const APP_DIR: &str = "fn8";

/// Clip folder name for a run without `--game`.
pub const DESKTOP_NAME: &str = "Desktop";

/// Latest `audio.normalize` resolved for the running process. Default `true` matches
/// [`AudioConfig::default`].
static RESOLVED_NORMALIZE: AtomicBool = AtomicBool::new(true);

/// Returns the resolved `audio.normalize` setting for [`crate::save::save_clip`].
#[cfg(windows)]
pub(crate) fn resolved_normalize() -> bool {
    RESOLVED_NORMALIZE.load(Ordering::Relaxed)
}

/// Everything one run of `fn8.exe` needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct RunSettings {
    /// Executable name of the game, from `--game`.
    pub game_exe: Option<String>,
    /// Name for the clip folder and file: the exe name without `.exe`, or `Desktop`.
    pub game_name: String,
    /// Clip length and ring length in seconds.
    pub seconds: u32,
    /// Size limit of a clip in bytes.
    pub limit_bytes: u64,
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
    #[cfg(not(test))]
    RESOLVED_NORMALIZE.store(audio.normalize, Ordering::Relaxed);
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
    Ok(RunSettings {
        game_name: args
            .game
            .as_deref()
            .map_or_else(|| DESKTOP_NAME.to_string(), game_name),
        game_exe: args.game.clone(),
        seconds,
        limit_bytes,
        max_fps: config.capture.max_fps.clamp(1, 240),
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

#[cfg(test)]
mod tests {
    use fn8_types::config::AudioSource;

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
        assert_eq!(s.game_name, DESKTOP_NAME);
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
        assert_eq!(s.game_name, "Overwatch");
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
}
