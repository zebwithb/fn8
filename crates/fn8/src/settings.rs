//! The settings of one run: the config file values with the flags on top.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use fn8_games::{Entry, paths};
use fn8_types::Ticks;
use fn8_types::config::{
    AudioConfig, AudioSource, BufferMode, CaptureMode, ClipEncode, Config, EncodeProfile,
    GameOverride, GamesConfig, HighlightsConfig, KeyChord, SizeRule,
};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::cli::Args;

/// Folder name under `%APPDATA%` and `%LOCALAPPDATA%`.
const APP_DIR: &str = "fn8";

/// Clip folder name for a buffer without a game (started from the tray).
pub const DESKTOP_NAME: &str = "Desktop";

/// Everything one run of `fn8.exe` needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct RunSettings {
    /// Game detection rules of the config. `--game` adds its exe to `allow`. A field of
    /// `overrides` that a flag sets (`--seconds`, `--mic`, `--discord`) is gone: the flag wins
    /// for each game.
    pub games: GamesConfig,
    /// Window or monitor capture: `capture.mode`, or `--capture`.
    pub capture_mode: CaptureMode,
    /// Arm on the window that has focus when fn8 starts, whatever it is (`--capture-foreground`).
    pub capture_foreground: bool,
    /// Record the desktop in `Auto` while no game runs: `capture.desktop`.
    pub desktop: bool,
    /// The mode that the recorder starts in: `capture.buffer_mode` (a reload does not change
    /// the running mode; only a request does).
    pub buffer_mode: BufferMode,
    /// Clip length and ring length in seconds.
    pub seconds: u32,
    /// The encode settings: [`Config::clip_encode`] after `--limit-mb`. The size rule, the
    /// frame rate, the resolution, the quality floor, the audio bitrate, the encoder speed and
    /// the GPU. With Advanced off they are the settings of earlier builds.
    pub encode: ClipEncode,
    /// Encoding profile of the clips: `clip.profile`. It picks the codec and the output order.
    pub profile: EncodeProfile,
    /// Capture the mouse cursor.
    pub cursor: bool,
    /// Audio settings of the config, with `--mic`, `--discord`, `--normalize` and `--balance`
    /// applied. A save reads `normalize` through `AudioConfig::loudness_step`.
    /// `--synthetic` ignores the capture sources and records a test tone. The recorder takes
    /// the AAC bitrate from `encode.audio_bitrate`, not from `audio.bitrate`.
    pub audio: AudioConfig,
    /// The save key with its modifiers (`hotkey.save_vk`, `hotkey.save_mods`).
    pub save_key: KeyChord,
    /// The long key (`hotkey.long_vk`, `hotkey.long_mods`), or `None` when it is off.
    pub long_key: Option<KeyChord>,
    /// Length of a clip of the long key in seconds (`clip.long_seconds`).
    pub long_seconds: u32,
    /// The mark key (`hotkey.bookmark_vk`, `hotkey.bookmark_mods`, WP-MD6), or `None` when it
    /// is off.
    pub bookmark_key: Option<KeyChord>,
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
    /// With `synthetic`: the test pattern is the kill feed of the synthetic video, and the
    /// buffer counts as the game `VALORANT` for the highlights (`--kill-feed`).
    pub kill_feed: bool,
    /// With `synthetic`: the test pattern shows the 2 parts of Overwatch 2 of the synthetic
    /// video, and the buffer counts as the game `Overwatch` for the highlights
    /// (`--overwatch`).
    pub overwatch: bool,
    /// With `synthetic`: the size of the synthetic video (`--synthetic-size`).
    pub synthetic_size: Option<(u32, u32)>,
    /// Save one clip this long after the buffer started (`--save-after`).
    pub save_after: Option<Duration>,
    /// Stop this long after the buffer started (`--run-for`).
    pub run_for: Option<Duration>,
    /// Settings > Highlights (`[highlights]`). A reload applies them at once: no new
    /// recorder ([`ReloadPlan::between`] does not read them).
    pub highlights: HighlightsConfig,
    /// An automatic save plays the save sound: `highlights.sound`, and no `--no-sound`.
    pub highlight_sound: bool,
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

