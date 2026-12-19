//! Clip versions (`design/v2/spec.md` section 16, WP-U7): the state of the Save button of the
//! editor and what its Copy button gives. The Rust form of `ui/src/lib/versions.ts`. A clip has
//! its original and at most one edited version (a render of its edits for one target).
//!
//! The Fit target of a size limit (`fitTarget`) is `fn8_ui::types::ExportTarget::for_limit`.

use fn8_types::edit::ClipEdits;
use fn8_ui::types::{ExportTarget, has_edits};

/// The 5 states of the main button of the export panel (spec section 16.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    /// `Save`: a Save would change the edited version.
    Save,
    /// Nothing to save: the clip is as recorded and the target gives it as it is.
    Nothing,
    /// A Save of exactly these edits and this target waits in the queue.
    Queued,
    /// A Save of exactly these edits and this target runs.
    Running,
    /// The edited version is the render of these edits and this target.
    Saved,
}

/// What the Copy button of the editor header gives (spec section 16.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copies {
    /// The original at once.
    Original,
    /// The edited version at once.
    Edited,
    /// A Save with a copy.
    Save,
}

/// The state of a Save job of the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    /// The job waits.
    Queued,
    /// The job runs.
    Running,
}

/// The key of one render: the edits (`None` for edits that keep the clip as recorded) and the
/// target. Two renders with the same key give the same file.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderKey {
    edits: Option<ClipEdits>,
    target: ExportTarget,
}

/// The key of a render of `edits` of a clip of `duration_ms` to `target`. Edits that keep the
/// clip as recorded (`fn8_ui::types::has_edits` false) are no edits.
pub fn render_key(edits: Option<&ClipEdits>, duration_ms: u32, target: ExportTarget) -> RenderKey {
    RenderKey {
        edits: edits.filter(|e| has_edits(e, duration_ms)).cloned(),
        target,
    }
}

/// The facts that decide the state of Save.
#[derive(Clone, Copy, Debug)]
pub struct SaveFacts<'a> {
    /// The key of the editor now: its edits and its selected target.
    pub current: &'a RenderKey,
    /// The last Save job of the clip that runs or waits, with the key of its click.
    pub pending: Option<(JobState, &'a RenderKey)>,
    /// The key of the edited version, or `None`: no edited version, or its render is not known.
    pub rendered: Option<&'a RenderKey>,
    /// The clip has an edited version.
    pub has_version: bool,
    /// The editor has an edit.
    pub edited: bool,
    /// The selected target gives the clip as it is (no encode would change it).
    pub as_is: bool,
}

/// The state of Save (spec section 16.4): `Queued` or `Running` while a Save of exactly these
/// edits and this target waits or runs, `Saved` when the edited version is that render,
/// `Nothing` when nothing would change, else `Save`. An edit or a new target during a Save job
/// gives `Save` again (rule 2): the older job keeps the edits of its click.
pub fn save_state(facts: &SaveFacts<'_>) -> SaveState {
    match facts.pending {
        Some((JobState::Queued, key)) if key == facts.current => return SaveState::Queued,
        Some((JobState::Running, key)) if key == facts.current => return SaveState::Running,
        _ => {}
    }
    if facts.has_version && facts.rendered == Some(facts.current) {
        return SaveState::Saved;
    }
    if !facts.has_version && !facts.edited && facts.as_is {
        return SaveState::Nothing;
    }
    SaveState::Save
}

/// What Copy gives in each state of Save (spec section 16.5): the edited version at once, the
/// original at once, or a Save with a copy.
pub fn copies_for(state: SaveState) -> Copies {
    match state {
        SaveState::Saved => Copies::Edited,
        SaveState::Nothing => Copies::Original,
        SaveState::Save | SaveState::Queued | SaveState::Running => Copies::Save,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{new_edits, set_handles};

    const DURATION: u32 = 60_000;
    const FIT20: ExportTarget = ExportTarget::Fit20Mb;
    const FIT50: ExportTarget = ExportTarget::Fit50Mb;

    fn cut() -> ClipEdits {
        set_handles(&new_edits(DURATION, &[]), 12_000.0, 46_000.0).expect("a cut")
    }

    fn key() -> RenderKey {
        render_key(Some(&cut()), DURATION, FIT20)
    }

    fn facts(current: &RenderKey) -> SaveFacts<'_> {
        SaveFacts {
            current,
            pending: None,
            rendered: None,
            has_version: false,
            edited: true,
            as_is: false,
        }
    }

    #[test]
    fn a_render_key_changes_with_the_edits_and_the_target() {
        assert_ne!(render_key(Some(&cut()), DURATION, FIT50), key());
        assert_eq!(
            render_key(Some(&new_edits(DURATION, &[])), DURATION, FIT20),
            render_key(None, DURATION, FIT20)
        );
        let copy = cut();
        assert_eq!(render_key(Some(&copy), DURATION, FIT20), key());
    }

    #[test]
    fn a_save_job_of_these_edits_and_this_target_waits_or_runs() {
        let key = key();
        let other = render_key(Some(&cut()), DURATION, FIT50);
        let with = |state, pending| SaveFacts {
            pending: Some((state, pending)),
            ..facts(&key)
        };
        assert_eq!(save_state(&with(JobState::Queued, &key)), SaveState::Queued);
        assert_eq!(
            save_state(&with(JobState::Running, &key)),
            SaveState::Running
        );
        assert_eq!(
            save_state(&with(JobState::Running, &other)),
            SaveState::Save
        );
    }

    #[test]
    fn saved_needs_the_edited_version_of_exactly_these_edits_and_this_target() {
        let key = key();
        let other = render_key(Some(&cut()), DURATION, FIT50);
        let with = |has_version, rendered| SaveFacts {
            has_version,
            rendered: Some(rendered),
            ..facts(&key)
        };
        assert_eq!(save_state(&with(true, &key)), SaveState::Saved);
        assert_eq!(save_state(&with(true, &other)), SaveState::Save);
        assert_eq!(save_state(&with(false, &key)), SaveState::Save);
    }

    #[test]
    fn nothing_to_save_only_for_a_clip_with_no_edit_no_version_and_a_target_as_is() {
        let key = key();
        let with = |as_is, has_version| SaveFacts {
            edited: false,
            as_is,
            has_version,
            ..facts(&key)
        };
        assert_eq!(save_state(&with(true, false)), SaveState::Nothing);
        assert_eq!(save_state(&with(true, true)), SaveState::Save);
        assert_eq!(save_state(&with(false, false)), SaveState::Save);
    }

    #[test]
    fn copy_gives_the_edited_version_when_saved_the_original_with_nothing_to_save() {
        assert_eq!(copies_for(SaveState::Saved), Copies::Edited);
        assert_eq!(copies_for(SaveState::Nothing), Copies::Original);
        for state in [SaveState::Save, SaveState::Queued, SaveState::Running] {
            assert_eq!(copies_for(state), Copies::Save);
        }
    }
}
