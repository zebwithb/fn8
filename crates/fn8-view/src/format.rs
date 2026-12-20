//! Text formats of the fn8 screens (`design/v2/spec.md` section 3.7, `ui/src/lib/format.ts`).
//!
//! 1 MB = 1,000,000 bytes, as Discord counts. Key chord labels and virtual-key constants come
//! directly from [`fn8_types::config`].

use fn8_types::config::{Config, KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN};
use fn8_ui::ExportTarget;
use fn8_ui::log_export::Stamp;

/// Size and limit text of a size badge, with a flag when the file exceeds its limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeBadge {
    /// Formatted text, for example `"18.4/20 MB"` or `"1.24 GB/20 MB"`.
    pub text: String,
    /// True when the clip size is strictly larger than its limit.
    pub over: bool,
}

/// Megabytes with one decimal, rounded up, so a number that is not larger than the limit
/// always means "fits". 1,000 MB or more: GB with 2 decimals.
pub fn mb(bytes: u64) -> String {
    let tenths = bytes.div_ceil(100_000);
    if tenths >= 10_000 {
        let hundredths = bytes.div_ceil(10_000_000);
        format!("{}.{:02} GB", hundredths / 100, hundredths % 100)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// Whole megabytes when exact, else one decimal: `20_000_000` gives `"20"`.
pub fn limit_mb(bytes: u64) -> String {
    if bytes.is_multiple_of(1_000_000) {
        (bytes / 1_000_000).to_string()
    } else {
        format!("{:.1}", bytes as f64 / 1_000_000.0)
    }
}

/// Whole gigabytes when exact, else one decimal: `50_000_000_000` gives `"50"`.
pub fn limit_gb(bytes: u64) -> String {
    if bytes.is_multiple_of(1_000_000_000) {
        (bytes / 1_000_000_000).to_string()
    } else {
        format!("{:.1}", bytes as f64 / 1_000_000_000.0)
    }
}

/// Gigabytes with one decimal.
pub fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000_000.0)
}

/// Size and limit of a size badge, for example `"18.4/20 MB"` or `"1.24 GB/20 MB"`.
pub fn size_badge(bytes: u64, limit: u64) -> SizeBadge {
    SizeBadge {
        text: format!("{}/{} MB", mb(bytes), limit_mb(limit)),
        over: bytes > limit,
    }
}

/// Size badge of a clip with no limit: `"212.0 MB"`, or `"~88.0 MB"` for an estimate.
pub fn plain_size(bytes: u64, estimate: bool) -> String {
    format!("{}{} MB", if estimate { "~" } else { "" }, mb(bytes))
}

/// Megabits per second with 2 decimals: `4_940_000` gives `"4.94"`.
pub fn mbps(bps: u64) -> String {
    format!("{:.2}", bps as f64 / 1_000_000.0)
}

/// The target of a job in the queue (`design/v2/spec.md` sections 15.8 and 16.10): `"Source"`,
/// `"Fit 20 MB"`, `"100 MB"`, `"20 Mbps"`, `"Quality 80"`, or `"Quick cut"` for a keyframe copy.
pub fn target_text(target: ExportTarget, keyframe_copy: bool) -> String {
    if keyframe_copy {
        return "Quick cut".to_owned();
    }
    match target {
        ExportTarget::Original => "Source".to_owned(),
        ExportTarget::Fit20Mb => "Fit 20 MB".to_owned(),
        ExportTarget::Fit50Mb => "Fit 50 MB".to_owned(),
        ExportTarget::Custom { limit_bytes, .. } => format!("{} MB", limit_mb(limit_bytes)),
        ExportTarget::Bitrate { video_bitrate, .. } => {
            format!("{} Mbps", limit_mb(u64::from(video_bitrate)))
        }
        ExportTarget::Quality { quality, .. } => format!("Quality {quality}"),
    }
}

/// The download progress of an update, for example `"12.4/31.8 MB"`.
pub fn download_text(done: u64, total: u64) -> String {
    format!("{}/{} MB", mb(done.min(total)), mb(total))
}

/// Storage in the sidebar: `"3.2/50 GB"`, or `"3.2 GB"` with no cap.
pub fn storage_text(used: u64, cap: Option<u64>) -> String {
    match cap {
        None => format!("{} GB", gb(used)),
        Some(cap) => format!("{}/{} GB", gb(used), limit_gb(cap)),
    }
}

