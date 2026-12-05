//! The files that describe a build: `manifest.json` in each package and `version.json` in
//! the install folder, and the order of builds.

use std::cmp::Ordering;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// The manifest file in a package folder.
pub const MANIFEST_FILE: &str = "manifest.json";
/// The version file in the install folder (`app\version.json`).
pub const VERSION_FILE: &str = "version.json";
/// The files that each package must have.
pub const REQUIRED_FILES: [&str; 3] = ["fn8.exe", "fn8-ui.exe", "fn8-update.exe"];

/// A version `major.minor.patch`. `scripts/publish.ps1` uses the workspace version for
/// major and minor and the number of commits for patch, so each new commit is a higher
/// version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// The first number.
    pub major: u32,
    /// The second number.
    pub minor: u32,
    /// The third number.
    pub patch: u32,
}

impl Version {
    /// Parses `1.2.3`. Other forms are `None`.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|part| {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                None
            } else {
                part.parse::<u32>().ok()
            }
        });
        let version = Version {
            major: parts.next()??,
            minor: parts.next()??,
            patch: parts.next()??,
        };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// `version.json` of the install folder: which build is installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionInfo {
    /// For example `0.1.412`.
    pub version: String,
    /// The short git commit, for example `fc74e60`.
    pub sha: String,
    /// The build time in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub built_at: String,
}

impl VersionInfo {
    /// Checks the version and the time format. Returns the reason of the first error.
    pub fn validate(&self) -> Result<(), String> {
        if Version::parse(&self.version).is_none() {
            return Err(format!(
                "version {:?} is not major.minor.patch",
                self.version
            ));
        }
        if self.sha.is_empty() || !self.sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("sha {:?} is not a git commit", self.sha));
        }
        if !is_utc_stamp(&self.built_at) {
            return Err(format!(
                "built_at {:?} is not YYYY-MM-DDTHH:MM:SSZ",
                self.built_at
            ));
        }
        Ok(())
    }

    /// The build order: the higher version first, then the later build time. Call it only
    /// on validated values.
    pub fn order(&self, other: &VersionInfo) -> Ordering {
        let version = |info: &VersionInfo| Version::parse(&info.version);
        version(self)
            .cmp(&version(other))
            .then_with(|| self.built_at.cmp(&other.built_at))
    }

    /// True if `self` is a later build than `installed`. Nothing installed: always true.
    pub fn is_newer_than(&self, installed: Option<&VersionInfo>) -> bool {
        installed.is_none_or(|installed| self.order(installed) == Ordering::Greater)
    }

    /// The package folder name: `<version>+<sha>`.
    pub fn package_name(&self) -> String {
        format!("{}+{}", self.version, self.sha)
    }

    /// Reads and checks a `version.json`.
    pub fn read(path: &Path) -> Result<VersionInfo, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let info: VersionInfo =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        info.validate()?;
        Ok(info)
    }
}

/// One file of a package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// The path inside the package, with `/` between folders.
    pub path: String,
    /// SHA-256 of the file, 64 lowercase hex digits.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
}

/// `manifest.json` of a package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// See [`VersionInfo::version`].
    pub version: String,
    /// See [`VersionInfo::sha`].
    pub sha: String,
    /// See [`VersionInfo::built_at`].
    pub built_at: String,
    /// The subjects of the merge commits since the previous package.
    pub notes: Vec<String>,
    /// Each file of the package, `manifest.json` not included.
    pub files: Vec<FileEntry>,
}

impl Manifest {
    /// Parses and checks a manifest: the version fields, a safe relative path for each
    /// file, a SHA-256 of 64 hex digits, no file twice, and the [`REQUIRED_FILES`].
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let manifest: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        manifest.info().validate()?;
        let mut seen = std::collections::HashSet::new();
        for file in &manifest.files {
            relative_path(&file.path)?;
            if file.sha256.len() != 64 || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("{}: the SHA-256 is not 64 hex digits", file.path));
            }
            if !seen.insert(file.path.to_ascii_lowercase()) {
                return Err(format!("{} is in the manifest twice", file.path));
            }
        }
        for required in REQUIRED_FILES {
            if !seen.contains(required) {
                return Err(format!("the package has no {required}"));
            }
        }
        Ok(manifest)
    }

    /// The version fields, as `version.json` holds them.
    pub fn info(&self) -> VersionInfo {
        VersionInfo {
            version: self.version.clone(),
            sha: self.sha.clone(),
            built_at: self.built_at.clone(),
        }
    }
}

