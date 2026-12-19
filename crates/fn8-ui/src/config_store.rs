//! Read and write `config.toml` with `toml_edit`. Writes keep comments,
//! formatting and unknown keys.

use std::fs;
use std::path::Path;

use fn8_types::config::{
    AdvancedConfig, AudioConfig, CaptureConfig, ClipConfig, Config, ConfirmConfig, GamesConfig,
    HighlightsConfig, HotkeyConfig, StorageConfig, SubtitlesConfig, UiConfig, UpdatesConfig,
};
use serde::Serialize;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use crate::error::BackendError;

/// Parse a [`Config`] from TOML text. Missing fields get their defaults.
pub fn parse_config(toml_text: &str) -> Result<Config, BackendError> {
    toml::from_str::<Config>(toml_text).map_err(|err| BackendError::Config(err.to_string()))
}

/// Return `existing_toml` with every [`Config`] field set from `config`.
///
/// Comments, key order, formatting and keys that `Config` does not know stay
/// as they are. A `None` field removes its key.
pub fn update_config_toml(existing_toml: &str, config: &Config) -> Result<String, BackendError> {
    let mut doc: DocumentMut = existing_toml
        .parse()
        .map_err(|err: toml_edit::TomlError| BackendError::Config(err.to_string()))?;

    // Full destructuring: a new field in `fn8-types` is a compile error here
    // until this function writes it.
    let Config {
        clip,
        capture,
        audio,
        hotkey,
        confirm,
        storage,
        games,
        ui,
        updates,
        advanced,
        subtitles,
        highlights,
        start_with_windows,
    } = config;
    let root = doc.as_table_mut();
    set(
        root,
        "start_with_windows",
        Some(edit_value(start_with_windows)?),
    );

    let ClipConfig {
        seconds,
        limit_bytes,
        profile,
        copy_to_clipboard,
        resolution,
        long_seconds,
    } = clip;
    let t = section(root, "clip");
    set(t, "seconds", Some(edit_value(seconds)?));
    set(t, "limit_bytes", Some(edit_value(limit_bytes)?));
    set(t, "profile", Some(edit_value(profile)?));
    // `clip.codec` of earlier builds: the profile replaces it.
    set(t, "codec", None);
    set(t, "copy_to_clipboard", Some(edit_value(copy_to_clipboard)?));
    set(t, "resolution", Some(edit_value(resolution)?));
    set(t, "long_seconds", Some(edit_value(long_seconds)?));

    let CaptureConfig {
        mode,
        max_fps,
        cursor,
        desktop,
        // The recorder owns `capture.buffer_mode` (it writes each mode that the user selects):
        // the app never writes it, so a stale value in the app cannot undo a tray click.
        buffer_mode: _,
    } = capture;
    let t = section(root, "capture");
    set(t, "mode", Some(edit_value(mode)?));
    set(t, "max_fps", Some(edit_value(max_fps)?));
    set(t, "cursor", Some(edit_value(cursor)?));
    // `capture.auto_buffer` (`Follow games`) of earlier builds: the 3 cells replace it.
    set(t, "auto_buffer", None);
    set(t, "desktop", Some(edit_value(desktop)?));

    let AudioConfig {
        source,
        microphone,
        microphone_device,
        discord_voice,
        music,
        bitrate,
        normalize,
        balance,
        noise_suppression,
        push_to_talk_vk,
        push_to_talk_mods,
    } = audio;
    let t = section(root, "audio");
    set(t, "source", Some(edit_value(source)?));
    set(t, "microphone", Some(edit_value(microphone)?));
    set(
        t,
        "microphone_device",
        microphone_device.as_ref().map(edit_value).transpose()?,
    );
    set(t, "discord_voice", Some(edit_value(discord_voice)?));
    set(t, "music", Some(edit_value(music)?));
    set(t, "bitrate", Some(edit_value(bitrate)?));
    set(t, "normalize", Some(edit_value(normalize)?));
    set(t, "balance", Some(edit_value(balance)?));
    set(t, "noise_suppression", Some(edit_value(noise_suppression)?));
    set(t, "push_to_talk_vk", Some(edit_value(push_to_talk_vk)?));
    set(t, "push_to_talk_mods", Some(edit_value(push_to_talk_mods)?));

    let HotkeyConfig {
        save_vk,
        save_mods,
        long_vk,
        long_mods,
        bookmark_vk,
        bookmark_mods,
    } = hotkey;
    let t = section(root, "hotkey");
    set(t, "save_vk", Some(edit_value(save_vk)?));
    set(t, "save_mods", Some(edit_value(save_mods)?));
    set(t, "long_vk", Some(edit_value(long_vk)?));
    set(t, "long_mods", Some(edit_value(long_mods)?));
    set(t, "bookmark_vk", Some(edit_value(bookmark_vk)?));
    set(t, "bookmark_mods", Some(edit_value(bookmark_mods)?));

    let ConfirmConfig { sound, volume } = confirm;
    let t = section(root, "confirm");
    set(t, "sound", Some(edit_value(sound)?));
    set(t, "volume", Some(edit_value(volume)?));

    let StorageConfig { folder, cap_bytes } = storage;
    let t = section(root, "storage");
    set(t, "folder", folder.as_ref().map(edit_value).transpose()?);
    set(
        t,
        "cap_bytes",
        cap_bytes.as_ref().map(edit_value).transpose()?,
    );

    let GamesConfig {
        auto_arm,
        allow,
        deny,
        folders,
        overrides,
    } = games;
    let t = section(root, "games");
    set(t, "auto_arm", Some(edit_value(auto_arm)?));
    set(t, "allow", Some(edit_value(allow)?));
    set(t, "deny", Some(edit_value(deny)?));
    set(t, "folders", Some(edit_value(folders)?));
    // No override: no key, so a file of an earlier build gets no new key.
    set(
        t,
        "overrides",
        (!overrides.is_empty())
            .then(|| edit_value(overrides))
            .transpose()?,
    );

    let UiConfig {
        theme,
        motion,
        preview,
        wait_for_game,
        subtitle_style,
        subtitles_workspace,
    } = ui;
    let t = section(root, "ui");
    set(t, "theme", Some(edit_value(theme)?));
    set(t, "motion", Some(edit_value(motion)?));
    set(t, "preview", Some(edit_value(preview)?));
    set(t, "wait_for_game", Some(edit_value(wait_for_game)?));
    set(
        t,
        "subtitle_style",
        subtitle_style.as_ref().map(edit_value).transpose()?,
    );
    set(
        t,
        "subtitles_workspace",
        Some(edit_value(subtitles_workspace)?),
    );

    let SubtitlesConfig {
        auto,
        remember_voices,
        own_name,
    } = subtitles;
    let t = section(root, "subtitles");
    set(t, "auto", Some(edit_value(auto)?));
    set(t, "remember_voices", Some(edit_value(remember_voices)?));
    set(t, "own_name", Some(edit_value(own_name)?));
    // `subtitles.language` of earlier builds: Parakeet finds the language by itself.
    set(t, "language", None);

    let HighlightsConfig {
        enabled,
        kill,
        multi_kill,
        ace,
        clutch,
        death,
        cap_bytes,
        sound,
        games_off,
    } = highlights;
    let t = section(root, "highlights");
    set(t, "enabled", Some(edit_value(enabled)?));
    set(t, "kill", Some(edit_value(kill)?));
    set(t, "multi_kill", Some(edit_value(multi_kill)?));
    set(t, "ace", Some(edit_value(ace)?));
    set(t, "clutch", Some(edit_value(clutch)?));
    set(t, "death", Some(edit_value(death)?));
    set(t, "cap_bytes", Some(edit_value(cap_bytes)?));
    set(t, "sound", Some(edit_value(sound)?));
    set(t, "games_off", Some(edit_value(games_off)?));

    let UpdatesConfig { check_online } = updates;
    let t = section(root, "updates");
    set(t, "check_online", Some(edit_value(check_online)?));

    let AdvancedConfig {
        enabled,
        size_mode,
        video_bitrate,
        quality,
        min_bits_per_pixel,
        encoder_speed,
        gpu,
    } = advanced;
    let t = section(root, "advanced");
    set(t, "enabled", Some(edit_value(enabled)?));
    set(t, "size_mode", Some(edit_value(size_mode)?));
    set(t, "video_bitrate", Some(edit_value(video_bitrate)?));
    set(t, "quality", Some(edit_value(quality)?));
    set(
        t,
        "min_bits_per_pixel",
        min_bits_per_pixel.as_ref().map(edit_value).transpose()?,
    );
    set(t, "encoder_speed", Some(edit_value(encoder_speed)?));
    set(t, "gpu", gpu.as_ref().map(edit_value).transpose()?);

    Ok(doc.to_string())
}