/// Clip length, for example `"0:30"` or `"1:00"`.
pub fn duration(ms: u32) -> String {
    let total = (u64::from(ms) + 500) / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Time in the editor, with tenths: `"0:23.4"`, `"1:00.0"`.
pub fn clock(ms: u32) -> String {
    let tenths = (u64::from(ms) + 50) / 100;
    let minutes = tenths / 600;
    let sec_tenths = tenths % 600;
    format!("{minutes}:{:02}.{}", sec_tenths / 10, sec_tenths % 10)
}

/// Seconds with one decimal: `"34.0 s"`.
pub fn seconds(ms: u32) -> String {
    format!("{:.1} s", f64::from(ms) / 1000.0)
}

/// Clip length: `"30 s"`, `"90 s"`, or whole minutes from 2 min on (`"2 min"`, `"5 min"`).
pub fn clip_length(secs: u32) -> String {
    if secs >= 120 && secs.is_multiple_of(60) {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Local day number since 1970-01-01 at `offset_min` minutes east of UTC.
fn local_days(unix_ms: i64, offset_min: i32) -> i64 {
    let local_s = unix_ms.div_euclid(1000) + i64::from(offset_min) * 60;
    local_s.div_euclid(86_400)
}

/// Local calendar day of a time, as `"YYYY-MM-DD"`. Groups the library.
pub fn day_key(unix_ms: i64, offset_min: i32) -> String {
    let d = Stamp::from_unix(unix_ms.div_euclid(1000), offset_min);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// `"Wed 2 Dec"`, with the year appended for a different year than `now_ms`.
pub fn date_text(unix_ms: i64, now_ms: i64, offset_min: i32) -> String {
    let days = local_days(unix_ms, offset_min);
    let weekday = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
    let d = Stamp::from_unix(unix_ms.div_euclid(1000), offset_min);
    let now = Stamp::from_unix(now_ms.div_euclid(1000), offset_min);
    let month = MONTHS[(d.month.saturating_sub(1) as usize).min(11)];
    if d.year == now.year {
        format!("{weekday} {} {month}", d.day)
    } else {
        format!("{weekday} {} {month} {}", d.day, d.year)
    }
}

/// Day header label: `"Today"`, `"Yesterday"`, or [`date_text`].
pub fn day_label(unix_ms: i64, now_ms: i64, offset_min: i32) -> String {
    let day = local_days(unix_ms, offset_min);
    let today = local_days(now_ms, offset_min);
    if day == today {
        "Today".to_owned()
    } else if day == today - 1 {
        "Yesterday".to_owned()
    } else {
        date_text(unix_ms, now_ms, offset_min)
    }
}

/// Local time of day, as `"HH:MM"`.
pub fn time_of_day(unix_ms: i64, offset_min: i32) -> String {
    let d = Stamp::from_unix(unix_ms.div_euclid(1000), offset_min);
    format!("{:02}:{:02}", d.hour, d.minute)
}

/// Picture size and frame rate: `"1600 x 900 · 60 fps"`.
pub fn format(width: u32, height: u32, fps: u32) -> String {
    format!("{width} x {height} · {fps} fps")
}

/// File name of a Windows or POSIX path.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Folder of a Windows or POSIX path.
pub fn folder_of(path: &str) -> &str {
    match path.rfind(['\\', '/']) {
        Some(slash) if slash > 0 => &path[..slash],
        _ => path,
    }
}

/// File name without its extension.
pub fn file_stem(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The modifiers held so far while recording a key, for example `"Ctrl+Shift+…"`. Empty with none.
pub fn held_mods_label(mods: u8) -> String {
    let mut parts = Vec::new();
    for (bit, name) in [
        (MOD_CTRL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_WIN, "Win"),
    ] {
        if mods & bit != 0 {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("{}+…", parts.join("+"))
    }
}

/// True for F1 to F24: a function key, the safe kind of save key.
pub const fn is_function_key(vk: u16) -> bool {
    vk >= 0x70 && vk <= 0x87
}

/// The 4 keys of fn8 that a key recorder in Settings sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyRole {
    /// The save key (`hotkey.save_vk`).
    Save,
    /// The long key (`hotkey.long_vk`).
    Long,
    /// The push-to-talk key (`audio.push_to_talk_vk`).
    Talk,
    /// The mark key (`hotkey.bookmark_vk`, WP-MD6).
    Bookmark,
}

/// The key rows in the order of the recorder (`KEY_ROLES` of `format.ts`): when 2 keys match 1
/// press, the earlier wins (`fn8_input::ChordMatcher`).
pub const KEY_ROLES: [KeyRole; 4] = [
    KeyRole::Save,
    KeyRole::Long,
    KeyRole::Talk,
    KeyRole::Bookmark,
];

/// The 4 configured key chords checked for clashes (`Same key` info bar in Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeySet {
    /// Save key chord (`vk == 0` when unset).
    pub save: KeyChord,
    /// Long key chord (`vk == 0` when unset).
    pub long: KeyChord,
    /// Push-to-talk key chord (`vk == 0` when unset).
    pub talk: KeyChord,
    /// Mark key chord (`vk == 0` when unset).
    pub bookmark: KeyChord,
}

impl KeySet {
    /// Build a [`KeySet`] from `config` (`keysOf` of `Settings.svelte`).
    pub fn from_config(config: &Config) -> Self {
        Self {
            save: config.hotkey.save_chord(),
            long: config.hotkey.long_chord().unwrap_or_default(),
            talk: config.audio.talk_chord().unwrap_or_default(),
            bookmark: config.hotkey.bookmark_chord().unwrap_or_default(),
        }
    }

    /// Return the chord configured for `role`.
    pub const fn get(&self, role: KeyRole) -> KeyChord {
        match role {
            KeyRole::Save => self.save,
            KeyRole::Long => self.long,
            KeyRole::Talk => self.talk,
            KeyRole::Bookmark => self.bookmark,
        }
    }
}

/// The key of fn8 that `chord` for `role` clashes with, or `None` (the info bar `Same key` of
/// Settings).
///
/// The save key, the long key and the mark key clash on the same chord. The push-to-talk key
/// clashes on the same main key regardless of modifiers: the recorder ignores a push-to-talk key
/// on the main key of another key (`fn8_input::HotkeyKeys::talk_key`). A key with `vk == 0` is
/// unset and clashes with nothing.
pub fn key_clash(role: KeyRole, chord: KeyChord, keys: &KeySet) -> Option<KeyRole> {
    KEY_ROLES.into_iter().find(|&other| {
        let key = keys.get(other);
        if other == role || key.vk == 0 || key.vk != chord.vk {
            return false;
        }
        role == KeyRole::Talk || other == KeyRole::Talk || key.mods == chord.mods
    })
}

/// The row whose key is F8 alone (the default key of Medal too), in the order of
/// [`KEY_ROLES`]: the save key first (`f8Role` of `Settings.svelte`).
pub fn f8_role(keys: &KeySet) -> Option<KeyRole> {
    KEY_ROLES.into_iter().find(|&role| {
        let key = keys.get(role);
        key.vk == fn8_types::config::VK_F8 && key.mods == 0
    })
}

/// The most lines of update notes in the tooltip of `Update ready`.
pub const NOTE_LINES: usize = 5;

/// The notes of an update as 5 lines or fewer: 4 notes and `"+N more"` when there are more.
pub fn note_lines(notes: &[String]) -> Vec<String> {
    if notes.is_empty() {
        return vec!["No notes".to_owned()];
    }
    if notes.len() <= NOTE_LINES {
        return notes.to_vec();
    }
    let keep = NOTE_LINES - 1;
    let mut lines = notes[..keep].to_vec();
    lines.push(format!("+{} more", notes.len() - keep));
    lines
}

/// `"0.1.412 · fc74e60"`, or only the version for a development build.
pub fn version_text(version: &str, sha: Option<&str>) -> String {
    match sha {
        Some(sha) if !sha.is_empty() => format!("{version} · {sha}"),
        _ => version.to_owned(),
    }
}

/// The text of [`fn8_ui::BackendError::CopyNeedsReencode`].
pub const COPY_NEEDS_REENCODE: &str =
    "Save copy keeps only cuts; speed, crop, text, volume, mute and Smooth need Export";

/// The info bar of a failed export (`design/v2/spec.md` section 10.5): a title, a 1-sentence
/// tooltip, and whether `Retry` can help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportFailure {
    /// Short info bar title.
    pub title: &'static str,
    /// One-sentence tooltip explanation.
    pub tip: &'static str,
    /// True when retrying the job can succeed.
    pub retry: bool,
}

/// The info bar for the error text of an export (the texts of [`fn8_ui::BackendError`]).
pub fn export_failure(text: &str) -> ExportFailure {
    if text == COPY_NEEDS_REENCODE {
        return ExportFailure {
            title: "Needs Save",
            tip: "Speed, crop, text, volume and Smooth need Save, because Quick cut does not encode the video.",
            retry: false,
        };
    }
    if text.starts_with("Smooth is not available") {
        return ExportFailure {
            title: "Smooth missing",
            tip: "The Smooth helper files are missing, so turn Smooth off for this export.",
            retry: false,
        };
    }
    if text.starts_with("Smooth failed") {
        return ExportFailure {
            title: "Smooth failed",
            tip: "The Smooth helper stopped with an error, and the original clip did not change.",
            retry: true,
        };
    }
    if text.starts_with("text item cannot be drawn") {
        return ExportFailure {
            title: "Text failed",
            tip: "fn8 cannot draw the text, because the font Cascadia Mono is missing.",
            retry: true,
        };
    }
    if text.starts_with("disk full") {
        return ExportFailure {
            title: "Disk full",
            tip: "The disk has no room for this export, so free some space and retry.",
            retry: true,
        };
    }
    ExportFailure {
        title: "Export failed",
        tip: "The encoder returned an error, and the original clip did not change.",
        retry: true,
    }
}

/// An export time for the panel: `"~40 s"` below 1 minute, else `"~3 min"`.
pub fn approx_time(ms: u32) -> String {
    let seconds_left = u64::from(ms).div_ceil(1000).max(1);
    if seconds_left < 60 {
        format!("~{seconds_left} s")
    } else {
        format!("~{} min", (seconds_left + 30) / 60)
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::config::key_label;

    use super::*;

    fn utc_ms(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
        Stamp {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
        .to_unix()
            * 1000
    }

    #[test]
    fn size_badge_rounds_up_and_flags_clips_over_the_limit() {
        assert_eq!(
            size_badge(18_352_000, 20_000_000),
            SizeBadge {
                text: "18.4/20 MB".into(),
                over: false,
            }
        );
        assert_eq!(
            size_badge(19_990_000, 20_000_000),
            SizeBadge {
                text: "20.0/20 MB".into(),
                over: false,
            }
        );
        assert_eq!(
            size_badge(20_001_000, 20_000_000),
            SizeBadge {
                text: "20.1/20 MB".into(),
                over: true,
            }
        );
        assert_eq!(size_badge(1_240_000_000, 20_000_000).text, "1.24 GB/20 MB");
        assert_eq!(mb(46_200_000), "46.2");
        assert_eq!(
            storage_text(3_200_000_000, Some(50_000_000_000)),
            "3.2/50 GB"
        );
        assert_eq!(storage_text(0, None), "0.0 GB");
    }

    #[test]
    fn times_and_day_headers() {
        assert_eq!(clock(23_400), "0:23.4");
        assert_eq!(clock(60_000), "1:00.0");
        assert_eq!(clock(5_000), "0:05.0");
        assert_eq!(duration(30_000), "0:30");
        assert_eq!(duration(60_000), "1:00");
        assert_eq!(seconds(34_000), "34.0 s");

        let now = utc_ms(2026, 12, 4, 22, 0, 0);
        assert_eq!(day_label(utc_ms(2026, 12, 4, 9, 0, 0), now, 0), "Today");
        assert_eq!(
            day_label(utc_ms(2026, 12, 3, 23, 0, 0), now, 0),
            "Yesterday"
        );
        assert_eq!(
            day_label(utc_ms(2026, 12, 2, 20, 0, 0), now, 0),
            "Wed 2 Dec"
        );
        assert_eq!(
            day_label(utc_ms(2025, 12, 2, 20, 0, 0), now, 0),
            "Tue 2 Dec 2025"
        );
        assert_eq!(day_key(utc_ms(2026, 12, 4, 9, 0, 0), 0), "2026-12-04");
        assert_eq!(time_of_day(utc_ms(2026, 12, 4, 9, 5, 0), 0), "09:05");
    }

    #[test]
    fn key_clash_checks_chord_for_save_and_long_and_main_key_for_talk() {
        let keys = KeySet {
            save: KeyChord::new(0x77, 0),
            long: KeyChord::new(0x77, 1),
            talk: KeyChord::new(0x05, 0),
            bookmark: KeyChord::default(),
        };
        assert_eq!(
            key_clash(KeyRole::Long, KeyChord::new(0x77, 0), &keys),
            Some(KeyRole::Save)
        );
        assert_eq!(
            key_clash(KeyRole::Long, KeyChord::new(0x77, 4), &keys),
            None
        );
        assert_eq!(
            key_clash(KeyRole::Save, KeyChord::new(0x77, 1), &keys),
            Some(KeyRole::Long)
        );

        assert_eq!(
            key_clash(KeyRole::Talk, KeyChord::new(0x77, 4), &keys),
            Some(KeyRole::Save)
        );
        assert_eq!(
            key_clash(KeyRole::Talk, KeyChord::new(0x78, 0), &keys),
            None
        );
        assert_eq!(
            key_clash(KeyRole::Save, KeyChord::new(0x05, 2), &keys),
            Some(KeyRole::Talk)
        );
        assert_eq!(
            key_clash(KeyRole::Long, KeyChord::new(0x05, 0), &keys),
            Some(KeyRole::Talk)
        );

        let with_long_f9 = KeySet {
            long: KeyChord::new(0x78, 0),
            ..keys
        };
        assert_eq!(
            key_clash(KeyRole::Talk, KeyChord::new(0x78, 0), &with_long_f9),
            Some(KeyRole::Long)
        );
        let unset = KeySet {
            long: KeyChord::default(),
            talk: KeyChord::default(),
            ..keys
        };
        assert_eq!(key_clash(KeyRole::Long, KeyChord::default(), &unset), None);
        assert_eq!(
            key_clash(KeyRole::Talk, KeyChord::new(0x05, 1), &keys),
            None
        );
    }

    /// `mock.test.ts`: the mark key clashes as the save key and the long key do (the same
    /// chord), and push to talk on its main key whatever the modifiers.
    #[test]
    fn the_mark_key_clashes_on_the_same_chord_and_talk_on_its_main_key() {
        let keys = KeySet {
            save: KeyChord::new(0x77, 0),
            long: KeyChord::new(0x77, 1),
            talk: KeyChord::new(0x05, 0),
            bookmark: KeyChord::new(0x78, 4),
        };
        let clash = |role, vk, mods| key_clash(role, KeyChord::new(vk, mods), &keys);
        assert_eq!(clash(KeyRole::Bookmark, 0x77, 1), Some(KeyRole::Long));
        assert_eq!(clash(KeyRole::Bookmark, 0x77, 2), None);
        assert_eq!(clash(KeyRole::Bookmark, 0x05, 8), Some(KeyRole::Talk));
        assert_eq!(clash(KeyRole::Talk, 0x78, 0), Some(KeyRole::Bookmark));
        assert_eq!(clash(KeyRole::Save, 0x78, 4), Some(KeyRole::Bookmark));
        assert_eq!(clash(KeyRole::Long, 0x78, 0), None);
    }

    /// `f8Role`: the first row of [`KEY_ROLES`] whose key is F8 alone.
    #[test]
    fn the_f8_role_is_the_first_row_with_f8_alone() {
        let f8 = KeyChord::new(0x77, 0);
        let none = KeySet::default();
        assert_eq!(f8_role(&none), None);
        assert_eq!(
            f8_role(&KeySet {
                save: f8,
                long: f8,
                ..none
            }),
            Some(KeyRole::Save)
        );
        assert_eq!(
            f8_role(&KeySet {
                long: KeyChord::new(0x77, 1),
                bookmark: f8,
                ..none
            }),
            Some(KeyRole::Bookmark)
        );
        assert_eq!(
            f8_role(&KeySet {
                talk: f8,
                bookmark: f8,
                ..none
            }),
            Some(KeyRole::Talk)
        );
    }

    #[test]
    fn update_notes_limit_and_version_text() {
        for count in 1..=12 {
            let notes: Vec<String> = (0..count)
                .map(|i| format!("Merge WP-{i}: change {i}"))
                .collect();
            let lines = note_lines(&notes);
            assert!(lines.len() <= NOTE_LINES);
            if count <= NOTE_LINES {
                assert_eq!(lines, notes);
            } else {
                assert_eq!(
                    lines.last().unwrap(),
                    &format!("+{} more", count - (NOTE_LINES - 1))
                );
            }
        }
        assert_eq!(note_lines(&[]), vec!["No notes"]);
        assert_eq!(
            version_text("0.1.412", Some("fc74e60")),
            "0.1.412 · fc74e60"
        );
        assert_eq!(version_text("0.1.0", None), "0.1.0");
    }

    #[test]
    fn export_failure_maps_each_backend_error() {
        let cases = [
            (COPY_NEEDS_REENCODE, "Needs Save", false),
            (
                "Smooth is not available: rife missing",
                "Smooth missing",
                false,
            ),
            ("Smooth failed: exit 1", "Smooth failed", true),
            (
                "text item cannot be drawn: missing font",
                "Text failed",
                true,
            ),
            ("disk full: 0.10 GB free", "Disk full", true),
            ("export error: encoder closed", "Export failed", true),
        ];
        for (input, title, retry) in cases {
            let got = export_failure(input);
            assert_eq!(got.title, title);
            assert_eq!(got.retry, retry);
        }
    }

    #[test]
    fn targets_paths_and_misc_formats() {
        assert_eq!(target_text(ExportTarget::Original, false), "Source");
        assert_eq!(target_text(ExportTarget::Fit20Mb, false), "Fit 20 MB");
        assert_eq!(target_text(ExportTarget::Fit50Mb, false), "Fit 50 MB");
        assert_eq!(
            target_text(
                ExportTarget::Custom {
                    limit_bytes: 100_000_000,
                    max_height: None,
                    max_fps: None,
                },
                false
            ),
            "100 MB"
        );
        assert_eq!(
            target_text(
                ExportTarget::Bitrate {
                    video_bitrate: 20_000_000,
                    max_height: None,
                    max_fps: None,
                },
                false
            ),
            "20 Mbps"
        );
        assert_eq!(
            target_text(
                ExportTarget::Quality {
                    quality: 80,
                    max_height: None,
                    max_fps: None,
                },
                false
            ),
            "Quality 80"
        );
        assert_eq!(target_text(ExportTarget::Original, true), "Quick cut");

        assert_eq!(plain_size(212_000_000, false), "212.0 MB");
        assert_eq!(plain_size(88_000_000, true), "~88.0 MB");
        assert_eq!(mbps(4_940_000), "4.94");
        assert_eq!(download_text(12_400_000, 31_800_000), "12.4/31.8 MB");
        assert_eq!(download_text(50_000_000, 31_800_000), "31.8/31.8 MB");
        assert_eq!(format(1600, 900, 60), "1600 x 900 · 60 fps");
        assert_eq!(file_name(r"C:\Users\Sam\Videos\fn8\clip.mp4"), "clip.mp4");
        assert_eq!(
            folder_of(r"C:\Users\Sam\Videos\fn8\clip.mp4"),
            r"C:\Users\Sam\Videos\fn8"
        );
        assert_eq!(file_stem(r"C:\Users\Sam\Videos\fn8\clip.mp4"), "clip");
        assert_eq!(held_mods_label(0), "");
        assert_eq!(held_mods_label(MOD_CTRL | MOD_SHIFT), "Ctrl+Shift+…");
        assert!(is_function_key(0x77));
        assert!(!is_function_key(0x41));
        assert_eq!(key_label(0x77), "F8");
        assert_eq!(approx_time(500), "~1 s");
        assert_eq!(approx_time(40_000), "~40 s");
        assert_eq!(approx_time(180_000), "~3 min");
        assert_eq!(
            [15, 30, 45, 60, 90, 120, 150, 180, 240, 300]
                .map(clip_length)
                .as_slice(),
            [
                "15 s", "30 s", "45 s", "60 s", "90 s", "2 min", "150 s", "3 min", "4 min",
                "5 min",
            ]
        );
    }
}