/// Turns a manifest path into a relative path. Refuses absolute paths, drive letters, `..`
/// and empty paths, so a package cannot write outside its folder.
pub fn relative_path(path: &str) -> Result<PathBuf, String> {
    let relative = PathBuf::from(path.replace('/', "\\"));
    let safe = !path.is_empty()
        && relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if safe {
        Ok(relative)
    } else {
        Err(format!("{path:?} is not a path inside the package"))
    }
}

/// True for `YYYY-MM-DDTHH:MM:SSZ`.
fn is_utc_stamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 20
        && bytes.iter().enumerate().all(|(i, &b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            19 => b == b'Z',
            _ => b.is_ascii_digit(),
        })
}

/// The time now in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    utc_stamp(seconds)
}

/// Seconds since 1970-01-01 as `YYYY-MM-DDTHH:MM:SSZ` (the civil-from-days algorithm of
/// Howard Hinnant).
pub fn utc_stamp(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64;
    let rest = unix_seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn manifest_json(files: &str) -> String {
        format!(
            r#"{{"version":"0.1.412","sha":"fc74e60","built_at":"2026-12-05T14:03:22Z",
            "notes":["Merge WP-A5: choose the microphone"],"files":[{files}]}}"#
        )
    }

    fn entry(path: &str) -> String {
        format!(r#"{{"path":"{path}","sha256":"{HASH}","size":0}}"#)
    }

    fn required() -> String {
        REQUIRED_FILES.map(entry).join(",")
    }

    fn info(version: &str, built_at: &str) -> VersionInfo {
        VersionInfo {
            version: version.into(),
            sha: "abc1234".into(),
            built_at: built_at.into(),
        }
    }

    #[test]
    fn a_manifest_parses_with_its_files_and_notes() {
        let text = manifest_json(&format!("{},{}", required(), entry("bin/avcodec-62.dll")));
        let manifest = Manifest::parse(&text).unwrap();
        assert_eq!(manifest.version, "0.1.412");
        assert_eq!(manifest.info().package_name(), "0.1.412+fc74e60");
        assert_eq!(manifest.notes, ["Merge WP-A5: choose the microphone"]);
        assert_eq!(manifest.files.len(), 4);
        assert_eq!(
            relative_path(&manifest.files[3].path).unwrap(),
            PathBuf::from(r"bin\avcodec-62.dll")
        );
    }

    #[test]
    fn bad_manifests_are_refused() {
        let cases = [
            (
                "unsafe path",
                manifest_json(&format!("{},{}", required(), entry("../evil.exe"))),
            ),
            (
                "absolute path",
                manifest_json(&format!("{},{}", required(), entry("C:/evil.exe"))),
            ),
            (
                "twice",
                manifest_json(&format!("{},{}", required(), entry("FN8.exe"))),
            ),
            ("missing exe", manifest_json(&entry("fn8.exe"))),
            (
                "short hash",
                manifest_json(&required().replacen(HASH, "abc", 1)),
            ),
            (
                "bad version",
                manifest_json(&required()).replace("0.1.412", "0.1"),
            ),
            (
                "bad time",
                manifest_json(&required()).replace("2026-12-05T14:03:22Z", "yesterday"),
            ),
            ("not json", "{".to_owned()),
        ];
        for (name, text) in cases {
            assert!(Manifest::parse(&text).is_err(), "{name} was accepted");
        }
    }

    #[test]
    fn versions_order_by_number_then_by_build_time() {
        assert_eq!(
            Version::parse("0.1.412"),
            Some(Version {
                major: 0,
                minor: 1,
                patch: 412
            })
        );
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.x.3",
            "1..3",
            "-1.2.3",
            "1.2.3+abc",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        // 0.1.10 is newer than 0.1.9: numbers, not text.
        let old = info("0.1.9", "2026-12-05T10:00:00Z");
        let new = info("0.1.10", "2026-12-01T10:00:00Z");
        assert!(new.is_newer_than(Some(&old)));
        assert!(!old.is_newer_than(Some(&new)));
        // The same version: the later build is newer.
        let rebuilt = info("0.1.9", "2026-12-05T10:00:01Z");
        assert!(rebuilt.is_newer_than(Some(&old)));
        assert!(!old.is_newer_than(Some(&old)));
        assert!(old.is_newer_than(None));
    }

    #[test]
    fn utc_stamps_match_known_dates() {
        assert_eq!(utc_stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_stamp(1_796_479_402), "2026-12-05T14:03:22Z");
        assert!(is_utc_stamp(&utc_now()));
    }
}
