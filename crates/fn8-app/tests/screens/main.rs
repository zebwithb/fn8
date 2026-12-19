//! The tests of the screens on the test platform of GPUI (no GPU): 1 module for each screen
//! package, so 2 packages never edit the same file. A package adds its tests to its own module.

#[path = "../common/mod.rs"]
mod common;

mod editor;
mod editor_export;
mod editor_subtitles;
mod first_run;
mod library;
mod queue;
mod settings_clip_audio_save;
mod settings_storage_games_highlights;
mod settings_subtitles_pc_check_app;
