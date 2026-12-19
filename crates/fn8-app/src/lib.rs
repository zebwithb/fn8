//! The native fn8 window in GPUI. Work package WP-GP0 (`docs/workplan/WP-GP0.md`) builds the
//! base; the screen packages build the screens (`docs/workplan/GPUI.md`).
//!
//! It replaces the Tauri app (`crates/fn8-ui` with the web page of `ui/`). Until the cutover,
//! both apps exist: this crate builds `fn8-app.exe`, and the installed app stays `fn8-ui.exe`.
//!
//! # API to deliver (WP-GP0)
//!
//! - `theme`: the tokens of `design/v2/tokens.css`, dark and light. Gray only, radius 0,
//!   monospace type.
//! - `kit`: the shared controls of the screens. One control for one job; a screen never draws
//!   its own button, switch or menu.
//! - `shell`: the window (square corners, icon, title bar in the theme color), the top bar, the
//!   status bar and the change between the screens.
//! - `model`: the state of the app (status, config, clips, jobs) from `fn8_ui::Backend` and its
//!   events. A call of the backend never runs on the thread of the window.
//! - `shot`: a picture of any view as a PNG file, with no visible window, and the checks of the
//!   look on that picture.
//!
//! # Rules
//!
//! - The look is `design/v2`; the behavior and each text are those of the Svelte app.
//! - The logic of a screen with no window is in `fn8-view`. This crate draws.
//! - No web view, no HTML, no CSS, no JavaScript.
