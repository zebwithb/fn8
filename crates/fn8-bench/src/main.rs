//! `fn8-bench`: the synthetic game of the automatic FPS A/B test. See the library docs.

#[cfg(not(windows))]
fn main() {
    eprintln!("fn8-bench: fn8 runs on Windows only");
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    use fn8_bench::{Command, EXIT_ERROR, EXIT_INTERRUPTED, EXIT_USAGE, USAGE};

    let command = match Command::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("fn8-bench: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let fail = |e: &dyn std::fmt::Display| {
        eprintln!("fn8-bench: {e}");
        ExitCode::from(EXIT_ERROR)
    };
    match command {
        Command::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Command::SmokeHidden => match fn8_bench::smoke_hidden() {
            Ok(report) => {
                println!("{}", serde_json::to_string(&report).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e),
        },
        Command::RestoreDisplay => match fn8_bench::restore_display() {
            Ok(check) => {
                println!("{}", serde_json::to_string(&check).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e),
        },
        Command::Run(options) => {
            let output = match fn8_bench::run(&options) {
                Ok(output) => output,
                Err(e) => return fail(&e),
            };
            if let Some(path) = &options.out
                && let Err(e) = output.report.write_json(path)
            {
                return fail(&format!("cannot write {}: {e}", path.display()));
            }
            if let Some(path) = &options.frame_times
                && let Err(e) = fn8_bench::write_frame_times(path, &output.frame_times)
            {
                return fail(&format!("cannot write {}: {e}", path.display()));
            }
            let r = &output.report;
            match &r.stats {
                Some(s) => println!(
                    "{} {} {}x{} loops {}: {} frames, avg {:.2} FPS, 1% low {:.2} FPS, p99 {:.3} ms, tearing {}",
                    r.present,
                    r.load,
                    r.width,
                    r.height,
                    r.loops,
                    s.frames,
                    s.avg_fps,
                    s.low1_fps,
                    s.p99_ms,
                    r.tearing
                ),
                None => println!("{} {}: no measured frames", r.present, r.load),
            }
            if r.interrupted {
                eprintln!("fn8-bench: interrupted: {:?}", r.interrupt_reason);
                ExitCode::from(EXIT_INTERRUPTED)
            } else {
                ExitCode::SUCCESS
            }
        }
    }
}