/// Writes `mode` as `capture.buffer_mode` into the config file `path` and keeps every other
/// key, value, comment and the order of the file (`toml_edit`). A missing file gets a file
/// with this key only. The write goes to a temporary file first, then replaces the file, so
/// a reader never sees half a file.
pub fn save_buffer_mode(path: &Path, mode: BufferMode) -> anyhow::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot open {}", path.display())),
    };
    let mut doc: DocumentMut = text
        .parse()
        .with_context(|| format!("cannot read {}", path.display()))?;
    let capture = doc
        .entry("capture")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .context("capture in the config is not a table")?;
    let word = match mode {
        BufferMode::Off => "off",
        BufferMode::Auto => "auto",
        BufferMode::On => "on",
    };
    capture.insert("buffer_mode", value(word));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot make the folder {}", dir.display()))?;
    }
    let part = path.with_extension("toml.part");
    std::fs::write(&part, doc.to_string())
        .with_context(|| format!("cannot write {}", part.display()))?;
    std::fs::rename(&part, path).with_context(|| format!("cannot replace {}", path.display()))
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
    if let Some(balance) = args.balance {
        audio.balance = balance;
    }
    let mut config = config.clone();
    if let Some(limit) = args.limit_bytes {
        config.clip.limit_bytes = limit;
    }
    anyhow::ensure!(
        config.clip.limit_bytes > 0,
        "clip.limit_bytes in the config must not be 0"
    );
    let encode = config.clip_encode();
    let seconds = args.seconds.unwrap_or(config.clip.seconds);
    anyhow::ensure!(
        (1..=crate::cli::MAX_SECONDS).contains(&seconds),
        "clip.seconds in the config must be 1 to {}",
        crate::cli::MAX_SECONDS
    );
    let long_key = config.hotkey.long_chord();
    let long_seconds = config.clip.long_seconds;
    anyhow::ensure!(
        long_key.is_none() || (1..=crate::cli::MAX_SECONDS).contains(&long_seconds),
        "clip.long_seconds in the config must be 1 to {}",
        crate::cli::MAX_SECONDS
    );
    let mut games = config.games.clone();
    if let Some(exe) = &args.game
        && !games.allow.iter().any(|e| e.eq_ignore_ascii_case(exe))
    {
        games.allow.push(exe.clone());
    }
    for (key, own) in &mut games.overrides {
        if let Some(seconds) = own.clip_seconds {
            anyhow::ensure!(
                (1..=crate::cli::MAX_SECONDS).contains(&seconds),
                "games.overrides.\"{key}\".clip_seconds in the config must be 1 to {}",
                crate::cli::MAX_SECONDS
            );
        }
        if args.seconds.is_some() {
            own.clip_seconds = None;
        }
        if args.mic.is_some() {
            own.microphone = None;
        }
        if args.discord.is_some() {
            own.discord_voice = None;
        }
    }
    Ok(RunSettings {
        games,
        capture_mode: args.capture.unwrap_or(config.capture.mode),
        capture_foreground: args.capture_foreground,
        desktop: config.capture.desktop,
        buffer_mode: config.capture.buffer_mode,
        seconds,
        encode,
        profile: config.clip.profile,
        cursor: config.capture.cursor,
        audio,
        save_key: config.hotkey.save_chord(),
        long_key,
        long_seconds,
        bookmark_key: config.hotkey.bookmark_chord(),
        sound: config.confirm.sound && !args.no_sound,
        volume: config.confirm.volume.min(100),
        clipboard: config.clip.copy_to_clipboard && !args.no_clipboard,
        out_dir: absolute(&out_dir),
        library_db: absolute(&library_db),
        synthetic: args.synthetic,
        kill_feed: args.kill_feed,
        overwatch: args.overwatch,
        synthetic_size: args.synthetic_size,
        save_after: args.save_after,
        run_for: args.run_for,
        highlight_sound: config.highlights.sound && !args.no_sound,
        highlights: config.highlights.clone(),
    })
}

/// What a config reload must change in a running fn8 (`docs/PLAN.md` section 5.9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReloadPlan {
    /// The buffer must start again with new encoder settings: the clip length, the encode
    /// settings (size rule, frame rate, resolution, quality floor, speed, GPU, audio
    /// bitrate), the profile, the cursor, the capture mode or the audio track (on or off)
    /// changed. The clips in the ring are lost.
    pub rebuild: bool,
    /// Only the audio sources changed (game or system audio, Discord voice, music, microphone,
    /// the microphone device, the noise filter of the microphone): the audio capture starts
    /// again with them. The video ring stays.
    pub restart_audio: bool,
    /// The clip folder changed: the library index opens again with the new folder.
    pub reopen_library: bool,
    /// The save key, the long key, the push-to-talk key or the mark key changed: the listener
    /// gets the new keys.
    pub save_key: bool,
    /// The length that the packet ring keeps changed ([`RunSettings::ring_seconds`]): the
    /// long key went on or off, or its length changed. The running ring follows at once, no
    /// new recorder.
    pub ring_length: bool,
}

impl ReloadPlan {
    /// The changes from `old` to `new`.
    pub fn between(old: &RunSettings, new: &RunSettings) -> ReloadPlan {
        let track = |s: &RunSettings| s.audio.source != AudioSource::Off;
        let rebuild = old.seconds != new.seconds
            || old.encode != new.encode
            || old.profile != new.profile
            || old.cursor != new.cursor
            || old.capture_mode != new.capture_mode
            || track(old) != track(new);
        let sources_changed = old.audio.source != new.audio.source
            || old.audio.microphone != new.audio.microphone
            || old.audio.discord_voice != new.audio.discord_voice
            || old.audio.music != new.audio.music
            || old.audio.microphone_device != new.audio.microphone_device
            || old.audio.noise_suppression != new.audio.noise_suppression;
        ReloadPlan {
            rebuild,
            restart_audio: sources_changed && !rebuild,
            reopen_library: old.out_dir != new.out_dir,
            save_key: old.save_key != new.save_key
                || old.long_key != new.long_key
                || old.audio.talk_chord() != new.audio.talk_chord()
                || old.bookmark_key != new.bookmark_key,
            ring_length: old.ring_seconds() != new.ring_seconds(),
        }
    }
}

