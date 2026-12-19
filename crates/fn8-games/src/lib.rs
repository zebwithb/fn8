//! The game index of fn8: which program starts the buffer, the name of its game, and the scan
//! of the installed games. Work package WP-G2 (`docs/workplan/WP-G2.md`); the rules for users
//! are in `docs/games.md`. Windows only.
//!
//! `fn8.exe` decides with it on each focus change. `fn8-ui.exe` can show the scan result, so
//! the public data types derive `serde` with snake_case names.
//!
//! fn8 reads local files and the registry only: no network, no injection, no writes.
//!
//! # API
//!
//! - [`Game`] `{ id, name, source, folder }`: one installed game. `id` is stable between scans
//!   (`steam:730`, `riot:valorant.live`, `folder:d:\games\celeste`). [`Source`] is one of
//!   `steam`, `epic`, `riot`, `battle_net`, `ubisoft`, `ea`, `gog`, `xbox`, `folder`.
//! - [`scan`]`(&GamesConfig) -> `[`Scan`]: reads the disk and the registry. `Scan.games` is
//!   sorted by name, and one folder gives one game (the first source of [`Source::ALL`] wins).
//!   `Scan.libraries` and `Scan.not_game_folders` are the folders that the rules need.
//!   [`Scan::summary`] gives the log line with counts only.
//! - [`GameIndex`]: the settings, the last scan and the index file. [`GameIndex::decide`]
//!   takes the window that gets focus and gives a [`Decision`] `{ record, name, reason }`
//!   ([`Reason`] names the rule). [`Reason::wants_scan`] tells when a new scan can name a
//!   program that the index does not know. [`GameIndex::offers_to_add`] tells if the menu of
//!   `Add game` in the app lists a program.
//! - [`Entry`]: one entry of `games.allow` or `games.deny` (or a key of `games.overrides`):
//!   [`Entry::new`] parses the config text, [`Entry::fits`] compares it with a program.
//! - [`can_be_library`]`(folder, &`[`PcFolders`]`)`: the rule for an entry of
//!   `games.folders`. It refuses a drive root, the Windows folder, a folder that holds Program
//!   Files, ProgramData or the profile, and the folders of the user (Desktop, Documents, ...).
//!   The scan, the index and the app use it. [`PcFolders::of_this_pc`] reads the folders.
//! - [`IndexFile`]: the data file `index.toml` with the lists `not_games`,
//!   `steam_not_games` and `games`.
//! - [`safe_name`] and [`exe_stem`]: names that are safe for a Windows folder.
//! - [`paths`]: the path compares (no case, `/` equal to `\`, a folder border).

#![cfg(windows)]
#![warn(missing_docs)]

mod folders;
mod index;
mod index_file;
mod names;
pub mod paths;
mod reg;
mod scan;
mod vdf;

pub use folders::{PcFolders, can_be_library};
pub use index::{Decision, Entry, GameIndex, Reason};
pub use index_file::IndexFile;
pub use names::{MAX_NAME_CHARS, exe_stem, safe_name};
pub use scan::{Game, Scan, Source, scan};
