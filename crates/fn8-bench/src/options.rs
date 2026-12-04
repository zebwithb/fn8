//! The command line of `fn8-bench`.

use std::path::PathBuf;

/// The help text.
pub const USAGE: &str = "\
usage:
  fn8-bench --present borderless|exclusive|offscreen [--resolution WxH] [--load heavy|light]
            [--target-fps N] [--loops N] [--warmup S] [--seconds S] [--out report.json]
            [--frame-times frames.json]
  fn8-bench --smoke-hidden
  fn8-bench --restore-display

exit codes: 0 done, 1 error, 2 usage, 3 interrupted (owner input, lock, display off, Ctrl+C),
            4 watchdog";

/// Where the frames go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentMode {
    /// A topmost `WS_POPUP` window that covers the primary monitor, like a borderless game.
    Borderless,
    /// Exclusive fullscreen on the primary output, at `resolution` or at the current mode.
    Exclusive {
        /// The display mode size, or `None` for the current (native) mode.
        resolution: Option<(u32, u32)>,
    },
    /// A texture with no window. For development only: the screen does not change.
    Offscreen,
}

impl PresentMode {
    /// The name in the report: `borderless`, `exclusive` or `offscreen`.
    pub fn name(self) -> &'static str {
        match self {
            PresentMode::Borderless => "borderless",
            PresentMode::Exclusive { .. } => "exclusive",
            PresentMode::Offscreen => "offscreen",
        }
    }

    /// True for the modes that cover the owner's screen. Only these stop on owner input.
    pub fn covers_screen(self) -> bool {
        !matches!(self, PresentMode::Offscreen)
    }
}

/// The GPU work per frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// A full-screen pixel shader with a loop count: a GPU-limited game.
    Heavy,
    /// A trivial shader with no frame cap: a CPU-limited esports game.
    Light,
}

impl Load {
    /// The name in the report: `heavy` or `light`.
    pub fn name(self) -> &'static str {
        match self {
            Load::Heavy => "heavy",
            Load::Light => "light",
        }
    }
}

/// Options of a measurement run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOptions {
    /// Where the frames go.
    pub present: PresentMode,
    /// The GPU work per frame.
    pub load: Load,
    /// The frame rate that the heavy-load calibration aims at.
    pub target_fps: u32,
    /// A fixed loop count for the heavy load. `None` calibrates for 3 s first.
    pub loops: Option<u32>,
    /// Seconds of frames before the measurement starts.
    pub warmup: u32,
    /// Seconds of measured frames.
    pub seconds: u32,
    /// The JSON report path.
    pub out: Option<PathBuf>,
    /// The path of a JSON array with every measured frame time in milliseconds.
    pub frame_times: Option<PathBuf>,
}

impl RunOptions {
    /// True when the run calibrates the loop count before the warmup.
    pub fn calibrates(&self) -> bool {
        self.load == Load::Heavy && self.loops.is_none()
    }
}

/// What `fn8-bench` does.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Measure frame times.
    Run(RunOptions),
    /// 60 presents to a hidden 256 x 256 tool window off screen.
    SmokeHidden,
    /// Reset the primary display to its registry mode if the current mode differs.
    RestoreDisplay,
    /// Print the usage.
    Help,
}

/// A wrong command line.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct UsageError(pub String);

fn usage(message: impl Into<String>) -> UsageError {
    UsageError(message.into())
}

fn number(name: &str, value: &str, min: u32, max: u32) -> Result<u32, UsageError> {
    match value.parse::<u32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(usage(format!(
            "{name} must be a number from {min} to {max}"
        ))),
    }
}

fn resolution(value: &str) -> Result<(u32, u32), UsageError> {
    let (w, h) = value
        .split_once(['x', 'X'])
        .ok_or_else(|| usage("--resolution must be WxH, for example 1920x1080"))?;
    Ok((
        number("--resolution width", w, 320, 16384)?,
        number("--resolution height", h, 200, 16384)?,
    ))
}

