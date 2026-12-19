//! The Library (`Library.svelte`, `design/v2/spec.md` sections 4 and 20): the clip cards in a
//! grid with the day headers, the sidebar with the lists and the games, the search, the select
//! box and the keys of the cards.
//!
//! Slot of WP-GP5 (it owns `screens/library/`): until that package fills it, the screen shows its
//! title only. The Keys list of the clips is the default; the screen sets the keys of its list
//! with `AppModel::set_screen_keys` (the highlights add `K`). The state that outlives the screen
//! (the list, the filter, the search, the order for Prev and Next of the editor) is the part
//! `PartKind::Library` of the model.

use gpui::{Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render, Window};

use crate::model::AppModel;
use crate::shell::{AppView, Screen, ScreenEntry, ScreenId, screen_root};

/// The keys of the Library with the list `Clips`.
const KEYS: &[(&str, &str)] = &[
    ("Enter", "Edit"),
    ("Space", "Select"),
    ("Ctrl+C", "Copy"),
    ("F", "Favorite"),
    ("F2", "Rename"),
    ("Del", "Delete"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+A", "Select all"),
    ("/", "Search"),
    ("Q", "Queue"),
    ("Ctrl+,", "Settings"),
];

/// The entry of the Library in [`crate::shell::SCREENS`].
pub const ENTRY: ScreenEntry = ScreenEntry::of::<LibraryView>(
    ScreenId::Library,
    Some("Library"),
    Some("Ctrl+1"),
    "Library",
    KEYS,
);

/// The Library screen.
pub struct LibraryView {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    focus: FocusHandle,
}

impl Screen for LibraryView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            _app: app,
            focus,
        }
    }
}

impl Render for LibraryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        screen_root("Library", &self.focus).child(super::slot_title("library", "Library", cx))
    }
}