/// The size limit of `encode`, or `None` when its size rule has no limit (a fixed bitrate or
/// constant quality).
pub fn size_limit(encode: &ClipEncode) -> Option<u64> {
    match encode.size {
        SizeRule::Limit(bytes) => Some(bytes),
        SizeRule::Bitrate(_) | SizeRule::Quality(_) => None,
    }
}

/// The override for the program `exe` at `path` (`ArmedGame::exe`, `ArmedGame::path`): the
/// fields of each key of `overrides` that fits it, merged field by field. A key fits by the
/// rule of an entry of `games.allow` ([`Entry`]): a file name fits each program with that file
/// name (no case), an absolute path fits that program and each program below that folder; a
/// key of another form fits nothing. Each field comes from the most specific key that sets it:
/// the exact program path, then the file name, then the folders, the deepest first. A key
/// without a field shadows nothing. No fitting key: the empty override.
pub fn game_override(
    overrides: &BTreeMap<String, GameOverride>,
    exe: &str,
    path: &str,
) -> GameOverride {
    let path = paths::normalize(path);
    let exe = if exe.trim().is_empty() {
        paths::last_part(&path).to_owned()
    } else {
        exe.trim().to_lowercase()
    };
    // (2, _) the program itself, (1, _) its file name, (0, depth) a folder above it.
    let mut fitting: Vec<((u8, usize), &GameOverride)> = overrides
        .iter()
        .filter_map(|(key, own)| {
            let entry = Entry::new(key)?;
            if !entry.fits(&exe, &path) {
                return None;
            }
            let rank = match &entry {
                Entry::Path(program) if *program == path => (2, program.len()),
                Entry::Exe(_) => (1, 0),
                Entry::Path(folder) => (0, folder.len()),
            };
            Some((rank, own))
        })
        .collect();
    fitting.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
    let mut merged = GameOverride::default();
    for (_, own) in fitting {
        merged.clip_seconds = merged.clip_seconds.or(own.clip_seconds);
        merged.profile = merged.profile.or(own.profile);
        merged.microphone = merged.microphone.or(own.microphone);
        merged.discord_voice = merged.discord_voice.or(own.discord_voice);
    }
    merged
}

impl RunSettings {
    /// The size limit of a clip, or `None` when the size rule has no limit ([`size_limit`]).
    pub fn limit_bytes(&self) -> Option<u64> {
        size_limit(&self.encode)
    }

    /// The seconds of video that the packet ring keeps (before the margin of the highlights):
    /// the clip length, or the long length when a long key is set and its length is longer.
    /// The track ring (separate sound tracks) keeps the clip length only, so a long clip has
    /// the mixed sound only (WP-MD1: 300 s of 4 tracks of 16-bit PCM would add over 100 MB).
    pub fn ring_seconds(&self) -> u32 {
        match self.long_key {
            Some(_) => self.seconds.max(self.long_seconds),
            None => self.seconds,
        }
    }

    /// What the packet ring of a buffer with the clip length `seconds` keeps more than that
    /// length for the long key: the rest of [`RunSettings::ring_seconds`]. The recorder adds
    /// the margin of the highlights (`app`).
    pub fn long_margin(&self, seconds: u32) -> Ticks {
        Ticks::from_secs(i64::from(self.ring_seconds().saturating_sub(seconds)))
    }

    /// The size rule for the console, for example `limit 20 MB` or `quality 80, no size limit`.
    pub fn size_text(&self) -> String {
        match self.encode.size {
            SizeRule::Limit(bytes) => format!("limit {} MB", bytes as f64 / 1e6),
            SizeRule::Bitrate(bps) => {
                format!("bitrate {:.2} Mbps, no size limit", f64::from(bps) / 1e6)
            }
            SizeRule::Quality(q) => format!("quality {q}, no size limit"),
        }
    }

