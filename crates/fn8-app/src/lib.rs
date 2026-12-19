//! The native fn8 window in GPUI. Work package WP-GP0 (`docs/workplan/WP-GP0.md`) built the
//! base and WP-GP0F (`docs/workplan/WP-GP0F.md`) fixed it; the screen packages build the screens
//! (`docs/workplan/GPUI.md`). The contract for the screen packages is
//! `docs/workplan/GPUI-KIT.md`.
//!
//! It replaces the Tauri app (`crates/fn8-ui` with the web page of `ui/`). Until the cutover,
//! both apps exist: this crate builds `fn8-app.exe`, and the installed app stays `fn8-ui.exe`.
//! The app runs on `fn8_ui::AppState`, the app with no window library.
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
//!   the status bar, the Keys list, the queue, the snackbar, the routes ([`shell::Route`]) and
//!   the screens ([`shell::SCREENS`]); [`shell::run`] starts the program.
//! - [`model`]: the state of the app in parts (status, config, jobs, snackbar, popups, and the
//!   parts that 2 or more screens read: the update, the models, the PC check, the Library
//!   state, the queue names, the screen data), the one way to call the app
//!   ([`model::AppModel::call`], never on the thread of the window) and the gate of the calls
//!   that reach the real PC ([`model::AppModel::real`], [`model::RealCall`]).
//!   [`model::quiet_app`] builds each app that is not the real one (tests, pictures, `--demo`):
//!   its mic meter opens no microphone, and a quiet model makes no real call.
//! - [`screens`]: the screens and the sections of Settings, 1 file each.
//! - [`shot`]: the checks of the look on a picture, on the painted scene, on the accessibility
//!   tree and on the source. The pictures come from a hidden window (`tests/gpu_shot.rs`).
//! - [`gallery`]: each control of the kit in each state: the tab `Kit` of `--demo`.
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
