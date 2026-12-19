//! The screens of the app. Each screen is a view in its own module and joins the window with 1
//! line in [`crate::shell::SCREENS`].
//!
//! WP-GP0 gives Settings with its section list and the section `Capture` as the pattern; the
//! screen packages of phase 1 add the Library, the editor, the first run and the other
//! sections.

pub mod settings;