/// Read [`Config`] from `path`. A missing file gives [`Config::default`].
pub fn read_config_file(path: &Path) -> Result<Config, BackendError> {
    match fs::read_to_string(path) {
        Ok(text) => parse_config(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(err) => Err(err.into()),
    }
}

/// Write `config` to `path` with [`update_config_toml`] and return the new text.
///
/// The text goes to `<path>.part` first and then replaces `path`, so a crash
/// never leaves a half-written config.
pub fn write_config_file(path: &Path, config: &Config) -> Result<String, BackendError> {
    let existing = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.into()),
    };
    let updated = update_config_toml(&existing, config)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("toml.part");
    fs::write(&tmp_path, &updated)?;
    fs::rename(&tmp_path, path)?;
    Ok(updated)
}

/// The table `name` under `root`. Creates it when it is missing. Accepts
/// both `[name]` tables and inline tables.
fn section<'a>(root: &'a mut Table, name: &str) -> &'a mut dyn TableLike {
    let item = root
        .entry(name)
        .or_insert_with(|| Item::Table(Table::new()));
    if !item.is_table_like() {
        *item = Item::Table(Table::new());
    }
    item.as_table_like_mut().expect("item is a table")
}

/// Set `key` to `value` and keep the comments and spacing around the old
/// value. `None` removes the key.
fn set(table: &mut dyn TableLike, key: &str, value: Option<Value>) {
    let Some(mut value) = value else {
        table.remove(key);
        return;
    };
    match table.get_mut(key) {
        Some(Item::Value(old)) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        Some(other) => *other = Item::Value(value),
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Convert a serde value to a `toml_edit` value with default formatting.
/// Enums get their serde names, so this file never repeats them. A struct becomes an inline
/// table (`ui.subtitle_style`).
fn edit_value<T: Serialize + ?Sized>(field: &T) -> Result<Value, BackendError> {
    let plain =
        toml::Value::try_from(field).map_err(|err| BackendError::Config(err.to_string()))?;
    let mut value = inline(&plain)?;
    value.decor_mut().clear();
    Ok(value)
}

/// The `toml_edit` value of `plain`, with tables as inline tables.
fn inline(plain: &toml::Value) -> Result<Value, BackendError> {
    match plain {
        toml::Value::Table(table) => {
            let mut out = toml_edit::InlineTable::new();
            for (key, item) in table {
                out.insert(key, inline(item)?);
            }
            Ok(Value::InlineTable(out))
        }
        other => other
            .to_string()
            .parse()
            .map_err(|err: toml_edit::TomlError| BackendError::Config(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_types::budget::Resolution;
    use fn8_types::config::{
        AudioSource, BufferMode, CaptureMode, EncodeProfile, EncoderSpeed, SizeMode, Theme,
    };
    use fn8_types::edit::{SubtitleKind, SubtitlePosition, SubtitleSize, SubtitleStyle};

    use super::*;

    const USER_FILE: &str = "\
# fn8 settings, edited by hand
start_with_windows = false
theme = \"dark\" # unknown key

# How long a clip is
[clip]
# seconds before the key press
seconds = 45 # my choice
limit_bytes = 50000000
codec = \"av1\"
profile = \"sharp\"

[audio]
source = \"system\"
microphone = false

[storage]
folder = 'D:\\Clips'
cap_bytes = 100000000000

[future_section]
answer = 42
";

    /// Every field differs from its default, but `capture.buffer_mode`, which the app never
    /// writes.
    fn changed_config() -> Config {
        Config {
            clip: ClipConfig {
                seconds: 15,
                limit_bytes: 20_000_000,
                profile: EncodeProfile::Classic,
                copy_to_clipboard: false,
                resolution: Resolution::P1080,
                long_seconds: 300,
            },
            capture: CaptureConfig {
                mode: CaptureMode::Window,
                max_fps: 30,
                cursor: false,
                desktop: true,
                buffer_mode: BufferMode::Auto,
            },
            audio: AudioConfig {
                source: AudioSource::Off,
                microphone: false,
                microphone_device: Some("{0.0.1.00000000}.{fn8-test-mic}".to_string()),
                discord_voice: false,
                music: false,
                bitrate: 96_000,
                normalize: true,
                balance: true,
                noise_suppression: true,
                push_to_talk_vk: fn8_types::config::VK_XBUTTON1,
                push_to_talk_mods: fn8_types::config::MOD_CTRL,
            },
            hotkey: HotkeyConfig {
                save_vk: 0x78,
                save_mods: fn8_types::config::MOD_CTRL,
                long_vk: fn8_types::config::VK_XBUTTON2,
                long_mods: fn8_types::config::MOD_SHIFT,
                bookmark_vk: 0x79,
                bookmark_mods: fn8_types::config::MOD_ALT,
            },
            confirm: ConfirmConfig {
                sound: false,
                volume: 10,
            },
            storage: StorageConfig {
                folder: Some(PathBuf::from(r"E:\fn8 clips")),
                cap_bytes: Some(1),
            },
            games: GamesConfig {
                auto_arm: false,
                allow: vec!["cs2.exe".into(), r"D:\Games\Celeste".into()],
                deny: vec!["explorer.exe".into(), "obs64.exe".into()],
                folders: vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Old Games")],
                overrides: [
                    (
                        r"D:\Games\Celeste".to_string(),
                        fn8_types::config::GameOverride {
                            clip_seconds: Some(90),
                            profile: Some(EncodeProfile::Sharp),
                            ..Default::default()
                        },
                    ),
                    (
                        "cs2.exe".to_string(),
                        fn8_types::config::GameOverride {
                            microphone: Some(false),
                            discord_voice: Some(true),
                            ..Default::default()
                        },
                    ),
                ]
                .into(),
            },
            ui: UiConfig {
                theme: Theme::Light,
                motion: false,
                preview: false,
                wait_for_game: true,
                subtitle_style: Some(SubtitleStyle {
                    kind: SubtitleKind::Pop,
                    size: SubtitleSize::L,
                    font: "Impact".into(),
                    color: "#33E0FF".into(),
                    highlight: "#FF4D4D".into(),
                    position: Some(SubtitlePosition { x: 0.25, y: 0.5 }),
                }),
                subtitles_workspace: fn8_types::config::SubtitlesWorkspace {
                    clip_lanes_unfolded: true,
                    unfolded_speakers: vec![2, 5],
                },
            },
            updates: UpdatesConfig {
                check_online: false,
            },
            advanced: AdvancedConfig {
                enabled: true,
                size_mode: SizeMode::Quality,
                video_bitrate: 40_000_000,
                quality: 90,
                min_bits_per_pixel: Some(0.02),
                encoder_speed: EncoderSpeed::Slow,
                gpu: Some("Example GPU".into()),
            },
            subtitles: SubtitlesConfig {
                auto: true,
                remember_voices: false,
                own_name: "Sam".into(),
            },
            highlights: HighlightsConfig {
                enabled: true,
                kill: true,
                multi_kill: false,
                ace: false,
                clutch: false,
                death: true,
                cap_bytes: 25_000_000_000,
                sound: true,
                games_off: vec!["VALORANT".into()],
            },
            start_with_windows: true,
        }
    }

    #[test]
    fn write_keeps_comments_and_unknown_keys() {
        let text = update_config_toml(USER_FILE, &changed_config()).unwrap();
        for kept in [
            "# fn8 settings, edited by hand",
            "theme = \"dark\" # unknown key",
            "# How long a clip is\n[clip]",
            "# seconds before the key press\nseconds = 15 # my choice",
            "[future_section]\nanswer = 42",
        ] {
            assert!(text.contains(kept), "lost {kept:?} in:\n{text}");
        }
    }

    #[test]
    fn write_then_read_gives_the_same_config() {
        let config = changed_config();
        let text = update_config_toml(USER_FILE, &config).unwrap();
        assert_eq!(parse_config(&text).unwrap(), config);
        let from_empty = update_config_toml("", &config).unwrap();
        assert_eq!(parse_config(&from_empty).unwrap(), config);
    }

    #[test]
    fn none_removes_the_key() {
        let mut config = parse_config(USER_FILE).unwrap();
        config.storage.folder = None;
        config.storage.cap_bytes = None;
        let text = update_config_toml(USER_FILE, &config).unwrap();
        // Only the keys of `[storage]` go: `highlights.cap_bytes` stays.
        let doc: toml::Value = toml::from_str(&text).unwrap();
        let storage = doc.get("storage").and_then(toml::Value::as_table);
        assert!(
            storage.is_none_or(|t| !t.contains_key("folder") && !t.contains_key("cap_bytes")),
            "{text}"
        );
        assert_eq!(parse_config(&text).unwrap(), config);
    }

    #[test]
    fn inline_tables_stay_inline() {
        let text =
            update_config_toml("clip = { seconds = 20, extra = 1 }\n", &Config::default()).unwrap();
        assert!(text.contains("clip = {"), "{text}");
        assert!(text.contains("extra = 1"), "{text}");
        assert_eq!(parse_config(&text).unwrap(), Config::default());
    }

    #[test]
    fn too_large_integer_is_an_error() {
        let mut config = Config::default();
        config.storage.cap_bytes = Some(u64::MAX);
        assert!(matches!(
            update_config_toml("", &config),
            Err(BackendError::Config(_))
        ));
    }

    /// A file of an older fn8: no `games.folders` key, a value that is not the default in
    /// each section, and comments.
    const OLD_FILE: &str = "\
# my fn8 settings
start_with_windows = true # start with Windows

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

# the games of the user
[games]
auto_arm = false # only my list
allow = [\"cs2.exe\"]
deny = [\"explorer.exe\"]

[ui]
theme = \"light\"

[updates]
check_online = false
";

    /// The first write that adds a game folder keeps each value and each comment of an older
    /// file.
    #[test]
    fn first_folder_write_of_an_old_file_keeps_each_value_and_comment() {
        let old = parse_config(OLD_FILE).unwrap();
        let default = Config::default();
        assert_ne!(old.clip, default.clip);
        assert_ne!(old.capture, default.capture);
        assert_ne!(old.audio, default.audio);
        assert_ne!(old.hotkey, default.hotkey);
        assert_ne!(old.confirm, default.confirm);
        assert_ne!(old.storage, default.storage);
        assert_ne!(old.games, default.games);
        assert_ne!(old.ui, default.ui);
        assert_ne!(old.updates, default.updates);
        assert_ne!(old.start_with_windows, default.start_with_windows);
        assert!(old.games.folders.is_empty());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, OLD_FILE).unwrap();
        let mut config = read_config_file(&path).unwrap();
        config.games.folders.push(PathBuf::from(r"D:\Games"));
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        let mut expected = old.clone();
        expected.games.folders = vec![PathBuf::from(r"D:\Games")];
        assert_eq!(reloaded, expected);
        let text = fs::read_to_string(&path).unwrap();
        for line in OLD_FILE.lines().filter(|line| line.contains('#')) {
            assert!(text.contains(line), "lost {line:?} in:\n{text}");
        }
    }

    /// Acceptance 6 of WP-SB2: the first write of the subtitle keys (`Auto subtitles` on, a
    /// style) into an older file keeps each value and each comment of that file.
    #[test]
    fn first_subtitles_write_of_an_old_file_keeps_each_value_and_comment() {
        let old = parse_config(OLD_FILE).unwrap();
        assert_eq!(old.subtitles, SubtitlesConfig::default());
        assert_eq!(old.ui.subtitle_style, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, OLD_FILE).unwrap();
        let mut config = read_config_file(&path).unwrap();
        config.subtitles.auto = true;
        config.ui.subtitle_style = Some(SubtitleStyle {
            kind: SubtitleKind::Pop,
            position: Some(SubtitlePosition { x: 0.5, y: 0.6 }),
            ..SubtitleStyle::default()
        });
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        assert_eq!(reloaded, config);
        let mut back = reloaded.clone();
        back.subtitles = old.subtitles.clone();
        back.ui.subtitle_style = None;
        assert_eq!(back, old, "each old value is the same");
        let text = fs::read_to_string(&path).unwrap();
        for line in OLD_FILE.lines().filter(|line| line.contains('#')) {
            assert!(text.contains(line), "lost {line:?} in:\n{text}");
        }
        assert!(text.contains("subtitle_style = {"), "{text}");
        // A later write without a style removes the key.
        config.ui.subtitle_style = None;
        write_config_file(&path, &config).unwrap();
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("subtitle_style")
        );
    }

    /// WP-U9 acceptance 5: a file of the builds with a language, with values that are not the
    /// default and `subtitles.language = "nl"`, loads; the first config write keeps each other
    /// value and each comment, and removes `subtitles.language`.
    #[test]
    fn first_write_of_a_file_with_a_language_keeps_each_value_and_drops_it() {
        let file = format!("{OLD_FILE}\n[subtitles]\nauto = true # on\nlanguage = \"nl\"\n");
        let old = parse_config(&file).unwrap();
        assert!(old.subtitles.auto);
        assert_eq!(old.clip.seconds, 45);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, &file).unwrap();
        let mut config = read_config_file(&path).unwrap();
        assert_eq!(config, old);
        config.confirm.volume = 5;
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        assert_eq!(reloaded, config);
        let mut back = reloaded.clone();
        back.confirm.volume = old.confirm.volume;
        assert_eq!(back, old, "each other value is the same");
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("language"), "{text}");
        assert!(text.contains("auto = true # on"), "{text}");
        for line in OLD_FILE.lines().filter(|line| line.contains('#')) {
            assert!(text.contains(line), "lost {line:?} in:\n{text}");
        }
    }

    /// WP-U11 acceptance 5: a file of the builds with `Follow games` (`capture.auto_buffer =
    /// false`) and values that are not the default loads; the first config write keeps each
    /// other value and each comment, and removes `capture.auto_buffer`.
    #[test]
    fn first_write_of_a_file_with_auto_buffer_keeps_each_value_and_drops_it() {
        let file = OLD_FILE.replace(
            "cursor = false\n",
            "cursor = false\nauto_buffer = false # follow games off\ndesktop = true\n",
        );
        let old = parse_config(&file).unwrap();
        assert!(old.capture.desktop);
        assert_eq!((old.capture.max_fps, old.clip.seconds), (30, 45));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, &file).unwrap();
        let mut config = read_config_file(&path).unwrap();
        assert_eq!(config, old);
        config.confirm.volume = 5;
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        assert_eq!(reloaded, config);
        let mut back = reloaded.clone();
        back.confirm.volume = old.confirm.volume;
        assert_eq!(back, old, "each other value is the same");
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("auto_buffer"), "{text}");
        assert!(text.contains("desktop = true"), "{text}");
        for line in OLD_FILE.lines().filter(|line| line.contains('#')) {
            assert!(text.contains(line), "lost {line:?} in:\n{text}");
        }
    }

    /// An older file with values outside the settings screen: one save of
    /// one field must keep all other values.
    #[test]
    fn first_write_of_an_old_file_keeps_its_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fn8").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, USER_FILE).unwrap();

        let mut config = read_config_file(&path).unwrap();
        config.confirm.volume = 5;
        write_config_file(&path, &config).unwrap();

        let reloaded = read_config_file(&path).unwrap();
        assert_eq!(reloaded, config);
        assert_eq!(reloaded.clip.seconds, 45);
        assert_eq!(reloaded.clip.profile, EncodeProfile::Sharp);
        assert_eq!(reloaded.audio.source, AudioSource::System);
        assert_eq!(reloaded.storage.folder, Some(PathBuf::from(r"D:\Clips")));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"dark\" # unknown key"));
        assert!(!path.with_extension("toml.part").exists());
    }

    /// A file of an earlier build has `clip.codec`: the first write replaces it with
    /// `clip.profile` and keeps the other clip values.
    #[test]
    fn first_write_replaces_the_old_codec_key_with_the_profile() {
        let old = "[clip]\nseconds = 45\ncodec = \"h264\" # old key\nlimit_bytes = 50000000\n";
        let mut config = parse_config(old).unwrap();
        assert_eq!(config.clip.profile, EncodeProfile::Fluid);
        config.clip.profile = EncodeProfile::Classic;
        let text = update_config_toml(old, &config).unwrap();
        assert!(!text.contains("codec"), "{text}");
        assert!(text.contains("profile = \"classic\""), "{text}");
        let reloaded = parse_config(&text).unwrap();
        assert_eq!(reloaded, config);
        assert_eq!(
            (reloaded.clip.seconds, reloaded.clip.limit_bytes),
            (45, 50_000_000)
        );
    }

    #[test]
    fn missing_file_reads_as_defaults_and_write_creates_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new").join("config.toml");
        assert_eq!(read_config_file(&path).unwrap(), Config::default());
        write_config_file(&path, &changed_config()).unwrap();
        assert_eq!(read_config_file(&path).unwrap(), changed_config());
    }

    /// WP-R3: the recorder owns `capture.buffer_mode`. A write of the app with another (stale)
    /// mode keeps the mode of the file, and a file without the key reads as `Auto` (an older
    /// config) and gets no key from the app.
    #[test]
    fn the_app_never_writes_the_buffer_mode() {
        let file = "[capture]\nbuffer_mode = \"off\" # the tray\ndesktop = true\n";
        let mut config = parse_config(file).unwrap();
        assert_eq!(config.capture.buffer_mode, BufferMode::Off);
        config.capture.buffer_mode = BufferMode::On;
        config.capture.max_fps = 30;
        let text = update_config_toml(file, &config).unwrap();
        assert!(text.contains("buffer_mode = \"off\" # the tray"), "{text}");
        let reloaded = parse_config(&text).unwrap();
        assert_eq!(reloaded.capture.buffer_mode, BufferMode::Off);
        assert_eq!(reloaded.capture.max_fps, 30);

        let old = parse_config(USER_FILE).unwrap();
        assert_eq!(old.capture.buffer_mode, BufferMode::Auto);
        let text = update_config_toml(USER_FILE, &changed_config()).unwrap();
        assert!(!text.contains("buffer_mode"), "{text}");
    }

    /// WP-MO2 step 4: writing `ui.motion = false` persists the key and reads back `false`.
    /// Fails if the writer drops `ui.motion`.
    #[test]
    fn ui_motion_false_persists_through_write_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut config = Config::default();
        assert!(config.ui.motion);
        config.ui.motion = false;
        let written = write_config_file(&path, &config).unwrap();
        assert!(
            written.contains("motion = false"),
            "writer dropped ui.motion:\n{written}"
        );
        let reloaded = read_config_file(&path).unwrap();
        assert!(!reloaded.ui.motion);
        assert_eq!(reloaded, config);
    }
}