    /// The settings for the game with the program file name `exe` at `path`: these settings
    /// with the fields of its override ([`game_override`]) on top. The size limit and the
    /// Advanced settings stay global. The second value names each field that the override
    /// changed, for the log line of the arm (`clip 60 s`, `mic off`): empty when the game
    /// records with the global settings.
    pub fn for_game(&self, exe: &str, path: &str) -> (RunSettings, Vec<String>) {
        let mut out = self.clone();
        let mut changed = Vec::new();
        let own = game_override(&self.games.overrides, exe, path);
        let word = |on: bool| if on { "on" } else { "off" };
        if let Some(seconds) = own.clip_seconds
            && seconds != out.seconds
        {
            out.seconds = seconds;
            changed.push(format!("clip {seconds} s"));
        }
        if let Some(profile) = own.profile
            && profile != out.profile
        {
            out.profile = profile;
            changed.push(format!("profile {profile:?}"));
        }
        if let Some(on) = own.microphone
            && on != out.audio.microphone
        {
            out.audio.microphone = on;
            changed.push(format!("mic {}", word(on)));
        }
        if let Some(on) = own.discord_voice
            && on != out.audio.discord_voice
        {
            out.audio.discord_voice = on;
            changed.push(format!("Discord voice {}", word(on)));
        }
        (out, changed)
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::budget::Resolution;
    use fn8_types::config::{EncoderSpeed, MOD_CTRL, MOD_SHIFT, SizeMode, VK_F8};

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
        assert_eq!(
            (s.seconds, s.encode.size),
            (30, SizeRule::Limit(20_000_000))
        );
        assert_eq!(s.limit_bytes(), Some(20_000_000));
        assert_eq!(s.size_text(), "limit 20 MB");
        assert_eq!(s.save_key, KeyChord::new(VK_F8, 0));
        assert_eq!((s.long_key, s.long_seconds), (None, 120));
        assert_eq!(s.ring_seconds(), 30);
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
        assert_eq!(
            (s.seconds, s.encode.size),
            (15, SizeRule::Limit(50_000_000))
        );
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
        config.audio.normalize = true;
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

    /// `--balance` sets `audio.balance` for the run, with the rules of `--normalize`; with both
    /// on, the loudness step does not run (`AudioConfig::loudness_step`).
    #[test]
    fn balance_flag_overrides_the_config() {
        let mut config = Config::default();
        config.audio.balance = true;
        let off = Args {
            balance: Some(false),
            ..Args::default()
        };
        assert!(!resolve(&config, &off, env, same).unwrap().audio.balance);

        config.audio.balance = false;
        config.audio.normalize = true;
        let on = Args {
            balance: Some(true),
            ..Args::default()
        };
        let audio = resolve(&config, &on, env, same).unwrap().audio;
        assert!(audio.balance && audio.normalize);
        assert!(!audio.loudness_step());
        let neither = resolve(&config, &Args::default(), env, same).unwrap().audio;
        assert!(!neither.balance && neither.loudness_step());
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

        let changes: [fn(&mut Config); 12] = [
            |c| c.clip.seconds = 10,
            |c| c.clip.limit_bytes = 50_000_000,
            |c| c.clip.profile = EncodeProfile::Classic,
            |c| c.clip.profile = EncodeProfile::Sharp,
            |c| c.clip.resolution = Resolution::P1080,
            |c| c.capture.max_fps = 30,
            |c| c.capture.cursor = false,
            |c| c.capture.mode = CaptureMode::Monitor,
            |c| c.audio.source = AudioSource::Off,
            |c| {
                c.advanced.enabled = true;
                c.advanced.size_mode = SizeMode::Quality;
            },
            |c| {
                c.advanced.enabled = true;
                c.advanced.gpu = Some("AMD Radeon RX 7800 XT".into());
            },
            |c| {
                c.advanced.enabled = true;
                c.audio.bitrate = 192_000;
            },
        ];
        for change in changes {
            let mut config = old_config.clone();
            change(&mut config);
            let plan = ReloadPlan::between(&old, &settings(&config));
            assert!(plan.rebuild, "{config:?}");
            assert!(!plan.restart_audio, "{config:?}");
        }
        // Advanced values that Advanced mode hides change nothing.
        let mut config = old_config.clone();
        config.advanced.size_mode = SizeMode::Quality;
        config.advanced.encoder_speed = EncoderSpeed::Slow;
        config.capture.max_fps = 144;
        config.audio.bitrate = 320_000;
        assert_eq!(
            ReloadPlan::between(&old, &settings(&config)),
            ReloadPlan::default()
        );
    }

    #[test]
    fn run_settings_take_the_encode_settings_of_the_advanced_rule() {
        // Advanced off: the settings of earlier builds, whatever the hidden values are.
        let mut config = Config::default();
        config.clip.limit_bytes = 1_000_000_000;
        config.capture.max_fps = 144;
        config.audio.bitrate = 192_000;
        config.advanced.size_mode = SizeMode::Quality;
        config.advanced.encoder_speed = EncoderSpeed::Fast;
        config.advanced.gpu = Some("AMD Radeon RX 7800 XT".into());
        let off = settings(&config);
        assert_eq!(off.encode, config.clip_encode());
        assert_eq!(off.encode.size, SizeRule::Limit(50_000_000));
        assert_eq!(off.encode.rule.max_fps, 60);
        assert_eq!(
            off.encode.audio_bitrate,
            fn8_types::budget::DEFAULT_AUDIO_BITRATE
        );
        assert_eq!(off.encode.speed, EncoderSpeed::Balanced);
        assert_eq!(off.encode.gpu, None);
        assert_eq!(off.limit_bytes(), Some(50_000_000));
        // `--limit-mb` follows the same rule.
        let flagged = resolve(
            &config,
            &Args {
                limit_bytes: Some(200_000_000),
                ..Args::default()
            },
            env,
            same,
        )
        .unwrap();
        assert_eq!(flagged.encode.size, SizeRule::Limit(50_000_000));

        // Advanced on: every advanced value reaches the recorder.
        config.advanced.enabled = true;
        let on = settings(&config);
        assert_eq!(on.encode, config.clip_encode());
        assert_eq!(on.encode.size, SizeRule::Quality(80));
        assert_eq!(on.encode.rule.max_fps, 144);
        assert_eq!(on.encode.audio_bitrate, 192_000);
        assert_eq!(on.encode.speed, EncoderSpeed::Fast);
        assert_eq!(on.encode.gpu.as_deref(), Some("AMD Radeon RX 7800 XT"));
        assert_eq!(on.limit_bytes(), None);
        assert_eq!(on.size_text(), "quality 80, no size limit");

        config.advanced.size_mode = SizeMode::Limit;
        let big = settings(&config);
        assert_eq!(big.encode.size, SizeRule::Limit(1_000_000_000));
        assert_eq!(big.size_text(), "limit 1000 MB");
        config.advanced.size_mode = SizeMode::Bitrate;
        assert_eq!(
            settings(&config).size_text(),
            "bitrate 20.00 Mbps, no size limit"
        );
    }

    #[test]
    fn reload_restarts_only_the_audio_for_source_switches() {
        let old_config = Config::default();
        let old = settings(&old_config);
        let changes: [fn(&mut Config); 6] = [
            |c| c.audio.microphone = false,
            |c| c.audio.discord_voice = false,
            |c| c.audio.music = false,
            |c| c.audio.source = AudioSource::System,
            |c| c.audio.microphone_device = Some("{0.0.1.00000000}.{fn8-test-mic}".into()),
            |c| c.audio.noise_suppression = true,
        ];
        for change in changes {
            let mut config = old_config.clone();
            change(&mut config);
            let plan = ReloadPlan::between(&old, &settings(&config));
            assert!(plan.restart_audio && !plan.rebuild, "{config:?}");
        }

        // Loudness, Balance, sound, clipboard, games and the buffer rules apply without a
        // restart of anything (the buffer rules through the game controller).
        let mut config = old_config.clone();
        config.audio.normalize = !config.audio.normalize;
        config.audio.balance = !config.audio.balance;
        config.confirm.sound = false;
        config.clip.copy_to_clipboard = false;
        config.games.auto_arm = false;
        config.capture.desktop = true;
        assert_eq!(
            ReloadPlan::between(&old, &settings(&config)),
            ReloadPlan::default()
        );

        config.hotkey.save_vk = VK_F8 + 1;
        config.storage.folder = Some(PathBuf::from(r"D:\clips"));
        let plan = ReloadPlan::between(&old, &settings(&config));
        assert!(plan.save_key && plan.reopen_library && !plan.rebuild && !plan.ring_length);
    }

    /// WP-MD5: push-to-talk applies at once, without a new recorder and without an audio
    /// restart (the running capture reads the switch); the listener gets the new key.
    #[test]
    fn push_to_talk_changes_only_the_keys() {
        let old_config = Config::default();
        let old = settings(&old_config);
        let mut config = old_config.clone();
        config.audio.push_to_talk_vk = 0x56;
        let on = settings(&config);
        assert_eq!(on.audio.talk_chord(), Some(KeyChord::new(0x56, 0)));
        let expected = ReloadPlan {
            save_key: true,
            ..ReloadPlan::default()
        };
        assert_eq!(ReloadPlan::between(&old, &on), expected);
        config.audio.push_to_talk_mods = MOD_SHIFT;
        assert_eq!(ReloadPlan::between(&on, &settings(&config)), expected);
        assert_eq!(ReloadPlan::between(&on, &old), expected);
    }

    /// WP-MD1: the ring length follows the long key. A long key, its length and the
    /// modifiers of the save key apply without a new recorder; the long key and its length
    /// change the length of the ring, the save key does not.
    #[test]
    fn the_ring_length_follows_the_long_key() {
        let old_config = Config::default();
        let old = settings(&old_config);

        // Ctrl+F8 as the save key: a new key, the same ring.
        let mut config = old_config.clone();
        config.hotkey.save_mods = MOD_CTRL;
        let new = settings(&config);
        assert_eq!(new.save_key.label(), "Ctrl+F8");
        let plan = ReloadPlan::between(&old, &new);
        assert!(
            plan.save_key && !plan.ring_length && !plan.rebuild,
            "{plan:?}"
        );

        // A long key with the default length: the ring keeps 120 s.
        config.hotkey.long_vk = 0x78;
        config.hotkey.long_mods = MOD_SHIFT;
        let long = settings(&config);
        assert_eq!(long.long_key, Some(KeyChord::new(0x78, MOD_SHIFT)));
        assert_eq!(long.ring_seconds(), 120);
        let plan = ReloadPlan::between(&new, &long);
        assert!(
            plan.save_key && plan.ring_length && !plan.rebuild,
            "{plan:?}"
        );

        // 5 minutes: 300 s. A clip length above the long length keeps its own length.
        config.clip.long_seconds = 300;
        let five = settings(&config);
        assert_eq!(five.ring_seconds(), 300);
        let plan = ReloadPlan::between(&long, &five);
        assert!(
            plan.ring_length && !plan.save_key && !plan.rebuild,
            "{plan:?}"
        );
        config.clip.seconds = 400;
        assert_eq!(settings(&config).ring_seconds(), 400);

        // The long key off: back to the clip length, whatever `long_seconds` is.
        config.clip.seconds = 30;
        config.hotkey.long_vk = 0;
        let off = settings(&config);
        assert_eq!((off.long_key, off.ring_seconds()), (None, 30));
        assert!(ReloadPlan::between(&five, &off).ring_length);

        // A bad length fails only while a long key is set.
        config.clip.long_seconds = 0;
        assert!(resolve(&config, &Args::default(), env, same).is_ok());
        config.hotkey.long_vk = 0x78;
        assert!(resolve(&config, &Args::default(), env, same).is_err());
    }

    /// WP-MD6: a mark key goes to the listener at a reload (`save_key`), and changes no ring
    /// length and no recorder: a press writes nothing to the ring.
    #[test]
    fn the_mark_key_reloads_the_keys_only() {
        let mut config = Config::default();
        let old = settings(&config);
        assert_eq!(old.bookmark_key, None);
        config.hotkey.bookmark_vk = 0x79;
        config.hotkey.bookmark_mods = MOD_SHIFT;
        let new = settings(&config);
        assert_eq!(new.bookmark_key, Some(KeyChord::new(0x79, MOD_SHIFT)));
        assert_eq!(new.ring_seconds(), old.ring_seconds());
        let plan = ReloadPlan::between(&old, &new);
        assert!(
            plan.save_key && !plan.ring_length && !plan.rebuild && !plan.restart_audio,
            "{plan:?}"
        );
    }

    /// WP-AC7, test 6: a change of each field of `[highlights]` makes no new recorder, no
    /// audio restart, no new library and no new save key. The settings take the new values.
    #[test]
    fn a_change_of_each_field_of_highlights_makes_no_new_recorder() {
        let old_config = Config::default();
        let old = settings(&old_config);
        let changes: [fn(&mut Config); 9] = [
            |c| c.highlights.enabled = true,
            |c| c.highlights.kill = true,
            |c| c.highlights.multi_kill = false,
            |c| c.highlights.ace = false,
            |c| c.highlights.clutch = false,
            |c| c.highlights.death = true,
            |c| c.highlights.cap_bytes = 2_000_000_000,
            |c| c.highlights.sound = true,
            |c| c.highlights.games_off = vec!["VALORANT".into()],
        ];
        for change in changes {
            let mut config = old_config.clone();
            change(&mut config);
            let new = settings(&config);
            assert_ne!(new.highlights, old.highlights);
            assert_eq!(
                ReloadPlan::between(&old, &new),
                ReloadPlan::default(),
                "{:?}",
                config.highlights
            );
        }
        // The sound of an automatic save follows `--no-sound` too.
        let mut config = old_config.clone();
        config.highlights.sound = true;
        assert!(settings(&config).highlight_sound);
        let quiet = Args {
            no_sound: true,
            ..Args::default()
        };
        assert!(!resolve(&config, &quiet, env, same).unwrap().highlight_sound);
    }

    /// WP-R3, the first write of the mode into an older config: a config of an earlier build
    /// (no `buffer_mode`, the old key `auto_buffer`, other values not at their defaults, comments and
    /// an unknown key) reads as `Auto`. The write of `Off` keeps each other value, the
    /// comments and the unknown key, and the file reads back with the new mode only.
    #[test]
    fn the_first_write_of_the_mode_keeps_every_other_value() {
        let old = "# Sam's settings\n\
            start_with_windows = true\n\
            [clip]\nseconds = 45\nlimit_bytes = 50000000\nprofile = \"sharp\"\n\
            [capture]\nmode = \"monitor\" # my choice\nmax_fps = 30\ncursor = false\n\
            auto_buffer = false\ndesktop = true\n\
            [audio]\nmicrophone = false\nmusic = false\n\
            [hotkey]\nsave_vk = 120\n\
            [games]\nauto_arm = false\nallow = [\"celeste.exe\"]\n\
            [future]\nunknown = 7\n";
        let before: Config = toml::from_str(old).unwrap();
        assert_eq!(before.capture.buffer_mode, BufferMode::Auto);
        assert!(before.capture.desktop);
        assert_ne!(before, Config::default());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fn8").join("config.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, old).unwrap();
        save_buffer_mode(&path, BufferMode::Off).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        let after = load_config(Some(&path)).unwrap();
        let mut expected = before.clone();
        expected.capture.buffer_mode = BufferMode::Off;
        assert_eq!(after, expected);
        for kept in ["# Sam's settings", "# my choice", "[future]", "unknown = 7"] {
            assert!(text.contains(kept), "{kept} is gone: {text}");
        }
        assert_eq!(settings(&after).buffer_mode, BufferMode::Off);

        // A second write changes the one key; a missing file gets that key only.
        save_buffer_mode(&path, BufferMode::On).unwrap();
        expected.capture.buffer_mode = BufferMode::On;
        assert_eq!(load_config(Some(&path)).unwrap(), expected);
        assert!(!path.with_extension("toml.part").exists());
        let new = dir.path().join("new").join("config.toml");
        save_buffer_mode(&new, BufferMode::Off).unwrap();
        let fresh = load_config(Some(&new)).unwrap();
        assert_eq!(fresh.capture.buffer_mode, BufferMode::Off);
        let mut defaults = Config::default();
        defaults.capture.buffer_mode = BufferMode::Off;
        assert_eq!(fresh, defaults);
    }

