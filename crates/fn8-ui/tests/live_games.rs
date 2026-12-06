//! The commands of Settings > Games on the real PC (WP-U4 acceptance 7), with default
//! settings. They read the registry, the launcher files and the list of windows only. The test
//! prints counts and times, never the name of a game, a program or a folder: the repository is
//! public.
//!
//! Run: `cargo test -p fn8-ui --test live_games -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use fn8_games::{PcFolders, Source};
use fn8_types::config::GamesConfig;

/// Acceptance limit for the scan of the section (spec 14.3 rule 6: no progress state).
const MAX_SCAN: Duration = Duration::from_secs(1);

#[test]
#[ignore = "live: reads the registry, the launcher files and the windows of this PC"]
fn live_scan_command_of_this_pc() {
    let config = GamesConfig::default();
    let pc = PcFolders::of_this_pc();
    let started = Instant::now();
    let (scan, view) = fn8_ui::games::scan_games(&config, &pc);
    let took = started.elapsed();
    let counts: Vec<String> = Source::ALL
        .iter()
        .filter(|&&source| scan.count(source) > 0)
        .map(|&source| format!("{} {}", source.label(), scan.count(source)))
        .collect();
    println!(
        "live scan command: {} games ({}), {} missing folders, {:.1} ms",
        view.games.len(),
        counts.join(", "),
        view.missing_folders.len(),
        took.as_secs_f64() * 1000.0
    );
    assert_eq!(view.games, scan.games);
    assert!(
        view.missing_folders.is_empty(),
        "default settings have no folder"
    );
    assert!(
        took < MAX_SCAN,
        "the scan took {took:?}, limit {MAX_SCAN:?}"
    );
}
