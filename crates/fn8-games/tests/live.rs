//! The scan of the real PC (WP-G2 acceptance 6). It reads the registry and the launcher files
//! only. It prints counts and the time, never the names of the games: the repository is public.
//! Run: `cargo test -p fn8-games --test live -- --ignored --nocapture`.
#![cfg(windows)]

use std::collections::HashSet;
use std::time::{Duration, Instant};

use fn8_games::{Source, scan};
use fn8_types::config::GamesConfig;

/// Acceptance limit for one scan.
const MAX_SCAN: Duration = Duration::from_secs(1);

#[test]
#[ignore = "live: reads the registry and the launcher files of this PC"]
fn live_scan_of_this_pc() {
    let started = Instant::now();
    let result = scan(&GamesConfig::default());
    let took = started.elapsed();

    let counts: Vec<String> = Source::ALL
        .iter()
        .map(|&source| format!("{} {}", source.label(), result.count(source)))
        .collect();
    println!(
        "live scan: {} games ({}), {} library folders, {} folders of tools, {:.1} ms",
        result.games.len(),
        counts.join(", "),
        result.libraries.len(),
        result.not_game_folders.len(),
        took.as_secs_f64() * 1000.0
    );

    let mut ids = HashSet::new();
    for game in &result.games {
        assert!(
            !game.name.trim().is_empty(),
            "a game of {:?} has no name",
            game.source
        );
        assert!(
            game.folder.is_dir(),
            "a game of {:?} has a folder that does not exist",
            game.source
        );
        assert!(
            ids.insert(game.id.clone()),
            "an ID is there 2 times ({:?})",
            game.source
        );
    }
    assert!(
        took < MAX_SCAN,
        "the scan took {took:?}, limit {MAX_SCAN:?}"
    );
}
