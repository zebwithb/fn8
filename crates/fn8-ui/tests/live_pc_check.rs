//! A full PC check on this PC (WP-PC1, acceptance 2): the run ends within 2 s.
//!
//! The test prints only counts by group and level, never a program name: the repository is
//! public, and the program list of a PC is personal data. Run it with
//! `cargo test -p fn8-ui --test live_pc_check -- --ignored --nocapture`. With
//! `FN8_PC_CHECK_SHOW=1` it also prints each finding to the terminal, for a check by hand; never
//! copy that output into the repository.

use std::time::{Duration, Instant};

use fn8_ui::pc_check::{RunInput, check};
use fn8_ui::{FindingGroup, FindingLevel};

/// The longest run of the brief.
const LIMIT: Duration = Duration::from_secs(2);

#[test]
#[ignore = "live: reads the processes, the registry, the GPUs and the power state of this PC"]
fn live_a_full_pc_check_finishes_in_2_s() {
    let clip_folder = std::env::var_os("USERPROFILE")
        .map(|home| std::path::PathBuf::from(home).join("Videos").join("fn8"))
        .unwrap_or_default();
    let input = RunInput {
        save_key: fn8_types::config::KeyChord::new(0x77, 0),
        clip_folder,
        status: None,
    };
    // The first run pays the start of DXGI and the registry: it is the run that counts.
    let start = Instant::now();
    let result = check(&input);
    let took = start.elapsed();

    let groups = [
        FindingGroup::Recorders,
        FindingGroup::Hotkey,
        FindingGroup::Overlays,
        FindingGroup::PcState,
        FindingGroup::AntiCheat,
    ];
    println!(
        "PC check: {} ms, {} findings",
        took.as_millis(),
        result.findings.len()
    );
    for group in groups {
        let count = |level: FindingLevel| {
            result
                .findings
                .iter()
                .filter(|f| f.group == group && f.level == level)
                .count()
        };
        println!(
            "  {:?}: blocks {}, may affect {}, info {}",
            group,
            count(FindingLevel::Blocks),
            count(FindingLevel::MayAffect),
            count(FindingLevel::Info)
        );
    }
    assert!(took <= LIMIT, "the PC check took {took:?}");
    if std::env::var_os("FN8_PC_CHECK_SHOW").is_some_and(|v| v == "1") {
        for f in &result.findings {
            println!("  [{:?}] {}: {}: {}", f.level, f.id, f.name, f.detail);
        }
    }
    // The PC state always gives the encoder line.
    assert!(result.findings.iter().any(|f| f.id == "encoder"));
}
