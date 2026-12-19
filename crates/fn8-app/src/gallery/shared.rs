//! The rows of the shared kit controls in the gallery (WP-GP0K fills this file): the hatch,
//! the bars (the disk bar, the cap meter, the progress bar), the keycap, the number field, the
//! findings of the PC check, the update bar, the lost bar and the name of a speaker. Each group
//! is (id, name, live controls, state rows); the gallery draws it as each other group.

use gpui::{AnyElement, App};

/// A group of the gallery: its id, its name, its live controls and its state rows.
pub(super) type Group = (&'static str, &'static str, Vec<AnyElement>, Vec<AnyElement>);

/// The groups of the shared kit controls. Empty until WP-GP0K adds its controls.
pub(super) fn groups(_cx: &App) -> Vec<Group> {
    Vec::new()
}
