//! The log export of Settings > App, row `Logs` (`docs/workplan/WP-LG1.md`): one zip for a
//! report when clipping does not work although the buffer is on.
//!
//! The zip `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip` holds, in this order: `summary.txt` (a short
//! text in Simplified Technical English: version, buffer state, game, the last press of the
//! save key and its result, the last save, the last 5 warnings and errors, and known signs),
//! `logs/` (each `fn8*.log` of the log folder: recorder, app and updater), `config.toml`,
//! `system.txt` (Windows, GPUs with driver, monitors, fn8 version) and `status.json` (the live
//! recorder status, `null` when the recorder does not run) and `pc_check.json` (the PC check
//! of the export, [`crate::pc_check`]). The summary has the section `PC check`: its findings,
//! most severe first.
//!
//! [`Scrubber`] replaces the Windows user name (also the name of the profile folder) with
//! `<user>` and the PC name with `<pc>` in every file of the zip. Game and app names stay.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use fn8_types::events::RecorderState;
use fn8_types::ipc::{KeyPress, PressResult, Status};

use crate::pc_check::PcCheck;

/// The replacement of the Windows user name.
pub const USER_MARK: &str = "<user>";
/// The replacement of the PC name.
pub const PC_MARK: &str = "<pc>";
/// The start of the log lines of the save key in `fn8.log` (`fn8::press::LINE_START`).
const PRESS_LINE: &str = "Save key ";
/// The number of warning and error lines in the summary.
const WARNINGS: usize = 5;

/// Replaces the user name and the PC name in text, without letter case, as whole words: a
/// name is replaced only when no letter, digit or non-ASCII byte touches it, so `Sam` in
/// `C:\Users\Sam\`, `C:/Users/Sam/` and `C:\\Users\\Sam\\` is replaced, and `Samsung` stays.
/// Every other byte stays as it is.
#[derive(Clone, Debug)]
pub struct Scrubber {
    /// Each name with its replacement, the longest name first.
    needles: Vec<(Vec<u8>, &'static str)>,
}

impl Scrubber {
    /// A scrubber for the user names `users` and the PC names `pcs`. A name shorter than 2
    /// bytes is ignored.
    pub fn new(users: &[&str], pcs: &[&str]) -> Self {
        let mut needles: Vec<(Vec<u8>, &'static str)> = Vec::new();
        let named = users
            .iter()
            .map(|name| (*name, USER_MARK))
            .chain(pcs.iter().map(|name| (*name, PC_MARK)));
        for (name, mark) in named {
            let name = name.trim();
            if name.len() < 2 {
                continue;
            }
            // ASCII letters match without case; for other letters add the lower and upper form.
            for form in [name.to_owned(), name.to_lowercase(), name.to_uppercase()] {
                let form = form.into_bytes();
                if !needles.iter().any(|(n, _)| n.eq_ignore_ascii_case(&form)) {
                    needles.push((form, mark));
                }
            }
        }
        needles.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        Self { needles }
    }

    /// The scrubber of this Windows session: `%USERNAME%`, the folder name of
    /// `%USERPROFILE%`, `%COMPUTERNAME%`, and `own_name` (`subtitles.own_name` of the config,
    /// the name that the owner gave to speaker 1) unless it is the default `You`.
    pub fn from_env(own_name: &str) -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let user = var("USERNAME");
        let profile = var("USERPROFILE");
        let profile_name = Path::new(&profile)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pc = var("COMPUTERNAME");
        Self::new(
            &[&user, &profile_name, Self::own_speaker_name(own_name)],
            &[&pc],
        )
    }

    /// `own_name` as a name to scrub, or "" for the default `You`: that word is no name, and
    /// its scrub would change each "you" of the logs.
    fn own_speaker_name(own_name: &str) -> &str {
        if own_name
            .trim()
            .eq_ignore_ascii_case(fn8_types::config::DEFAULT_OWN_NAME)
        {
            ""
        } else {
            own_name
        }
    }

