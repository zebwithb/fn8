//! The GPU bench of the player (`docs/workplan/WP-GP1.md`, the numbers to report). It plays
//! one test clip in one picture area in a hidden GPUI window and prints the numbers. It
//! needs the owner's yes for GPUI on the GPU, and each run stays under 60 s.
//!
//! `cargo run -p fn8-player --release --features bench --example bench -- <case> [seconds] [paused]`
//!
//! `<case>` is 0 to 5: the clips 900p60 H.264, 900p60 AV1 and 1440p60 H.264 in the area
//! 1110 x 625 (0 to 2), then in 2200 x 1238 (3 to 5). `list` prints them. `seconds` is the
//! measured time (default 20, at most 25) after 3 s of warm-up. `paused` leaves the player
//! paused on its first frame, to measure an open player that does not play.

#[cfg(windows)]
mod harness;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases = harness::cases();
    match args.first().map(String::as_str) {
        Some("list") | None => {
            for (i, case) in cases.iter().enumerate() {
                println!("{i}: {} in {}x{}", case.name, case.area.0, case.area.1);
            }
        }
        Some(index) => {
            let case = cases[index.parse::<usize>().expect("a case number")];
            let seconds = args
                .get(1)
                .map_or(20.0, |s| s.parse::<f64>().expect("seconds"))
                .clamp(1.0, 25.0);
            let play = args.get(2).is_none_or(|a| a != "paused");
            // Make the clip before the window opens, so that the run stays short.
            harness::clip_path(&case);
            let report = harness::run(case, 3.0, seconds, play);
            if !play {
                print!("paused: ");
            }
            println!("{}", harness::line(&case, &report));
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the bench measures the Windows platform of GPUI");
}