    const HADES: &str = r"D:\SteamLibrary\steamapps\common\Hades II\Hades2.exe";
    const HADES_FOLDER: &str = r"D:\SteamLibrary\steamapps\common\Hades II";
    const CS2: &str = r"D:\SteamLibrary\steamapps\common\Counter-Strike 2\game\bin\win64\cs2.exe";

    fn seconds_of(seconds: u32) -> GameOverride {
        GameOverride {
            clip_seconds: Some(seconds),
            ..GameOverride::default()
        }
    }

    /// WP-MD7: a game with no override records with the global settings. A partial override
    /// changes only its fields, and the line of the arm names only the fields that differ.
    /// After a reset (the key is gone) the game records with the global settings again.
    #[test]
    fn a_game_override_replaces_only_its_fields() {
        let mut config = Config::default();
        let global = settings(&config);
        assert_eq!(
            global.for_game("Hades2.exe", HADES),
            (global.clone(), Vec::<String>::new())
        );

        config.games.overrides.insert(
            HADES_FOLDER.into(),
            GameOverride {
                clip_seconds: Some(90),
                microphone: Some(false),
                ..GameOverride::default()
            },
        );
        let s = settings(&config);
        let (hades, changed) = s.for_game("Hades2.exe", HADES);
        assert_eq!(changed, ["clip 90 s", "mic off"]);
        let mut expected = s.clone();
        expected.seconds = 90;
        expected.audio.microphone = false;
        assert_eq!(hades, expected);
        assert_eq!(
            hades.limit_bytes(),
            Some(20_000_000),
            "the limit stays global"
        );
        assert_eq!(
            s.for_game("cs2.exe", CS2),
            (s.clone(), Vec::<String>::new())
        );

        // A field with the global value changes nothing, so the line does not name it.
        let hades_own = config.games.overrides.get_mut(HADES_FOLDER).unwrap();
        hades_own.profile = Some(EncodeProfile::Fluid);
        hades_own.discord_voice = Some(true);
        assert_eq!(
            settings(&config).for_game("Hades2.exe", HADES).1,
            ["clip 90 s", "mic off"]
        );

        config.games.overrides.clear();
        let reset = settings(&config);
        assert_eq!(reset.for_game("Hades2.exe", HADES).0, reset);
    }