    /// `text` with each name replaced.
    pub fn scrub(&self, text: &[u8]) -> Vec<u8> {
        let word = |b: u8| b.is_ascii_alphanumeric() || b >= 0x80;
        let mut out = Vec::with_capacity(text.len());
        let mut i = 0;
        while i < text.len() {
            if i == 0 || !word(text[i - 1]) {
                let found = self.needles.iter().find(|(needle, _)| {
                    let end = i + needle.len();
                    end <= text.len()
                        && text[i..end].eq_ignore_ascii_case(needle)
                        && (end == text.len() || !word(text[end]))
                });
                if let Some((needle, mark)) = found {
                    out.extend_from_slice(mark.as_bytes());
                    i += needle.len();
                    continue;
                }
            }
            out.push(text[i]);
            i += 1;
        }
        out
    }
}

/// A wall-clock time: date and time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Stamp {
    /// The time `unix_s` (seconds since 1970 UTC) at `offset_min` minutes east of UTC.
    pub fn from_unix(unix_s: i64, offset_min: i32) -> Self {
        let local = unix_s + i64::from(offset_min) * 60;
        let (days, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
        let (year, month, day) = civil_from_days(days);
        let secs = secs as u32;
        Self {
            year,
            month,
            day,
            hour: secs / 3600,
            minute: secs / 60 % 60,
            second: secs % 60,
        }
    }

    /// Seconds since 1970 for this time read as UTC.
    pub fn to_unix(self) -> i64 {
        days_from_civil(self.year, self.month, self.day) * 86_400
            + i64::from(self.hour * 3600 + self.minute * 60 + self.second)
    }

    /// `21:30`.
    fn clock(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// `2026-12-07 21:30`.
    fn date_clock(self) -> String {
        format!(
            "{}-{:02}-{:02} {}",
            self.year,
            self.month,
            self.day,
            self.clock()
        )
    }

    /// `2026-12-07-213005`, for the file name.
    fn file_stamp(self) -> String {
        format!(
            "{}-{:02}-{:02}-{:02}{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// The date of day `days` since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The day number since 1970-01-01 of a date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// One line of a log of `tracing`: `2026-12-07T20:30:05.123456Z  WARN message`.
struct LogLine<'a> {
    /// Seconds since 1970 UTC, or `None` for a line without a time.
    unix_s: Option<i64>,
    level: &'a str,
    message: &'a str,
}

impl<'a> LogLine<'a> {
    fn parse(line: &'a str) -> Self {
        let mut parts = line.trim_end().splitn(2, char::is_whitespace);
        let first = parts.next().unwrap_or("");
        let unix_s = parse_utc(first);
        if unix_s.is_none() {
            return Self {
                unix_s,
                level: "",
                message: line.trim(),
            };
        }
        let rest = parts.next().unwrap_or("").trim_start();
        let (level, message) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        Self {
            unix_s,
            level,
            message: message.trim(),
        }
    }
}

/// Seconds since 1970 of `2026-12-07T20:30:05[.fraction]Z`.
fn parse_utc(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !text.ends_with('Z') {
        return None;
    }
    let num = |range: std::ops::Range<usize>| text.get(range)?.parse::<u32>().ok();
    let stamp = Stamp {
        year: i64::from(num(0..4)?),
        month: num(5..7)?,
        day: num(8..10)?,
        hour: num(11..13)?,
        minute: num(14..16)?,
        second: num(17..19)?,
    };
    Some(stamp.to_unix())
}

/// A log file: its name in the folder and its text.
#[derive(Clone, Debug)]
pub struct LogFile {
    /// For example `fn8.log`.
    pub name: String,
    /// The bytes of the file.
    pub bytes: Vec<u8>,
}

/// Every `fn8*.log` of `dir` (recorder, app and updater, with the older numbered logs), by
/// name. A missing folder gives no file.
pub fn read_logs(dir: &Path) -> io::Result<Vec<LogFile>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut logs = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("fn8") && lower.ends_with(".log") && entry.file_type()?.is_file() {
            logs.push(LogFile {
                bytes: std::fs::read(entry.path())?,
                name,
            });
        }
    }
    logs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(logs)
}

/// Everything that the summary reads.
#[derive(Clone, Copy, Debug)]
pub struct SummaryInput<'a> {
    /// The fn8 version, for example `0.1.0 (abc1234)`.
    pub version: &'a str,
    /// The time of the export, seconds since 1970 UTC.
    pub now_unix_s: i64,
    /// The local time zone: minutes east of UTC.
    pub offset_min: i32,
    /// The live recorder status, or `None` when the recorder does not run.
    pub status: Option<&'a Status>,
    /// The logs of the folder.
    pub logs: &'a [LogFile],
    /// True when the zip holds `config.toml`.
    pub config_found: bool,
    /// The PC check of the export, or `None` when it did not run.
    pub pc_check: Option<&'a PcCheck>,
}

/// `summary.txt`.
pub fn summary(input: &SummaryInput<'_>) -> String {
    let local = |unix_s: i64| Stamp::from_unix(unix_s, input.offset_min);
    let text_of = |name: &str| {
        input
            .logs
            .iter()
            .find(|log| log.name.eq_ignore_ascii_case(name))
            .map(|log| String::from_utf8_lossy(&log.bytes).into_owned())
    };
    let recorder_log = text_of("fn8.log");
    let recorder_lines: Vec<LogLine<'_>> = recorder_log
        .as_deref()
        .unwrap_or("")
        .lines()
        .map(LogLine::parse)
        .collect();

    let mut out = String::new();
    let mut put = |line: String| {
        out.push_str(&line);
        out.push('\n');
    };
    put(format!(
        "fn8 log export, {}",
        local(input.now_unix_s).date_clock()
    ));
    put(String::new());
    put(format!("Version: {}", input.version));
    put(format!(
        "Recorder: {}",
        if input.status.is_some() {
            "runs"
        } else {
            "does not run"
        }
    ));
    put(format!("Buffer: {}", buffer_text(input.status)));
    if let Some(status) = input.status {
        // Need 14 of `design/v2/spec.md` section 21.14: a buffer that restarts each minute
        // looks good on each screen, so the summary counts the restarts.
        put(format!(
            "Buffer restarts since the recorder started: {}",
            status.buffer_restarts
        ));
    }
    if let Some(status) = input.status {
        let limit = match status.limit_bytes {
            0 => "no size limit".to_owned(),
            bytes => format!("limit {} MB", trim_mb(bytes)),
        };
        let encoder = match status.encoder.as_str() {
            "" => String::new(),
            line => format!(", {line}"),
        };
        put(format!(
            "Clip length: {} s, {limit}{encoder}",
            status.clip_seconds
        ));
    }
    put(press_text(input.status, &local));
    put(
        match recorder_lines
            .iter()
            .rev()
            .find(|line| line.message.starts_with("Saved "))
        {
            Some(line) => match line.unix_s {
                Some(at) => format!("Last save: {}, {}", local(at).clock(), line.message),
                None => format!("Last save: {}", line.message),
            },
            None => "Last save: none since the start of the recorder.".to_owned(),
        },
    );
    put(format!(
        "Settings file: {}",
        if input.config_found {
            "config.toml is in this zip."
        } else {
            "not found, so fn8 uses the default settings."
        }
    ));

    put(String::new());
    put("Known signs:".to_owned());
    let signs = signs(input.status, recorder_log.as_deref(), &recorder_lines);
    if signs.is_empty() {
        put("- No known sign of a problem.".to_owned());
    }
    for sign in signs {
        put(format!("- {sign}"));
    }

    put(String::new());
    put("PC check:".to_owned());
    for line in crate::pc_check::summary_lines(input.pc_check, &local) {
        put(line);
    }

    put(String::new());
    put(format!("Last {WARNINGS} warnings and errors:"));
    let warnings = warnings(input.logs);
    if warnings.is_empty() {
        put("- None.".to_owned());
    }
    for (at, name, message) in warnings {
        match at {
            Some(at) => put(format!("- {} {name}: {message}", local(at).date_clock())),
            None => put(format!("- {name}: {message}")),
        }
    }

    put(String::new());
    put("Files in this zip:".to_owned());
    put("- logs/: fn8.log (recorder), fn8-ui.log (app), fn8-update.log (updater), and the older logs with a number.".to_owned());
    put("- config.toml: the settings. system.txt: Windows, GPUs, monitors. status.json: the recorder state at the export. pc_check.json: the PC check.".to_owned());
    put(format!(
        "The Windows user name is replaced with {USER_MARK} and the PC name with {PC_MARK} in each file."
    ));
    out
}

/// The buffer state as words.
fn buffer_text(status: Option<&Status>) -> String {
    let Some(status) = status else {
        return "unknown, because the recorder does not run.".to_owned();
    };
    let source = match &status.game {
        Some(game) => format!("records {game}"),
        None => "records the desktop".to_owned(),
    };
    match status.state {
        RecorderState::Buffering => format!("on, {source}."),
        RecorderState::Saving => format!("on, {source}, a save runs."),
        RecorderState::Off if status.watching => "off, fn8 waits for a game.".to_owned(),
        RecorderState::Off => "off.".to_owned(),
        RecorderState::Error => format!(
            "error: {}.",
            status.error.as_deref().unwrap_or("no error text")
        ),
    }
}

/// The line of the last press of the save key.
fn press_text(status: Option<&Status>, local: &dyn Fn(i64) -> Stamp) -> String {
    let Some(status) = status else {
        return "Last F8 press: unknown, because the recorder does not run.".to_owned();
    };
    let Some(KeyPress {
        key,
        at_ms,
        buffer_on,
        result,
    }) = &status.last_press
    else {
        return "Last F8 press: none since the start of the recorder.".to_owned();
    };
    let at = local((*at_ms / 1000) as i64).clock();
    let buffer = if *buffer_on {
        "buffer on"
    } else {
        "buffer off"
    };
    let what = match result {
        PressResult::Saving => "the save still ran at the export".to_owned(),
        PressResult::Saved { bytes, .. } => format!("clip saved ({} MB)", trim_mb(*bytes)),
        PressResult::BufferOff => "no clip saved".to_owned(),
        PressResult::Test => "the key test of the app took the press, no clip saved".to_owned(),
        PressResult::SaveFailed { reason } => format!("save failed: {reason}"),
        PressResult::NoFrames => "no clip saved, because the buffer had no frames".to_owned(),
        PressResult::DiskFull { free_bytes } => format!(
            "no clip saved, because the disk was full ({} MB free)",
            trim_mb(*free_bytes)
        ),
    };
    format!("Last {key} press: {at}, {buffer}, {what}.")
}

/// The known signs of a problem.
fn signs(
    status: Option<&Status>,
    recorder_log: Option<&str>,
    lines: &[LogLine<'_>],
) -> Vec<String> {
    let mut signs = Vec::new();
    let has = |part: &str| lines.iter().any(|line| line.message.contains(part));
    match status {
        None => signs.push(
            "The recorder (fn8.exe) does not run, so F8 saves no clip. Start fn8 again.".to_owned(),
        ),
        Some(status) => {
            if status.state == RecorderState::Off && !status.watching {
                signs.push(
                    "The buffer is off, and fn8 does not wait for a game. Turn the buffer on."
                        .to_owned(),
                );
            }
            if let Some(error) = &status.error {
                signs.push(format!("The recorder reports an error: {error}"));
            }
        }
    }
    match recorder_log {
        None => signs.push("The recorder log fn8.log is missing.".to_owned()),
        Some(text) if text.trim().is_empty() => {
            signs.push("The recorder log fn8.log is empty.".to_owned());
        }
        Some(_) => {
            let game_now = status.is_some_and(|s| s.game.is_some());
            if !game_now && !lines.iter().any(|line| line.message.starts_with("Game: ")) {
                signs.push(
                    "No `Game:` line since the start of the recorder: no game was detected."
                        .to_owned(),
                );
            }
            let pressed = status.is_some_and(|s| s.last_press.is_some());
            if !pressed
                && !lines
                    .iter()
                    .any(|line| line.message.starts_with(PRESS_LINE))
            {
                signs.push(
                    "No F8 press reached fn8 since the start of the recorder. If you pressed F8, the game kept the key (for example a game that runs as administrator).".to_owned(),
                );
            }
            if has("gave no new frame") || has("window capture did not start") {
                signs.push(
                    "The game window gave no frames, so fn8 records the whole monitor of the game."
                        .to_owned(),
                );
            }
            let failed = lines
                .iter()
                .filter(|line| line.message.starts_with("Save failed"))
                .count();
            if failed > 0 {
                signs.push(format!(
                    "Saves that failed since the start of the recorder: {failed}."
                ));
            }
            if has("OVER THE LIMIT") {
                signs.push(
                    "A clip was larger than the size limit, so it was not on the clipboard."
                        .to_owned(),
                );
            }
        }
    }
    signs
}

/// The last [`WARNINGS`] warning and error lines of the current logs (not the numbered older
/// logs), the oldest first: `(time, file, message)`.
fn warnings(logs: &[LogFile]) -> Vec<(Option<i64>, String, String)> {
    const PROBLEMS: [&str; 4] = [
        "Save failed",
        "Cannot start the buffer",
        "Clipboard failed",
        "Video stopped",
    ];
    let mut found = Vec::new();
    for log in logs {
        let stem = log.name.trim_end_matches(".log");
        if stem.contains('.') {
            continue;
        }
        let text = String::from_utf8_lossy(&log.bytes);
        for line in text.lines().map(LogLine::parse) {
            let level = matches!(line.level, "WARN" | "ERROR");
            if level || PROBLEMS.iter().any(|p| line.message.starts_with(p)) {
                found.push((line.unix_s, log.name.clone(), line.message.to_owned()));
            }
        }
    }
    found.sort_by_key(|(at, _, _)| at.unwrap_or(i64::MIN));
    let skip = found.len().saturating_sub(WARNINGS);
    found.split_off(skip)
}

/// `18.42` for 18 420 000 bytes; `20` for 20 000 000.
fn trim_mb(bytes: u64) -> String {
    let text = format!("{:.2}", bytes as f64 / 1e6);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Everything that one export needs.
#[derive(Debug)]
pub struct ExportInput<'a> {
    /// The log folder, or `None` when fn8 has none (no `LOCALAPPDATA`): the zip then has no
    /// logs.
    pub log_dir: Option<&'a Path>,
    /// The settings file, if fn8 has one.
    pub config_path: Option<&'a Path>,
    /// The text of `system.txt`.
    pub system: String,
    /// The live recorder status, or `None` when the recorder does not run.
    pub status: Option<Status>,
    /// The PC check of the export, or `None` when it did not run.
    pub pc_check: Option<PcCheck>,
    /// The fn8 version, for example `0.1.0 (abc1234)`.
    pub version: String,
    /// The time of the export, seconds since 1970 UTC.
    pub now_unix_s: i64,
    /// The local time zone: minutes east of UTC.
    pub offset_min: i32,
    /// The names to replace.
    pub scrubber: Scrubber,
}

/// Why an export failed: the info bar below the row `Logs` (`design/v2/spec.md` section
/// 19.6). JSON: an object with the tag `kind`: `disk_full`, `no_access` or `other` with
/// `message`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogExportError {
    /// The disk of the Downloads folder is full.
    #[error("the disk of the Downloads folder is full")]
    DiskFull,
    /// The Downloads folder is missing, or fn8 cannot write to it.
    #[error("fn8 cannot write to the Downloads folder")]
    NoAccess,
    /// Each other error, with its text.
    #[error("{message}")]
    Other {
        /// The error text.
        message: String,
    },
}

impl LogExportError {
    /// The kind of an error of a write into the Downloads folder.
    pub fn of_write(err: &io::Error) -> Self {
        /// `ERROR_HANDLE_DISK_FULL` and `ERROR_DISK_FULL`.
        const DISK_FULL: [i32; 2] = [39, 112];
        /// `ERROR_FILE_NOT_FOUND`, `ERROR_PATH_NOT_FOUND`, `ERROR_ACCESS_DENIED`.
        const NO_ACCESS: [i32; 3] = [2, 3, 5];
        match (err.kind(), err.raw_os_error()) {
            (io::ErrorKind::StorageFull, _) => Self::DiskFull,
            (_, Some(code)) if DISK_FULL.contains(&code) => Self::DiskFull,
            (io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied, _) => Self::NoAccess,
            (_, Some(code)) if NO_ACCESS.contains(&code) => Self::NoAccess,
            _ => Self::Other {
                message: format!("cannot write the log zip: {err}"),
            },
        }
    }

