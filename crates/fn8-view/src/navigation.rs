//! Pure navigation helpers for Library <-> Editor state survival and Prev/Next clip stepping
//! (WP-NV1, `design/v2/spec.md` section 24, `ui/src/lib/navigation.ts`).

use std::path::{Path, PathBuf};

use fn8_ui::{ClipList, ClipSort};

/// Library state that outlives unmounting the Library while the Editor is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryViewState {
    /// Active library tab (`Clips` or `Highlights`).
    pub list: ClipList,
    /// Active exact game filter, if any.
    pub game: Option<String>,
    /// True when showing only favorite clips.
    pub favorites_only: bool,
    /// True when showing only highlights that expire next.
    pub expires_only: bool,
    /// Raw text currently typed in the search input.
    pub search_text: String,
    /// Debounced search query applied to the clip list.
    pub query: String,
    /// Active sort order.
    pub sort: ClipSort,
    /// Clip path that has keyboard focus in the Library.
    pub focus_path: Option<PathBuf>,
    /// Ordered clip paths in grid order when the Editor opened from the Library; empty otherwise.
    pub editor_order: Vec<PathBuf>,
    /// Index of the open clip in `editor_order`, or `None` when opened outside a list.
    pub editor_index: Option<usize>,
    /// Clip path to focus when the Library mounts after leaving the Editor; `None` once restored.
    pub return_path: Option<PathBuf>,
    /// Fallback index in the visible list if `return_path` is gone (deleted, kept, or expired).
    pub return_index: Option<usize>,
}

/// Initial Library view state when the window opens.
pub fn default_library_view() -> LibraryViewState {
    LibraryViewState::default()
}

/// Step direction for Prev/Next clip navigation in the Editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Previous clip (`-1`).
    Prev,
    /// Next clip (`+1`).
    Next,
}

/// The previous or next clip path in `order` from `index`, or `None` at the ends or when the
/// Editor opened with no list (no wrap).
pub fn neighbor_path(order: &[PathBuf], index: Option<usize>, step: Step) -> Option<&PathBuf> {
    let index = index?;
    if index >= order.len() {
        return None;
    }
    let next = match step {
        Step::Prev => index.checked_sub(1)?,
        Step::Next => index.checked_add(1)?,
    };
    order.get(next)
}

/// The clip path that should receive focus when returning to the Library: the clip that was open
/// if it is still in `visible_paths`, otherwise the card at its old `return_index`, or the last
/// card if that index is past the end.
pub fn resolve_return_focus<'a>(
    visible_paths: &'a [PathBuf],
    return_path: Option<&Path>,
    return_index: Option<usize>,
) -> Option<&'a PathBuf> {
    if visible_paths.is_empty() {
        return None;
    }
    if let Some(target) = return_path
        && let Some(found) = visible_paths.iter().find(|p| p.as_path() == target)
    {
        return Some(found);
    }
    if let Some(index) = return_index {
        return visible_paths.get(index.min(visible_paths.len() - 1));
    }
    visible_paths.first()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<PathBuf> {
        items.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn steps_to_previous_and_next_clip_without_wrapping() {
        let order = paths(&["clips/a.mp4", "clips/b.mp4", "clips/c.mp4", "clips/d.mp4"]);
        assert_eq!(neighbor_path(&order, Some(0), Step::Prev), None);
        assert_eq!(
            neighbor_path(&order, Some(0), Step::Next),
            Some(&PathBuf::from("clips/b.mp4"))
        );
        assert_eq!(
            neighbor_path(&order, Some(2), Step::Prev),
            Some(&PathBuf::from("clips/b.mp4"))
        );
        assert_eq!(
            neighbor_path(&order, Some(2), Step::Next),
            Some(&PathBuf::from("clips/d.mp4"))
        );
        assert_eq!(
            neighbor_path(&order, Some(3), Step::Prev),
            Some(&PathBuf::from("clips/c.mp4"))
        );
        assert_eq!(neighbor_path(&order, Some(3), Step::Next), None);
    }

    #[test]
    fn disables_both_when_opened_without_a_list_or_out_of_bounds() {
        let order = paths(&["clips/a.mp4", "clips/b.mp4", "clips/c.mp4", "clips/d.mp4"]);
        assert_eq!(neighbor_path(&[], None, Step::Prev), None);
        assert_eq!(neighbor_path(&[], None, Step::Next), None);
        assert_eq!(neighbor_path(&order, None, Step::Next), None);
        assert_eq!(neighbor_path(&order, Some(4), Step::Prev), None);
        let only = paths(&["clips/only.mp4"]);
        assert_eq!(neighbor_path(&only, Some(0), Step::Prev), None);
        assert_eq!(neighbor_path(&only, Some(0), Step::Next), None);
    }

    #[test]
    fn focuses_the_open_clip_when_it_is_still_present() {
        let list = paths(&["clips/1.mp4", "clips/2.mp4", "clips/3.mp4", "clips/4.mp4"]);
        assert_eq!(
            resolve_return_focus(&list, Some(Path::new("clips/3.mp4")), Some(2)),
            Some(&PathBuf::from("clips/3.mp4"))
        );
        let shifted = paths(&[
            "clips/0.mp4",
            "clips/1.mp4",
            "clips/2.mp4",
            "clips/3.mp4",
            "clips/4.mp4",
        ]);
        assert_eq!(
            resolve_return_focus(&shifted, Some(Path::new("clips/3.mp4")), Some(2)),
            Some(&PathBuf::from("clips/3.mp4"))
        );
    }

    #[test]
    fn falls_back_to_old_index_when_clip_was_deleted_or_expired() {
        let after_delete_middle = paths(&["clips/1.mp4", "clips/2.mp4", "clips/4.mp4"]);
        assert_eq!(
            resolve_return_focus(
                &after_delete_middle,
                Some(Path::new("clips/3.mp4")),
                Some(2)
            ),
            Some(&PathBuf::from("clips/4.mp4"))
        );
    }

    #[test]
    fn falls_back_to_the_last_card_when_the_last_clip_left_the_list() {
        let after_delete_last = paths(&["clips/1.mp4", "clips/2.mp4", "clips/3.mp4"]);
        assert_eq!(
            resolve_return_focus(&after_delete_last, Some(Path::new("clips/4.mp4")), Some(3)),
            Some(&PathBuf::from("clips/3.mp4"))
        );
        let single = paths(&["clips/1.mp4"]);
        assert_eq!(
            resolve_return_focus(&single, Some(Path::new("clips/4.mp4")), Some(3)),
            Some(&PathBuf::from("clips/1.mp4"))
        );
    }

    #[test]
    fn returns_none_for_an_empty_list_and_first_item_when_index_is_unknown() {
        let list = paths(&["clips/1.mp4", "clips/2.mp4", "clips/3.mp4", "clips/4.mp4"]);
        assert_eq!(
            resolve_return_focus(&[], Some(Path::new("clips/1.mp4")), Some(0)),
            None
        );
        assert_eq!(
            resolve_return_focus(&list, Some(Path::new("clips/missing.mp4")), None),
            Some(&PathBuf::from("clips/1.mp4"))
        );
    }

    #[test]
    fn defaults_to_clips_list_with_newest_sort_and_no_list_order() {
        let view = default_library_view();
        assert_eq!(view.list, ClipList::Clips);
        assert_eq!(view.sort, ClipSort::Newest);
        assert!(view.editor_order.is_empty());
        assert_eq!(view.editor_index, None);
    }
}
