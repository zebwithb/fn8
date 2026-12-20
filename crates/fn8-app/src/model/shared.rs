//! The values of the parts that 2 or more screen packages read, besides the 5 parts of the
//! base (`ui/src/lib/app.svelte.ts`): the update, the 2 models, the PC check, the state of
//! the Library that the editor reads (the order for Prev and Next), the names of the clips of
//! the queue, and the data and the keys of each screen for the status bar and the Keys list.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fn8_subtitles::ModelState;
use fn8_ui::{LibraryClip, PcCheck, QueuedExport, UpdateInfo};
use fn8_view::update_check::{CheckState, DownloadState};
use gpui::SharedString;

use crate::shell::ScreenId;

/// The update (`app.update`, `app.updateCheck`, `app.download`): Settings > App and the
/// update bar of the Library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateState {
    /// A newer version (a local package or the release on GitHub).
    pub found: Option<UpdateInfo>,
    /// The state of the last check, for the row `Version`.
    pub check: CheckState,
    /// The running download of `Install`.
    pub download: Option<DownloadState>,
    /// An install runs, from the click of `Install` to its failure or its cancel (a started
    /// updater ends the app): `Install` is off (`installing` of `UpdateBar.svelte`).
    pub installing: bool,
}

/// The 2 models (`app.model`, `app.voiceModel`): the tab `Subtitles` of the editor and Settings
/// > Subtitles. `None` until the state is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModelsState {
    /// The speech model of the subtitles.
    pub speech: Option<ModelState>,
    /// The voice model of the voice split.
    pub voice: Option<ModelState>,
}

/// One of the 2 models of [`ModelsState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    /// The speech model of the subtitles.
    Speech,
    /// The voice model of the voice split.
    Voice,
}

/// The PC check (`app.pc`): Settings > PC check and the first run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PcState {
    /// The first read of the last result ended.
    pub read: bool,
    /// The last result. `None` after the read: the first run after the start runs.
    pub check: Option<PcCheck>,
    /// A run of `Run` or `Retry` runs.
    pub running: bool,
    /// The error of the last run that failed.
    pub error: Option<String>,
}

/// The names of the clips of the queue (`app.clipNames`, `app.revertedThrough`): the queue and
/// the Library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueNames {
    /// The name of each clip by its path: the title, or the game and the time.
    pub names: HashMap<PathBuf, SharedString>,
    /// The highest job ID of each clip at its last `Original`: a done Save row of that clip with
    /// this ID or a lower one has no file any more (spec section 16.10 rule 8).
    pub reverted_through: HashMap<PathBuf, u64>,
}

impl QueueNames {
    /// The name of the clip of a job: from the library, else the file name.
    pub fn job_name(&self, path: &Path) -> SharedString {
        self.names.get(path).cloned().unwrap_or_else(|| {
            fn8_view::format::file_stem(&path.to_string_lossy())
                .to_owned()
                .into()
        })
    }

    /// A job of a path that has no name yet.
    pub(crate) fn misses(&self, jobs: &[QueuedExport]) -> bool {
        jobs.iter()
            .any(|job| !self.names.contains_key(&job.clip_path))
    }

    /// The names of `clips` (`clipName`): the title, else the game and the time of day.
    pub(crate) fn of(clips: &[LibraryClip], offset_min: i32) -> HashMap<PathBuf, SharedString> {
        clips
            .iter()
            .map(|clip| {
                let meta = &clip.meta;
                let name = meta.title.clone().unwrap_or_else(|| {
                    format!(
                        "{} {}",
                        meta.game,
                        fn8_view::format::time_of_day(meta.created_unix_ms, offset_min)
                    )
                });
                (meta.path.clone(), name.into())
            })
            .collect()
    }
}

/// The status bar items and the Keys list of each screen whose state changes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenData {
    /// The data item of the status bar of a screen, for example the version on Settings.
    pub data: HashMap<ScreenId, SharedString>,
    /// The keys of the Keys list of a screen (key, action) while its state changes them (the
    /// Library with the list `Highlights`); absent: the keys of its entry.
    pub keys: HashMap<ScreenId, Vec<(SharedString, SharedString)>>,
    /// The word of a screen in the status bar while its state changes it (`Select` in the
    /// Library with a selection, `Subtitles` in the workspace of the editor); absent: the word
    /// of its entry.
    pub modes: HashMap<ScreenId, SharedString>,
    /// The folder that the data item of a screen opens with a click (the clip folder of the
    /// Library, `Library.svelte` line 992): the item is then a button `Open folder`.
    pub folders: HashMap<ScreenId, PathBuf>,
}