    /// An error that is not about the Downloads folder.
    pub fn other(what: &str, err: impl std::fmt::Display) -> Self {
        Self::Other {
            message: format!("{what}: {err}"),
        }
    }
}

/// Writes the zip into `out_dir` (the Downloads folder) and returns its path and size. The
/// zip goes first to a `.part` file that is renamed at the end, so a failed export leaves no
/// part of a zip. A missing `out_dir` gives [`LogExportError::NoAccess`]: fn8 does not make
/// the Downloads folder.
pub fn export(input: &ExportInput<'_>, out_dir: &Path) -> Result<(PathBuf, u64), LogExportError> {
    let logs = match input.log_dir {
        Some(dir) => {
            read_logs(dir).map_err(|e| LogExportError::other("cannot read the logs", e))?
        }
        None => Vec::new(),
    };
    let config = match input.config_path.map(std::fs::read) {
        Some(Ok(bytes)) => Some(bytes),
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => {
            return Err(LogExportError::other("cannot read the settings file", e));
        }
        _ => None,
    };
    let summary = summary(&SummaryInput {
        version: &input.version,
        now_unix_s: input.now_unix_s,
        offset_min: input.offset_min,
        status: input.status.as_ref(),
        logs: &logs,
        config_found: config.is_some(),
        pc_check: input.pc_check.as_ref(),
    });
    let status = serde_json::to_vec_pretty(&input.status)
        .map_err(|e| LogExportError::other("cannot write status.json", e))?;
    let pc_check = serde_json::to_vec_pretty(&input.pc_check)
        .map_err(|e| LogExportError::other("cannot write pc_check.json", e))?;

    let mut entries: Vec<(String, Vec<u8>)> = vec![("summary.txt".to_owned(), summary.into())];
    entries.extend(
        logs.into_iter()
            .map(|log| (format!("logs/{}", log.name), log.bytes)),
    );
    if let Some(config) = config {
        entries.push(("config.toml".to_owned(), config));
    }
    entries.push(("system.txt".to_owned(), input.system.clone().into()));
    entries.push(("status.json".to_owned(), status));
    entries.push(("pc_check.json".to_owned(), pc_check));

    if !out_dir.is_dir() {
        return Err(LogExportError::NoAccess);
    }
    let made = Stamp::from_unix(input.now_unix_s, input.offset_min);
    let path = free_name(out_dir, &format!("fn8-logs-{}", made.file_stamp()));
    let part = path.with_extension("zip.part");
    let written = write_zip(&part, &entries, &input.scrubber, made)
        .and_then(|()| std::fs::rename(&part, &path))
        .and_then(|()| std::fs::metadata(&path));
    match written {
        Ok(meta) => Ok((path, meta.len())),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(LogExportError::of_write(&e))
        }
    }
}

