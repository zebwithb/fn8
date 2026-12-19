//! Acceptance 5 of WP-GP1, on the GPU: 1,800 frames through the element leave at most 2
//! pictures in the image atlas. It measures the GPU memory of the process (DXGI, local
//! segment) after the warm-up and at the end; the growth must stay within 2 pictures.
//!
//! The test opens a hidden GPUI window, so it runs only with `--ignored` (as the `gpu_`
//! tests of `docs/workplan/COMMON.md` section 2.7) and the feature `bench`:
//! `cargo test -p fn8-player --release --features bench --test gpu -- --ignored`.
//! It needs the owner's yes for GPUI on the GPU.

#[cfg(windows)]
#[path = "../examples/harness/mod.rs"]
mod harness;

#[cfg(windows)]
fn main() {
    const NAME: &str = "gpu_atlas_keeps_two_frames";
    if !std::env::args().any(|a| a == "--ignored") {
        println!("test {NAME} ... ignored (needs --ignored and the GPU yes)");
        return;
    }
    let case = harness::cases()[0];
    harness::clip_path(&case);
    // 1 s of warm-up, then 29 s: 1,800 frames of the 30 s clip at 60 fps go through.
    let report = harness::run(case, 1.0, 29.0, true);
    println!("{}", harness::line(&case, &report));
    // Two counters: the DXGI local segment at the start and the end, and the dedicated
    // memory of the process (PDH) every 100 ms, with its peak. Each must stay within 2
    // pictures above its start. One picture kept for each frame would grow by 5 GB.
    let limit = 2.0 * report.picture_bytes as f64;
    let dxgi = (report.gpu_mb_end - report.gpu_mb_start) * 1e6;
    let (first, peak, _) = report.dedicated_mb;
    let dedicated = (peak - first) * 1e6;
    let through = report.stats.shown + report.stats.dropped;
    println!(
        "test {NAME}: {through} frames, growth DXGI {:.1} MB, dedicated peak {:.1} MB, limit {:.1} MB",
        dxgi / 1e6,
        dedicated / 1e6,
        limit / 1e6
    );
    assert!(
        through >= 1_700,
        "only {through} frames went through the element"
    );
    assert!(first > 0.0, "the dedicated memory counter read nothing");
    for (name, growth) in [("DXGI", dxgi), ("dedicated", dedicated)] {
        assert!(
            growth <= limit,
            "the {name} GPU memory grew {:.1} MB, more than 2 pictures ({:.1} MB)",
            growth / 1e6,
            limit / 1e6
        );
    }
    println!("test {NAME} ... ok");
}

#[cfg(not(windows))]
fn main() {}