    /// WP-MD7: a key fits like an entry of `games.allow`. A file name (no case) wins over a
    /// folder, the deepest folder wins over a folder above it, a folder fits at a folder border
    /// only, and a relative path fits nothing.
    #[test]
    fn the_key_of_a_game_override_fits_like_an_entry_of_allow() {
        let mut map = BTreeMap::new();
        map.insert("HADES2.EXE".to_string(), seconds_of(15));
        map.insert(
            r"d:/steamlibrary/steamapps/common".to_string(),
            seconds_of(45),
        );
        map.insert(HADES_FOLDER.to_string(), seconds_of(60));
        map.insert(r"Games\Hades II".to_string(), seconds_of(99));
        let seconds = |exe: &str, path: &str| game_override(&map, exe, path).clip_seconds;
        assert_eq!(seconds("hades2.exe", HADES), Some(15));
        assert_eq!(
            seconds("", HADES),
            Some(15),
            "no file name: the last part of the path"
        );
        let tool = r"D:\SteamLibrary\steamapps\common\Hades II\tools\Launcher.exe";
        assert_eq!(seconds("Launcher.exe", tool), Some(60));
        assert_eq!(seconds("cs2.exe", CS2), Some(45));
        let demo = r"D:\SteamLibrary\steamapps\common\Hades II Demo\Demo.exe";
        assert_eq!(seconds("Demo.exe", demo), Some(45));
        assert_eq!(
            seconds("Celeste.exe", r"E:\Games\Celeste\Celeste.exe"),
            None
        );
    }

