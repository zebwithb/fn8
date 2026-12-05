//! The clip library as the library screen shows it, read without a write to the owner's files.
//!
//! [`Library::open`](fn8_library::Library::open) runs migrations and sets WAL mode, which are
//! writes. So [`load_library`] copies `library.db` (and its `-wal` file) into a temp folder
//! and opens the copy. The clip files are only read.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use fn8_library::{ClipFilter, Library};
use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;

/// Why the library cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// `APPDATA`, `LOCALAPPDATA` or `USERPROFILE` is not set.
    #[error("environment variable {0} is not set")]
    Env(&'static str),
    /// A file could not be read or copied.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The config file is not valid TOML.
    #[error("config: {0}")]
    Config(#[from] toml::de::Error),
    /// The library database could not be read.
    #[error("library: {0}")]
    Library(#[from] fn8_library::LibraryError),
}

/// A local calendar time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalTime {
    /// Calendar year.
    pub year: i32,
    /// Month, 1 to 12.
    pub month: u32,
    /// Day of the month, 1 to 31.
    pub day: u32,
    /// Hour, 0 to 23.
    pub hour: u32,
    /// Minute, 0 to 59.
    pub minute: u32,
}

impl LocalTime {
    /// Days since 1970-01-01 of this date (proleptic Gregorian calendar).
    pub fn day_number(&self) -> i64 {
        let (y, m) = if self.month <= 2 {
            (i64::from(self.year) - 1, i64::from(self.month) + 9)
        } else {
            (i64::from(self.year), i64::from(self.month) - 3)
        };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * m + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
}

/// Converts Unix milliseconds (UTC) to the local time of this PC.
pub fn local_time(unix_ms: i64) -> LocalTime {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // FILETIME counts 100 ns steps since 1601-01-01.
    let ticks = (unix_ms.max(0) as u64) * 10_000 + 116_444_736_000_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: both pointers point to live stack values of the right type.
    let ok = unsafe {
        FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    let t = if ok { local } else { utc };
    LocalTime {
        year: i32::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
    }
}

/// The current Unix time in milliseconds.
pub fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The library screen's data: the clips, the game list and the storage line.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryData {
    /// Clips, newest first.
    pub clips: Vec<ClipMeta>,
    /// Games and their clip counts, most clips first.
    pub games: Vec<(String, usize)>,
    /// The clip folder.
    pub folder: PathBuf,
    /// Bytes of all clips.
    pub used_bytes: u64,
    /// Storage cap, if the owner set one.
    pub cap_bytes: Option<u64>,
    /// The size limit for clips without their own limit (`clip.limit_bytes`).
    pub default_limit: u64,
}

impl LibraryData {
    /// Builds the screen data from clips in any order.
    pub fn new(
        mut clips: Vec<ClipMeta>,
        folder: PathBuf,
        cap_bytes: Option<u64>,
        default_limit: u64,
    ) -> LibraryData {
        clips.sort_by_key(|c| Reverse(c.created_unix_ms));
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for clip in &clips {
            *counts.entry(clip.game.as_str()).or_default() += 1;
        }
        let mut games: Vec<(String, usize)> =
            counts.into_iter().map(|(g, n)| (g.to_owned(), n)).collect();
        games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let used_bytes = clips.iter().map(|c| c.bytes).sum();
        LibraryData {
            clips,
            games,
            folder,
            used_bytes,
            cap_bytes,
            default_limit,
        }
    }

    /// The size limit of `clip`.
    pub fn limit_of(&self, clip: &ClipMeta) -> u64 {
        clip.limit_bytes.unwrap_or(self.default_limit)
    }
}

/// The paths of the current Windows user: `(config.toml, library.db, default clip folder)`.
pub fn user_paths() -> Result<(PathBuf, PathBuf, PathBuf), LoadError> {
    let var = |name: &'static str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .ok_or(LoadError::Env(name))
    };
    Ok((
        var("APPDATA")?.join("fn8").join("config.toml"),
        var("LOCALAPPDATA")?.join("fn8").join("library.db"),
        var("USERPROFILE")?.join("Videos").join("fn8"),
    ))
}

/// Reads the owner's library without a write to the config, the database or the clips.
/// `scratch` receives the copy of the database; the caller deletes it.
pub fn load_library(scratch: &Path) -> Result<LibraryData, LoadError> {
    let (config_path, db_path, default_folder) = user_paths()?;
    let config: Config = match fs::read_to_string(&config_path) {
        Ok(text) => toml::from_str(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e.into()),
    };
    let folder = config.storage.folder.clone().unwrap_or(default_folder);
    fs::create_dir_all(scratch)?;
    let copy = scratch.join("library.db");
    fs::copy(&db_path, &copy)?;
    let wal = db_path.with_extension("db-wal");
    if wal.exists() {
        fs::copy(&wal, copy.with_extension("db-wal"))?;
    }
    let clips = Library::open(&copy, &folder)?.list(&ClipFilter::default())?;
    Ok(LibraryData::new(
        clips,
        folder,
        config.storage.cap_bytes,
        config.clip.limit_bytes,
    ))
}

/// `18.4/20 MB`: size, slash, limit, unit (design v2 section 3.7). 1 MB = 1,000,000 bytes.
pub fn size_badge(bytes: u64, limit: u64) -> String {
    let mb = |b: u64| b as f64 / 1_000_000.0;
    let limit_text = if limit.is_multiple_of(1_000_000) {
        format!("{}", limit / 1_000_000)
    } else {
        format!("{:.1}", mb(limit))
    };
    format!("{:.1}/{limit_text} MB", mb(bytes))
}

/// `3.2/50 GB`, or `0.4 GB` without a cap.
pub fn storage_line(used: u64, cap: Option<u64>) -> String {
    let gb = |b: u64| b as f64 / 1e9;
    match cap {
        Some(cap) => format!("{:.1}/{:.0} GB", gb(used), gb(cap)),
        None => format!("{:.1} GB", gb(used)),
    }
}

/// `0:30` or `1:00`: a clip length.
pub fn length_text(ms: u32) -> String {
    let s = (ms + 500) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The day header of a clip (design v2 section 3.7) without the count: `TODAY`,
/// `YESTERDAY`, or `WED 2 DEC`.
pub fn day_header(clip: LocalTime, today: LocalTime) -> String {
    const DAYS: [&str; 7] = ["THU", "FRI", "SAT", "SUN", "MON", "TUE", "WED"];
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let n = clip.day_number();
    match today.day_number() - n {
        0 => "TODAY".to_owned(),
        1 => "YESTERDAY".to_owned(),
        _ => format!(
            "{} {} {}",
            DAYS[n.rem_euclid(7) as usize],
            clip.day,
            MONTHS[(clip.month as usize).clamp(1, 12) - 1]
        ),
    }
}

/// A game name for the screen: `Overwatch.exe` shows as `Overwatch`.
pub fn game_name(game: &str) -> &str {
    game.strip_suffix(".exe")
        .or_else(|| game.strip_suffix(".EXE"))
        .unwrap_or(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_and_lines_follow_design_v2_formats() {
        assert_eq!(size_badge(18_400_000, 20_000_000), "18.4/20 MB");
        assert_eq!(size_badge(47_100_000, 50_000_000), "47.1/50 MB");
        assert_eq!(
            storage_line(3_200_000_000, Some(50_000_000_000)),
            "3.2/50 GB"
        );
        assert_eq!(storage_line(84_000_000, None), "0.1 GB");
        assert_eq!(length_text(30_000), "0:30");
        assert_eq!(length_text(59_600), "1:00");
        assert_eq!(game_name("Overwatch.exe"), "Overwatch");
    }

    #[test]
    fn day_headers() {
        let at = |day| LocalTime {
            year: 2026,
            month: 12,
            day,
            hour: 12,
            minute: 0,
        };
        assert_eq!(day_header(at(5), at(5)), "TODAY");
        assert_eq!(day_header(at(4), at(5)), "YESTERDAY");
        // 2026-12-02 is a Wednesday.
        assert_eq!(day_header(at(2), at(5)), "WED 2 DEC");
        assert_eq!(
            at(1).day_number()
                - LocalTime {
                    day: 1,
                    month: 1,
                    year: 1970,
                    hour: 0,
                    minute: 0
                }
                .day_number(),
            20_788
        );
    }

    #[test]
    fn games_sort_by_count_then_name() {
        let clip = |game: &str, t| ClipMeta {
            path: PathBuf::from(format!("{game}{t}.mp4")),
            game: game.into(),
            created_unix_ms: t,
            duration_ms: 30_000,
            bytes: 1,
            limit_bytes: None,
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
        };
        let data = LibraryData::new(
            vec![clip("B", 1), clip("A", 3), clip("B", 2)],
            PathBuf::new(),
            None,
            20_000_000,
        );
        assert_eq!(data.games, vec![("B".into(), 2), ("A".into(), 1)]);
        assert_eq!(data.clips[0].created_unix_ms, 3);
        assert_eq!(data.used_bytes, 3);
    }
}