impl Command {
    /// Parses the arguments after the program name.
    pub fn parse<I>(args: I) -> Result<Command, UsageError>
    where
        I: IntoIterator<Item = String>,
    {
        let mut present = None;
        let mut resolution_arg = None;
        let mut load = Load::Heavy;
        let mut target_fps = 144;
        let mut loops = None;
        let mut warmup = 5;
        let mut seconds = 60;
        let mut out = None;
        let mut frame_times = None;
        let mut special = None;
        let mut run_option_seen = false;

        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            let mut value = |name: &str| {
                it.next()
                    .ok_or_else(|| usage(format!("{name} needs a value")))
            };
            match arg.as_str() {
                "--smoke-hidden" | "--restore-display" | "--help" | "-h" => {
                    if special.replace(arg.clone()).is_some() {
                        return Err(usage("give only one of --smoke-hidden, --restore-display"));
                    }
                    continue;
                }
                "--present" => {
                    present = Some(match value("--present")?.as_str() {
                        "borderless" => PresentMode::Borderless,
                        "exclusive" => PresentMode::Exclusive { resolution: None },
                        "offscreen" => PresentMode::Offscreen,
                        other => return Err(usage(format!("unknown present mode {other}"))),
                    })
                }
                "--resolution" => resolution_arg = Some(resolution(&value("--resolution")?)?),
                "--load" => {
                    load = match value("--load")?.as_str() {
                        "heavy" => Load::Heavy,
                        "light" => Load::Light,
                        other => return Err(usage(format!("unknown load {other}"))),
                    }
                }
                "--target-fps" => {
                    target_fps = number("--target-fps", &value("--target-fps")?, 10, 1000)?
                }
                "--loops" => loops = Some(number("--loops", &value("--loops")?, 1, 1 << 20)?),
                "--warmup" => warmup = number("--warmup", &value("--warmup")?, 0, 60)?,
                "--seconds" => seconds = number("--seconds", &value("--seconds")?, 1, 600)?,
                "--out" => out = Some(PathBuf::from(value("--out")?)),
                "--frame-times" => frame_times = Some(PathBuf::from(value("--frame-times")?)),
                other => return Err(usage(format!("unknown argument {other}"))),
            }
            run_option_seen = true;
        }

        if let Some(special) = special {
            if run_option_seen {
                return Err(usage(format!("{special} takes no other arguments")));
            }
            return Ok(match special.as_str() {
                "--smoke-hidden" => Command::SmokeHidden,
                "--restore-display" => Command::RestoreDisplay,
                _ => Command::Help,
            });
        }
        let mut present = present.ok_or_else(|| usage("--present is required"))?;
        if let Some(size) = resolution_arg {
            match &mut present {
                PresentMode::Exclusive { resolution } => *resolution = Some(size),
                _ => return Err(usage("--resolution needs --present exclusive")),
            }
        }
        if loops.is_some() && load == Load::Light {
            return Err(usage("--loops needs --load heavy"));
        }
        Ok(Command::Run(RunOptions {
            present,
            load,
            target_fps,
            loops,
            warmup,
            seconds,
            out,
            frame_times,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Command, UsageError> {
        Command::parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn defaults_are_heavy_144_fps_60_s() {
        let Command::Run(o) = parse("--present borderless").unwrap() else {
            panic!("not a run");
        };
        assert_eq!(o.load, Load::Heavy);
        assert_eq!((o.target_fps, o.warmup, o.seconds), (144, 5, 60));
        assert!(o.calibrates());
    }

    #[test]
    fn fixed_loops_skip_calibration() {
        let Command::Run(o) = parse("--present offscreen --loops 500").unwrap() else {
            panic!("not a run");
        };
        assert_eq!(o.loops, Some(500));
        assert!(!o.calibrates());
    }

    #[test]
    fn resolution_only_with_exclusive() {
        let Command::Run(o) = parse("--present exclusive --resolution 1920x1080").unwrap() else {
            panic!("not a run");
        };
        assert_eq!(
            o.present,
            PresentMode::Exclusive {
                resolution: Some((1920, 1080))
            }
        );
        assert!(parse("--present borderless --resolution 1920x1080").is_err());
        assert!(parse("--present exclusive --resolution 1920").is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse("").is_err());
        assert!(parse("--present window").is_err());
        assert!(parse("--present offscreen --seconds 0").is_err());
        assert!(parse("--present offscreen --load light --loops 5").is_err());
        assert!(parse("--smoke-hidden --present offscreen").is_err());
        assert!(parse("--smoke-hidden --restore-display").is_err());
    }

    #[test]
    fn special_commands() {
        assert_eq!(parse("--smoke-hidden").unwrap(), Command::SmokeHidden);
        assert_eq!(parse("--restore-display").unwrap(), Command::RestoreDisplay);
        assert_eq!(parse("--help").unwrap(), Command::Help);
    }

    #[test]
    fn only_screen_covering_modes_watch_input() {
        assert!(PresentMode::Borderless.covers_screen());
        assert!(PresentMode::Exclusive { resolution: None }.covers_screen());
        assert!(!PresentMode::Offscreen.covers_screen());
    }
}
