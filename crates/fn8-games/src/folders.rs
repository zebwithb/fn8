//! The rule for an entry of `games.folders` (`docs/games.md`, section "Folders that fn8
//! refuses"): a folder of Windows or of the user that is never a library of games.
//!
//! The rule takes the folders of the PC as input ([`PcFolders`]), so that its test does not
//! depend on the PC. [`PcFolders::of_this_pc`] reads them from Windows.

use crate::paths;

/// The folders of a PC that the rule of [`can_be_library`] needs. Each path is in its display
/// form; the rule normalizes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcFolders {
    /// The Windows folder (`%SystemRoot%`, for example `C:\Windows`).
    pub windows: Option<String>,
    /// Folders that are no library and that no library holds: the Program Files folders,
    /// `%ProgramData%` and the profile folder of the user (`%USERPROFILE%`). A folder below
    /// one of them can be a library.
    pub system: Vec<String>,
    /// Folders of the user that are no library: Desktop, Documents, Downloads, Music,
    /// Pictures, Videos, `AppData\Local` and `AppData\Roaming`. A folder below one of them
    /// can be a library.
    pub user: Vec<String>,
}

impl PcFolders {
    /// The folders of this PC: the environment for the Windows, Program Files, ProgramData and
    /// profile folders, and the shell (`SHGetKnownFolderPath`) for the folders of the user,
    /// because a user can move them. A folder that Windows does not give is left out.
    pub fn of_this_pc() -> PcFolders {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        PcFolders {
            windows: env("SystemRoot"),
            system: [
                "ProgramFiles",
                "ProgramFiles(x86)",
                "ProgramData",
                "USERPROFILE",
            ]
            .into_iter()
            .filter_map(env)
            .collect(),
            user: known::user_folders(),
        }
    }
}

/// True if `folder` can be an entry of `games.folders` (a library folder). False when it:
///
/// 1. is a drive root (or empty);
/// 2. is the Windows folder, holds it, or is below it;
/// 3. is or holds a folder of [`PcFolders::system`];
/// 4. is a folder of [`PcFolders::user`].
///
/// A folder below a folder of line 3 or 4 can be a library: `C:\Program Files\Epic Games`,
/// `Documents\Games`.
pub fn can_be_library(folder: &str, pc: &PcFolders) -> bool {
    let folder = paths::normalize(folder);
    if paths::is_drive_root(&folder) {
        return false;
    }
    let windows = pc.windows.as_deref().map(paths::normalize);
    if windows.as_deref().is_some_and(|windows| {
        !windows.is_empty()
            && (paths::is_within(&folder, windows) || paths::is_within(windows, &folder))
    }) {
        return false;
    }
    let holds = |other: &String| {
        let other = paths::normalize(other);
        !other.is_empty() && paths::is_within(&other, &folder)
    };
    if pc.system.iter().any(holds) {
        return false;
    }
    !pc.user
        .iter()
        .any(|other| paths::normalize(other) == folder)
}

