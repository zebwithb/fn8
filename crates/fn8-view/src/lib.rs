//! The view logic of the fn8 app, with no window and no I/O: the texts, states and rules that
//! the screens show. Work packages WP-GP3 and WP-GP4 (`docs/workplan/GPUI.md`).
//!
//! Each module is the Rust form of one module of `ui/src/lib/` (the Svelte app), with the tests
//! of its `*.test.ts` file. The GPUI app (`fn8-app`) draws what these functions return.
//!
//! # Rules
//!
//! - No `gpui`, no `tauri`, no file, no clock, no thread: a function gets its input as
//!   arguments and returns data. A time comes in as an argument.
//! - One copy of each rule. Where `fn8-types`, `fn8-export` or `fn8-ui` already has a rule
//!   (for example `Config::clip_encode`, `fn8_types::edit`), use it. Port only what exists
//!   only in TypeScript.
//! - The types are those of `fn8-types` and `fn8-ui` (`fn8_ui::types`). No second set of types.
//! - A text of the screen is the same text as in the Svelte app, to the character.
//!
//! # Modules
//!
//! WP-GP3, the library, the shell and Settings: `format`, `disk`, `thumbs`, `card_marks`,
//! `card_preview`, `navigation`, `exports`, `update_check`, `logs`, `pc_check`, `motion`,
//! `mic_level`, `games`, `buffer`, `highlights`. WP-GP18: `clip` (the choices of Settings >
//! Clip that Settings > Games shows too).
//!
//! WP-GP4, the editor and the subtitles: `edits`, `budget`, `audio`, `waveform`, `wheel`,
//! `editor_keys`, `versions`, `speakers`, `subtitles`.

// The modules of WP-GP3 go below this line, A to Z.
pub mod buffer;
pub mod card_marks;
pub mod card_preview;
pub mod clip;
pub mod disk;
pub mod exports;
pub mod format;
pub mod games;
pub mod highlights;
pub mod icon;
pub mod logs;
pub mod mic_level;
pub mod motion;
pub mod navigation;
pub mod pc_check;
pub mod thumbs;
pub mod update_check;

// The modules of WP-GP4 go below this line, A to Z.
pub mod audio;
pub mod budget;
pub mod editor_keys;
pub mod edits;
pub mod marks;
pub mod speakers;
pub mod subtitles;
pub mod versions;
pub mod waveform;
pub mod wheel;