    /// WP-MD7: the keys that fit one game merge field by field. A folder key with the length
    /// and a file-name key with the microphone give both. For the same field the full program
    /// path beats the file name, and the file name beats a folder. A key with no field (an
    /// empty override) shadows nothing.
    #[test]
    fn the_keys_of_one_game_merge_field_by_field() {
        let mut map = BTreeMap::new();
        map.insert(HADES_FOLDER.to_string(), seconds_of(90));
        map.insert(
            "hades2.exe".to_string(),
            GameOverride {
                microphone: Some(false),
                clip_seconds: Some(45),
                ..GameOverride::default()
            },
        );
        let both = game_override(&map, "Hades2.exe", HADES);
        assert_eq!(
            (both.clip_seconds, both.microphone),
            (Some(45), Some(false))
        );
        map.get_mut("hades2.exe").unwrap().clip_seconds = None;
        let both = game_override(&map, "Hades2.exe", HADES);
        assert_eq!(
            both,
            GameOverride {
                clip_seconds: Some(90),
                microphone: Some(false),
                ..GameOverride::default()
            }
        );

        map.insert(
            HADES.to_lowercase().replace('\\', "/"),
            GameOverride {
                microphone: Some(true),
                ..GameOverride::default()
            },
        );
        let program = game_override(&map, "Hades2.exe", HADES);
        assert_eq!(
            (program.clip_seconds, program.microphone),
            (Some(90), Some(true)),
            "the full path beats the file name"
        );

        let mut shadow = BTreeMap::new();
        shadow.insert(HADES_FOLDER.to_string(), seconds_of(60));
        shadow.insert(HADES.to_string(), GameOverride::default());
        shadow.insert("hades2.exe".to_string(), GameOverride::default());
        assert_eq!(
            game_override(&shadow, "Hades2.exe", HADES).clip_seconds,
            Some(60)
        );
        assert_eq!(
            game_override(&BTreeMap::new(), "Hades2.exe", HADES),
            GameOverride::default()
        );
    }