/// `<stem>.zip` in `dir`, or `<stem>-2.zip` and so on when the name is taken.
fn free_name(dir: &Path, stem: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.zip"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.zip"));
        n += 1;
    }
    path
}

/// Writes `entries` (name, bytes) as a zip with deflate, each one scrubbed.
fn write_zip(
    path: &Path,
    entries: &[(String, Vec<u8>)],
    scrubber: &Scrubber,
    made: Stamp,
) -> io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let mut options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let time = zip::DateTime::from_date_and_time(
        u16::try_from(made.year).unwrap_or(1980),
        made.month as u8,
        made.day as u8,
        made.hour as u8,
        made.minute as u8,
        made.second as u8,
    );
    if let Ok(time) = time {
        options = options.last_modified_time(time);
    }
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), options)
            .map_err(io::Error::other)?;
        zip.write_all(&scrubber.scrub(bytes))?;
    }
    zip.finish()
        .map_err(io::Error::other)?
        .into_inner()
        .map_err(|e| e.into_error())?
        .sync_all()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// 2026-12-07 20:30:00 UTC.
    const NOW: i64 = 1_796_675_400;

    fn status(result: Option<PressResult>) -> Status {
        Status {
            state: RecorderState::Buffering,
            game: Some("Valorant".into()),
            clip_seconds: 30,
            limit_bytes: 20_000_000,
            encoder: "h264_nvenc 1600x900 60 fps 4.94 Mbps".into(),
            last_press: result.map(|result| KeyPress {
                key: "F8".into(),
                at_ms: NOW as u64 * 1000,
                buffer_on: result != PressResult::BufferOff,
                result,
            }),
            ..Status::default()
        }
    }

    fn summary_of(status: Option<&Status>, logs: &[LogFile]) -> String {
        summary(&SummaryInput {
            version: "0.1.0",
            now_unix_s: NOW + 300,
            offset_min: 60,
            status,
            logs,
            config_found: true,
            pc_check: None,
        })
    }

    fn log(name: &str, text: &str) -> LogFile {
        LogFile {
            name: name.into(),
            bytes: text.as_bytes().to_vec(),
        }
    }

    #[test]
    fn the_scrub_replaces_each_form_of_the_names_and_nothing_else() {
        let scrubber = Scrubber::new(&["Sam", "Sam"], &["SAM-PC"]);
        let text = concat!(
            r"C:\Users\Sam\Videos\fn8 C:/Users/Sam/AppData {'p':'C:\\Users\\Sam\\x'} SAM sam",
            " SAM-PC sam-pc Samsung Samuel SAM_x ",
            r"\\SAM-PC\share",
        );
        let want = concat!(
            r"C:\Users\<user>\Videos\fn8 C:/Users/<user>/AppData {'p':'C:\\Users\\<user>\\x'} <user> <user>",
            " <pc> <pc> Samsung Samuel <user>_x ",
            r"\\<pc>\share",
        );
        assert_eq!(
            String::from_utf8(scrubber.scrub(text.as_bytes())).unwrap(),
            want
        );
        // Invalid UTF-8 and other bytes stay.
        let bytes = [0xFF, b' ', b'S', b'a', b'm', 0x00, 0xC3];
        assert_eq!(
            scrubber.scrub(&bytes),
            [&[0xFF, b' '][..], b"<user>", &[0x00, 0xC3]].concat()
        );
        // A non-ASCII name also matches in its other letter case.
        let scrubber = Scrubber::new(&["Élise"], &[]);
        assert_eq!(scrubber.scrub("ÉLISE élise".as_bytes()), b"<user> <user>");
        // A name of one letter is ignored.
        assert_eq!(Scrubber::new(&["a"], &[""]).scrub(b"a b"), b"a b");
    }

    #[test]
    fn the_scrub_hides_the_own_speaker_name_but_never_the_word_you() {
        assert_eq!(Scrubber::own_speaker_name("Mira"), "Mira");
        assert_eq!(Scrubber::own_speaker_name(" you "), "");
        let scrubber = Scrubber::new(&[Scrubber::own_speaker_name("Mira")], &[]);
        assert_eq!(
            scrubber.scrub(b"own_name = \"Mira\""),
            b"own_name = \"<user>\""
        );
        let scrubber = Scrubber::new(&[Scrubber::own_speaker_name("You")], &[]);
        assert_eq!(scrubber.scrub(b"you pressed F8"), b"you pressed F8");
    }

    #[test]
    fn the_time_converts_to_the_local_clock() {
        let stamp = Stamp::from_unix(NOW, 60);
        assert_eq!(stamp.date_clock(), "2026-12-07 21:30");
        assert_eq!(stamp.file_stamp(), "2026-12-07-213000");
        assert_eq!(Stamp::from_unix(0, 0).date_clock(), "1970-01-01 00:00");
        assert_eq!(
            Stamp::from_unix(951_825_600, 0).date_clock(),
            "2000-02-29 12:00"
        );
        assert_eq!(parse_utc("2026-12-07T20:30:00.123456Z"), Some(NOW));
        assert_eq!(parse_utc("2026-12-07 20:30"), None);
        assert_eq!(Stamp::from_unix(NOW, 60).to_unix(), NOW + 3600);
    }

    #[test]
    fn the_summary_names_the_last_press_and_its_result_for_each_kind() {
        let kinds = [
            (
                Some(PressResult::Saved {
                    path: r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4".into(),
                    bytes: 18_420_000,
                }),
                "Last F8 press: 21:30, buffer on, clip saved (18.42 MB).",
            ),
            (
                Some(PressResult::BufferOff),
                "Last F8 press: 21:30, buffer off, no clip saved.",
            ),
            (
                Some(PressResult::SaveFailed {
                    reason: "disk full".into(),
                }),
                "Last F8 press: 21:30, buffer on, save failed: disk full.",
            ),
            (
                Some(PressResult::NoFrames),
                "Last F8 press: 21:30, buffer on, no clip saved, because the buffer had no frames.",
            ),
            (
                Some(PressResult::Saving),
                "Last F8 press: 21:30, buffer on, the save still ran at the export.",
            ),
            (
                Some(PressResult::Test),
                "Last F8 press: 21:30, buffer on, the key test of the app took the press, no clip saved.",
            ),
            (None, "Last F8 press: none since the start of the recorder."),
        ];
        let logs = [log(
            "fn8.log",
            "2026-12-07T20:00:00.000000Z  INFO fn8 runs.\n2026-12-07T20:01:00.000000Z  INFO Game: Valorant (VALORANT-Win64-Shipping.exe, process 4242).\n",
        )];
        for (result, line) in kinds {
            let no_press = result.is_none();
            let status = status(result);
            let text = summary_of(Some(&status), &logs);
            assert!(text.contains(&format!("\n{line}\n")), "{line}\n{text}");
            assert!(
                text.starts_with("fn8 log export, 2026-12-07 21:35\n"),
                "{text}"
            );
            assert!(text.contains("Buffer: on, records Valorant."), "{text}");
            assert_eq!(text.contains("No F8 press reached fn8"), no_press, "{text}");
        }
        let text = summary_of(None, &logs);
        assert!(text.contains("Last F8 press: unknown, because the recorder does not run."));
        assert!(text.contains("The recorder (fn8.exe) does not run"));
    }

    #[test]
    fn the_summary_shows_the_last_save_warnings_and_signs() {
        let recorder = concat!(
            "2026-12-07T20:00:00.000000Z  INFO fn8 runs.\n",
            "2026-12-07T20:00:01.000000Z  WARN cannot list the GPUs: test\n",
            "2026-12-07T20:10:00.000000Z  INFO Saved C:\\Users\\Sam\\Videos\\fn8\\Desktop\\Desktop 1.mp4 | 18.42 / 20 MB\n",
            "2026-12-07T20:20:00.000000Z  INFO Save failed: disk full\n",
        );
        let ui = concat!(
            "2026-12-07T20:05:00.000000Z  WARN fn8_ui: cannot start the recorder: test\n",
            "2026-12-07T20:15:00.000000Z ERROR fn8_ui::export_queue: export failed\n",
        );
        let older = "2026-12-07T19:00:00.000000Z  WARN an old warning\n";
        let logs = [
            log("fn8-ui.log", ui),
            log("fn8.1.log", older),
            log("fn8.log", recorder),
        ];
        let status = Status {
            state: RecorderState::Off,
            game: None,
            buffer_restarts: 3,
            ..status(None)
        };
        let text = summary_of(Some(&status), &logs);
        assert!(
            text.contains("Buffer restarts since the recorder started: 3\n"),
            "{text}"
        );
        assert!(
            text.contains(r"Last save: 21:10, Saved C:\Users\Sam\Videos\fn8\Desktop\Desktop 1.mp4 | 18.42 / 20 MB"),
            "{text}"
        );
        assert!(text.contains("- No `Game:` line since the start"), "{text}");
        assert!(
            text.contains("- The buffer is off, and fn8 does not wait"),
            "{text}"
        );
        assert!(
            text.contains("- Saves that failed since the start of the recorder: 1."),
            "{text}"
        );
        let warnings: Vec<&str> = text
            .split("Last 5 warnings and errors:\n")
            .nth(1)
            .unwrap()
            .lines()
            .take_while(|line| line.starts_with("- "))
            .collect();
        assert_eq!(
            warnings,
            [
                "- 2026-12-07 21:00 fn8.log: cannot list the GPUs: test",
                "- 2026-12-07 21:05 fn8-ui.log: fn8_ui: cannot start the recorder: test",
                "- 2026-12-07 21:15 fn8-ui.log: fn8_ui::export_queue: export failed",
                "- 2026-12-07 21:20 fn8.log: Save failed: disk full",
            ]
        );
    }

    /// The bytes of each entry of the zip at `path`, in order.
    fn unzip(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        (0..zip.len())
            .map(|index| {
                let mut entry = zip.by_index(index).unwrap();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                (entry.name().unwrap().into_owned(), bytes)
            })
            .collect()
    }

    #[test]
    fn the_export_writes_a_scrubbed_zip_with_the_summary_first_and_every_log() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let fixture = concat!(
            "2026-12-07T20:00:00.000000Z  INFO fn8 runs.\n",
            "2026-12-07T20:00:01.000000Z  INFO Clip folder C:\\Users\\Sam\\Videos\\fn8\n",
            "2026-12-07T20:00:02.000000Z  INFO forward C:/Users/Sam/AppData/Local/fn8\n",
            "2026-12-07T20:00:03.000000Z  INFO json {\"path\":\"C:\\\\Users\\\\Sam\\\\Videos\"}\n",
            "2026-12-07T20:00:04.000000Z  INFO pipe of SAM on SAM-PC, Discord and Spotify run\n",
        );
        let names = [
            "fn8.log",
            "fn8.1.log",
            "fn8.4.log",
            "fn8-ui.log",
            "fn8-ui.2.log",
            "fn8-update.log",
            "fn8-update.1.log",
        ];
        for name in names {
            std::fs::write(logs.join(name), fixture).unwrap();
        }
        // Not a log of fn8: it stays out.
        std::fs::write(logs.join("other.log"), "Sam").unwrap();
        let config = temp.path().join("config.toml");
        std::fs::write(&config, "[clips]\nfolder = 'C:\\Users\\Sam\\Videos\\fn8'\n").unwrap();
        let downloads = temp.path().join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let input = ExportInput {
            log_dir: Some(&logs),
            config_path: Some(&config),
            system: "Monitor 1: SAM-PC 2560x1440, 165 Hz\n".into(),
            status: Some(status(Some(PressResult::Saved {
                path: r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4".into(),
                bytes: 18_420_000,
            }))),
            pc_check: Some(crate::pc_check::sample_pc_check()),
            version: "0.1.0".into(),
            now_unix_s: NOW,
            offset_min: 60,
            scrubber: Scrubber::new(&["Sam"], &["SAM-PC"]),
        };

        let (path, bytes) = export(&input, &downloads).unwrap();
        assert_eq!(path, downloads.join("fn8-logs-2026-12-07-213000.zip"));
        assert_eq!(bytes, std::fs::metadata(&path).unwrap().len());
        let (second, _) = export(&input, &downloads).unwrap();
        assert_eq!(second, downloads.join("fn8-logs-2026-12-07-213000-2.zip"));
        let left: Vec<_> = std::fs::read_dir(&downloads).unwrap().collect();
        assert_eq!(left.len(), 2, "no .part file stays");

        let entries = unzip(&path);
        let order: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            order,
            [
                "summary.txt",
                "logs/fn8-ui.2.log",
                "logs/fn8-ui.log",
                "logs/fn8-update.1.log",
                "logs/fn8-update.log",
                "logs/fn8.1.log",
                "logs/fn8.4.log",
                "logs/fn8.log",
                "config.toml",
                "system.txt",
                "status.json",
                "pc_check.json",
            ]
        );

        // Not one form of the user name or the PC name stays, in any file.
        for (name, bytes) in &entries {
            let text = String::from_utf8(bytes.clone()).unwrap().to_lowercase();
            assert_eq!(text.matches("sam").count(), 0, "{name}: {text}");
        }
        // Every other byte stays: each log is the fixture with the names replaced.
        let scrubbed = fixture
            .replace("SAM-PC", "<pc>")
            .replace("Sam", "<user>")
            .replace("SAM", "<user>");
        for (name, bytes) in entries.iter().filter(|(n, _)| n.starts_with("logs/")) {
            assert_eq!(String::from_utf8_lossy(bytes), scrubbed, "{name}");
        }
        let entry = |name: &str| {
            let (_, bytes) = entries.iter().find(|(n, _)| n == name).unwrap();
            String::from_utf8(bytes.clone()).unwrap()
        };
        assert_eq!(
            entry("config.toml"),
            "[clips]\nfolder = 'C:\\Users\\<user>\\Videos\\fn8'\n"
        );
        assert_eq!(entry("system.txt"), "Monitor 1: <pc> 2560x1440, 165 Hz\n");
        let status: Status = serde_json::from_str(&entry("status.json")).unwrap();
        assert_eq!(status.game.as_deref(), Some("Valorant"));
        let summary = entry("summary.txt");
        assert!(summary.contains("Last F8 press: 21:30, buffer on, clip saved (18.42 MB)."));
        // The section `PC check`: blocks first, info last, and the path of the disk finding is
        // scrubbed (the check above).
        let section: Vec<&str> = summary
            .split("PC check:\n")
            .nth(1)
            .unwrap()
            .lines()
            .take_while(|line| !line.is_empty())
            .collect();
        assert!(section[0].starts_with("Run at 21:30, "), "{summary}");
        assert!(section[1].starts_with("- [blocks] "), "{summary}");
        assert!(
            section.last().unwrap().starts_with("- [info] "),
            "{summary}"
        );
        assert!(
            summary
                .contains(r"GB free on the disk of the clip folder (C:\Users\<user>\Videos\fn8)."),
            "{summary}"
        );
        let check: Option<PcCheck> = serde_json::from_str(&entry("pc_check.json")).unwrap();
        assert_eq!(
            check.unwrap().findings.len(),
            crate::pc_check::sample_pc_check().findings.len()
        );
        // Game and app names stay.
        assert!(entry("logs/fn8.log").contains("Discord and Spotify"));
    }

    #[test]
    fn a_missing_log_folder_and_settings_file_still_give_a_zip() {
        let temp = tempfile::tempdir().unwrap();
        let no_logs = temp.path().join("no logs");
        for log_dir in [Some(no_logs.as_path()), None] {
            let input = ExportInput {
                log_dir,
                config_path: Some(&temp.path().join("no config.toml")),
                system: String::new(),
                status: None,
                pc_check: None,
                version: "0.1.0".into(),
                now_unix_s: NOW,
                offset_min: 0,
                scrubber: Scrubber::new(&[], &[]),
            };
            let (path, _) = export(&input, temp.path()).unwrap();
            let entries = unzip(&path);
            let order: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(
                order,
                ["summary.txt", "system.txt", "status.json", "pc_check.json"]
            );
            // The recorder does not run: no live state. The check did not run.
            assert_eq!(entries[2].1, b"null");
            assert_eq!(entries[3].1, b"null");
            let summary = String::from_utf8(entries[0].1.clone()).unwrap();
            assert!(summary.contains("Recorder: does not run"), "{summary}");
            assert!(
                summary.contains("The recorder log fn8.log is missing."),
                "{summary}"
            );
            assert!(summary.contains("Settings file: not found"), "{summary}");
            assert!(
                summary.contains("PC check:\n- The check did not run.\n"),
                "{summary}"
            );
            std::fs::remove_file(path).unwrap();
        }
    }

    fn input_for(log_dir: &Path) -> ExportInput<'_> {
        ExportInput {
            log_dir: Some(log_dir),
            config_path: None,
            system: String::new(),
            status: Some(status(Some(PressResult::Saving))),
            pc_check: None,
            version: "0.1.0".into(),
            now_unix_s: NOW,
            offset_min: 60,
            scrubber: Scrubber::new(&["Sam"], &["SAM-PC"]),
        }
    }

    #[test]
    fn a_failed_export_names_its_kind_and_leaves_no_part_of_a_zip() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("fn8.log"), "Sam").unwrap();

        // A missing Downloads folder: `no_access`, and fn8 does not make it.
        let missing = temp.path().join("Downloads");
        let err = export(&input_for(&logs), &missing).unwrap_err();
        assert_eq!(err, LogExportError::NoAccess);
        assert!(!missing.exists());

        // A write that fails in the folder leaves no zip.
        let downloads = temp.path().join("Downloads2");
        std::fs::create_dir_all(&downloads).unwrap();
        // A folder with the name of the part file makes the create fail.
        std::fs::create_dir(downloads.join("fn8-logs-2026-12-07-213000.zip.part")).unwrap();
        assert!(export(&input_for(&logs), &downloads).is_err());
        let left: Vec<String> = std::fs::read_dir(&downloads)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            left,
            ["fn8-logs-2026-12-07-213000.zip.part"],
            "only the folder of the test"
        );

        // The kinds of the write errors of Windows.
        let os = io::Error::from_raw_os_error;
        assert_eq!(LogExportError::of_write(&os(112)), LogExportError::DiskFull);
        assert_eq!(LogExportError::of_write(&os(39)), LogExportError::DiskFull);
        assert_eq!(LogExportError::of_write(&os(5)), LogExportError::NoAccess);
        assert_eq!(LogExportError::of_write(&os(3)), LogExportError::NoAccess);
        assert!(matches!(
            LogExportError::of_write(&os(1117)),
            LogExportError::Other { .. }
        ));

        // The JSON that the window reads.
        let json = |err: &LogExportError| serde_json::to_string(err).unwrap();
        assert_eq!(json(&LogExportError::DiskFull), r#"{"kind":"disk_full"}"#);
        assert_eq!(json(&LogExportError::NoAccess), r#"{"kind":"no_access"}"#);
        assert_eq!(
            json(&LogExportError::other("cannot read the logs", "denied")),
            r#"{"kind":"other","message":"cannot read the logs: denied"}"#
        );
    }

    #[test]
    fn the_export_of_a_full_log_folder_takes_2_s_or_less() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        // A full folder: each log of a long session. The recorder writes a status line each
        // 10 s (about 90 kB an hour); 1 MB is more than 10 hours. The updater moves its log at
        // 1 MB (`fn8-update` LOG_LIMIT).
        let line = "2026-12-07T20:00:00.000000Z  INFO Buffer Valorant (window) | ring 30.0 s 18.4 MB | 60.0 fps | 0 dropped | C:\\Users\\Sam\\AppData\\Local\\fn8 on SAM-PC\n";
        let full = line.repeat(1_000_000 / line.len());
        let mut names: Vec<String> = Vec::new();
        for base in ["fn8", "fn8-ui"] {
            for index in 0..fn8_types::logs::KEEP_LOGS {
                names.push(fn8_types::logs::log_name(base, index));
            }
        }
        names.extend(["fn8-update.log".to_owned(), "fn8-update.1.log".to_owned()]);
        for name in &names {
            std::fs::write(logs.join(name), &full).unwrap();
        }
        let downloads = temp.path().join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();

        let start = std::time::Instant::now();
        let (path, bytes) = export(&input_for(&logs), &downloads).unwrap();
        let took = start.elapsed();
        println!(
            "export of {} logs ({} MB): {} ms, zip {} kB",
            names.len(),
            names.len() * full.len() / 1_000_000,
            took.as_millis(),
            bytes / 1000
        );
        assert!(took.as_secs_f64() <= 2.0, "the export took {took:?}");
        assert_eq!(unzip(&path).len(), names.len() + 4);
    }
}
