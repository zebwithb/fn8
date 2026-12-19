//! The native fn8 window in GPUI. Work package WP-GP0 (`docs/workplan/WP-GP0.md`) builds the
//! base; the screen packages build the screens (`docs/workplan/GPUI.md`). The contract for the
//! screen packages is `docs/workplan/GPUI-KIT.md`.
//!
//! It replaces the Tauri app (`crates/fn8-ui` with the web page of `ui/`). Until the cutover,
//! both apps exist: this crate builds `fn8-app.exe`, and the installed app stays `fn8-ui.exe`.
//!
//! # API
//!
//! - [`theme`]: the tokens of `design/v2/tokens.css`, dark and light. Gray only, radius 0,
//!   monospace type ([`theme::Theme`], [`theme::Palette`], [`theme::font`], [`theme::size`],
//!   [`theme::motion`]). A test reads `tokens.css` and fails on a difference.
//! - [`icons`]: the symbols of design v2 and the asset source of the app.
//! - [`kit`]: the shared controls of the screens. One control for one job; a screen never
//!   draws its own button, switch or menu.
//! - [`shell`]: the window (square corners, icon, title bar in the theme color), the top bar,
//!   the status bar and the change between the screens ([`shell::SCREENS`]).
//! - [`model`]: the state of the app (status, config, jobs, snackbar) from `fn8_ui::Backend`
//!   and its events. A call of the backend never runs on the thread of the window.
//! - [`screens`]: the screens. Settings with the section `Capture` is the pattern.
//! - [`shot`]: the checks of the look on a picture, on the painted scene and on the
//!   accessibility tree. The pictures come from a hidden window (`tests/gpu_shot.rs`).
//! - [`gallery`]: each control of the kit in each state, for the pictures. The program never
//!   opens it.
//!
//! # Rules
//!
//! - The look is `design/v2`; the behavior and each text are those of the Svelte app.
//! - The logic of a screen with no window is in `fn8-view`. This crate draws.
//! - No web view, no HTML, no CSS, no JavaScript.

pub mod gallery;
pub mod icons;
pub mod kit;
pub mod model;
pub mod screens;
pub mod shell;
pub mod shot;
pub mod theme;
