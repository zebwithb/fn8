//! Reading and writing `config.toml` with `toml_edit` while preserving comments and unknown keys.

use std::fs;
use std::path::Path;

use fn8_types::config::{AudioSource, CaptureMode, Config};
use fn8_types::media::VideoCodec;
use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::error::BackendError;

/// Parse a [`Config`] from TOML text. Empty or partial files fall back to field defaults.
pub fn parse_config(toml_text: &str) -> Result<Config, BackendError> {
    toml::from_str::<Config>(toml_text).map_err(|err| BackendError::Config(err.to_string()))
}

/// Update `existing_toml` with all fields from `config`, keeping comments and unknown keys intact.
pub fn update_config_toml(existing_toml: &str, config: &Config) -> Result<String, BackendError> {
    let mut doc: DocumentMut = existing_toml
        .parse()
        .map_err(|err: toml_edit::TomlError| BackendError::Config(err.to_string()))?;

    set_value_preserving_decor(
        doc.as_table_mut(),
        "start_with_windows",
        Value::from(config.start_with_windows),
    );

    {
        let clip = ensure_table(doc.as_table_mut(), "clip");
        set_value_preserving_decor(clip, "seconds", Value::from(i64::from(config.clip.seconds)));
        set_value_preserving_decor(clip, "limit_bytes", u64_to_value(config.clip.limit_bytes)?);
        set_value_preserving_decor(clip, "codec", Value::from(video_codec_str(config.clip.codec)));
        set_value_preserving_decor(
            clip,
            "copy_to_clipboard",
            Value::from(config.clip.copy_to_clipboard),
        );
    }

    {
        let capture = ensure_table(doc.as_table_mut(), "capture");
        set_value_preserving_decor(
            capture,
            "mode",
            Value::from(capture_mode_str(config.capture.mode)),
        );
        set_value_preserving_decor(
            capture,
            "max_fps",
            Value::from(i64::from(config.capture.max_fps)),
        );
        set_value_preserving_decor(capture, "cursor", Value::from(config.capture.cursor));
    }

    {
        let audio = ensure_table(doc.as_table_mut(), "audio");
        set_value_preserving_decor(
            audio,
            "source",
            Value::from(audio_source_str(config.audio.source)),
        );
        set_value_preserving_decor(audio, "microphone", Value::from(config.audio.microphone));
        set_value_preserving_decor(
            audio,
            "bitrate",
            Value::from(i64::from(config.audio.bitrate)),
        );
    }

    {
        let hotkey = ensure_table(doc.as_table_mut(), "hotkey");
        set_value_preserving_decor(
            hotkey,
            "save_vk",
            Value::from(i64::from(config.hotkey.save_vk)),
        );
    }

    {
        let confirm = ensure_table(doc.as_table_mut(), "confirm");
        set_value_preserving_decor(confirm, "sound", Value::from(config.confirm.sound));
        set_value_preserving_decor(
            confirm,
            "volume",
            Value::from(i64::from(config.confirm.volume.min(100))),
        );
    }

    {
        let storage = ensure_table(doc.as_table_mut(), "storage");
        match &config.storage.folder {
            Some(folder) => {
                set_value_preserving_decor(
                    storage,
                    "folder",
                    Value::from(folder.to_string_lossy().as_ref()),
                );
            }
            None => {
                storage.remove("folder");
            }
        }
        match config.storage.cap_bytes {
            Some(cap) => {
                set_value_preserving_decor(storage, "cap_bytes", u64_to_value(cap)?);
            }
            None => {
                storage.remove("cap_bytes");
            }
        }
    }

    {
        let games = ensure_table(doc.as_table_mut(), "games");
        set_value_preserving_decor(games, "auto_arm", Value::from(config.games.auto_arm));
        set_value_preserving_decor(games, "allow", string_array(&config.games.allow));
        set_value_preserving_decor(games, "deny", string_array(&config.games.deny));
    }

    Ok(doc.to_string())
}

/// Read [`Config`] from a file on disk, returning [`Config::default`] when the file does not exist.
pub fn read_config_file(path: &Path) -> Result<Config, BackendError> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let text = fs::read_to_string(path)?;
    parse_config(&text)
}

/// Write [`Config`] to a file on disk using `toml_edit`, preserving comments and unknown keys.
pub fn write_config_file(path: &Path, config: &Config) -> Result<String, BackendError> {
    let existing = if path.exists() {
        fs::read_to_string(path)?
    } else {
        String::new()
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

fn ensure_table<'a>(root: &'a mut Table, name: &str) -> &'a mut Table {
    if !root.get(name).is_some_and(Item::is_table) {
        let mut table = Table::new();
        table.set_implicit(false);
        root.insert(name, Item::Table(table));
    }
    root[name]
        .as_table_mut()
        .expect("inserted table must exist")
}

fn set_value_preserving_decor(table: &mut Table, key: &str, mut value: Value) {
    if let Some(existing_val) = table.get(key).and_then(Item::as_value) {
        *value.decor_mut() = existing_val.decor().clone();
    }
    table.insert(key, Item::Value(value));
}

fn u64_to_value(raw: u64) -> Result<Value, BackendError> {
    let signed = i64::try_from(raw)
        .map_err(|_| BackendError::InvalidInput(format!("integer {raw} exceeds TOML i64 max")))?;
    Ok(Value::from(signed))
}

fn string_array(items: &[String]) -> Value {
    let mut array = Array::new();
    for item in items {
        array.push(item.as_str());
    }
    Value::Array(array)
}

const fn video_codec_str(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264 => "h264",
        VideoCodec::Av1 => "av1",
    }
}

const fn capture_mode_str(mode: CaptureMode) -> &'static str {
    match mode {
        CaptureMode::Monitor => "monitor",
        CaptureMode::Window => "window",
    }
}

const fn audio_source_str(source: AudioSource) -> &'static str {
    match source {
        AudioSource::GameOnly => "game_only",
        AudioSource::System => "system",
        AudioSource::Off => "off",
    }
}