#[cfg(windows)]
mod known {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
        FOLDERID_Music, FOLDERID_Pictures, FOLDERID_RoamingAppData, FOLDERID_Videos,
        KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
    };
    use windows::core::GUID;

    /// The folders of the user that are no library, as the shell gives them now.
    pub(super) fn user_folders() -> Vec<String> {
        [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Music,
            FOLDERID_Pictures,
            FOLDERID_Videos,
            FOLDERID_LocalAppData,
            FOLDERID_RoamingAppData,
        ]
        .iter()
        .filter_map(known_folder)
        .collect()
    }

    fn known_folder(id: &GUID) -> Option<String> {
        // `KF_FLAG_DONT_VERIFY`: the rule needs the path only. Without the flag Windows
        // opens the folder, which can take seconds for a folder on a network drive, and
        // gives no path for a folder that is gone.
        // SAFETY: `id` is a known folder ID. The returned string is freed below.
        let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.ok()?;
        // SAFETY: `path` is a NUL-terminated string from the call above.
        let text = unsafe { path.to_string() }.ok();
        // SAFETY: frees the string of `SHGetKnownFolderPath` once.
        unsafe { CoTaskMemFree(Some(path.0 as *const _)) };
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folders of an invented PC of the user Sam, with Documents moved to drive D.
    fn sam() -> PcFolders {
        PcFolders {
            windows: Some(r"C:\Windows".into()),
            system: vec![
                r"C:\Program Files".into(),
                r"C:\Program Files (x86)".into(),
                r"C:\ProgramData".into(),
                r"C:\Users\Sam".into(),
            ],
            user: vec![
                r"C:\Users\Sam\Desktop".into(),
                r"D:\Sam\Documents".into(),
                r"C:\Users\Sam\Downloads".into(),
                r"C:\Users\Sam\Music".into(),
                r"C:\Users\Sam\Pictures".into(),
                r"C:\Users\Sam\Videos".into(),
                r"C:\Users\Sam\AppData\Local".into(),
                r"C:\Users\Sam\AppData\Roaming".into(),
            ],
        }
    }

    /// Each line of the rule, the "below is a library" cases, and the path compares.
    #[test]
    fn each_line_of_the_folder_rule() {
        let pc = sam();
        let cases: &[(&str, bool, &str)] = &[
            // 1. A drive root.
            (r"C:\", false, "drive root"),
            ("D:", false, "drive root without separator"),
            ("e:/", false, "drive root with slash"),
            ("", false, "empty"),
            // 2. The Windows folder, a folder that holds it, a folder below it.
            (r"C:\Windows", false, "Windows"),
            (r"c:/windows/", false, "Windows in another form"),
            (r"C:\Windows\System32", false, "below Windows"),
            (r"\\?\C:\Windows\Temp", false, "below Windows with a prefix"),
            (r"C:\Win", true, "only a folder border counts"),
            (r"C:\Windows.old", true, "a folder next to Windows"),
            // 3. Program Files, ProgramData, the profile: the folder or a folder that holds it.
            (r"C:\Program Files", false, "Program Files"),
            (r"C:\Program Files (x86)", false, "Program Files (x86)"),
            (r"C:\ProgramData", false, "ProgramData"),
            (r"C:\Users\Sam", false, "the profile"),
            (r"C:\Users", false, "holds the profile"),
            (r"C:\Program Files\Epic Games", true, "below Program Files"),
            (r"C:\ProgramData\Games", true, "below ProgramData"),
            (r"C:\Users\Sam\Games", true, "below the profile"),
            (r"C:\Users\Alex", true, "another profile"),
            // 4. The folders of the user, also when the user moved one.
            (r"C:\Users\Sam\Desktop", false, "Desktop"),
            (r"D:\Sam\Documents", false, "Documents, moved"),
            (r"d:/sam/documents/", false, "Documents in another form"),
            (r"C:\Users\Sam\Downloads", false, "Downloads"),
            (r"C:\Users\Sam\Music", false, "Music"),
            (r"C:\Users\Sam\Pictures", false, "Pictures"),
            (r"C:\Users\Sam\Videos", false, "Videos"),
            (r"C:\Users\Sam\AppData\Local", false, "AppData Local"),
            (r"C:\Users\Sam\AppData\Roaming", false, "AppData Roaming"),
            (r"D:\Sam\Documents\Games", true, "below Documents"),
            (r"C:\Users\Sam\Downloads\Itch", true, "below Downloads"),
            (
                r"C:\Users\Sam\AppData\Local\Games",
                true,
                "below AppData Local",
            ),
            (
                r"D:\Sam",
                true,
                "holds a folder of the user, not the profile",
            ),
            // Folders of games.
            (r"D:\Games", true, "a game folder"),
            (r"E:\Itch", true, "another drive"),
            (r"\\server\share\Games", true, "a network folder"),
        ];
        for &(folder, want, label) in cases {
            assert_eq!(can_be_library(folder, &pc), want, "{label}: {folder}");
        }
    }

    #[test]
    fn a_pc_without_its_folders_refuses_only_drive_roots() {
        let none = PcFolders::default();
        assert!(!can_be_library(r"C:\", &none));
        assert!(can_be_library(r"C:\Windows", &none));
        assert!(can_be_library(r"C:\Program Files", &none));
    }

    #[test]
    fn this_pc_gives_the_windows_folder_and_the_folders_of_the_user() {
        let pc = PcFolders::of_this_pc();
        assert!(pc.windows.is_some());
        assert!(pc.user.len() >= 6, "{} folders of the user", pc.user.len());
        let windows = pc.windows.clone().unwrap();
        assert!(!can_be_library(&windows, &pc));
        for folder in &pc.user {
            assert!(!can_be_library(folder, &pc));
        }
    }
}