    /// WP-MD7: a flag wins over the override of each game. A bad length in an override fails
    /// the config, as a bad `clip.seconds` does.
    #[test]
    fn flags_win_over_a_game_override_and_a_bad_length_fails() {
        let mut config = Config::default();
        config.games.overrides.insert(
            "cs2.exe".into(),
            GameOverride {
                clip_seconds: Some(90),
                profile: Some(EncodeProfile::Sharp),
                microphone: Some(false),
                discord_voice: Some(false),
            },
        );
        let args = Args {
            seconds: Some(20),
            mic: Some(true),
            ..Args::default()
        };
        let s = resolve(&config, &args, env, same).unwrap();
        let (cs2, changed) = s.for_game("cs2.exe", CS2);
        assert_eq!(
            (
                cs2.seconds,
                cs2.profile,
                cs2.audio.microphone,
                cs2.audio.discord_voice
            ),
            (20, EncodeProfile::Sharp, true, false)
        );
        assert_eq!(changed, ["profile Sharp", "Discord voice off"]);

        for bad in [0, crate::cli::MAX_SECONDS + 1] {
            config
                .games
                .overrides
                .get_mut("cs2.exe")
                .unwrap()
                .clip_seconds = Some(bad);
            let err = resolve(&config, &Args::default(), env, same).unwrap_err();
            assert!(
                format!("{err:#}").contains("games.overrides.\"cs2.exe\".clip_seconds"),
                "{err:#}"
            );
        }
    }

    /// WP-MD7, the behavior of a reload: the recorder compares the settings of the armed game
    /// before and after (`LiveController::reload`). A change of the override of the armed
    /// game plans like the same change of the global setting: a new length starts the buffer
    /// again (after a running save, so a clip that saves keeps its length), a new microphone
    /// restarts only the audio. A change of the override of another game changes nothing now,
    /// and the next arm of that game takes it.
    #[test]
    fn a_reload_with_a_changed_override_plans_like_a_global_change() {
        let mut config = Config::default();
        config
            .games
            .overrides
            .insert(HADES_FOLDER.into(), seconds_of(60));
        let running = settings(&config).for_game("Hades2.exe", HADES).0;
        assert_eq!(running.seconds, 60);

        let mut other = config.clone();
        other
            .games
            .overrides
            .insert("cs2.exe".into(), seconds_of(120));
        let global = settings(&other);
        let same_game = global.for_game("Hades2.exe", HADES).0;
        assert_eq!(
            ReloadPlan::between(&running, &same_game),
            ReloadPlan::default()
        );
        assert_eq!(same_game.seconds, 60);
        assert_eq!(global.for_game("cs2.exe", CS2).0.seconds, 120);

        let mut longer = config.clone();
        longer
            .games
            .overrides
            .insert(HADES_FOLDER.into(), seconds_of(90));
        let plan =
            ReloadPlan::between(&running, &settings(&longer).for_game("Hades2.exe", HADES).0);
        assert!(plan.rebuild && plan.ring_length, "{plan:?}");

        let mut quiet = config.clone();
        quiet
            .games
            .overrides
            .get_mut(HADES_FOLDER)
            .unwrap()
            .microphone = Some(false);
        let plan = ReloadPlan::between(&running, &settings(&quiet).for_game("Hades2.exe", HADES).0);
        assert!(plan.restart_audio && !plan.rebuild, "{plan:?}");

        let mut reset = config.clone();
        reset.games.overrides.clear();
        let back = settings(&reset).for_game("Hades2.exe", HADES).0;
        assert_eq!(back.seconds, 30);
        assert!(ReloadPlan::between(&running, &back).rebuild);
    }
}
