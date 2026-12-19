//! Command-line flags of `fn8.exe`.

use std::path::PathBuf;
use std::time::Duration;

use fn8_types::config::CaptureMode;

/// The usage text that `fn8 --help` prints.
pub const USAGE: &str = "\
fn8: keeps the last seconds of a game in memory and saves them as an MP4 when you press F8.

fn8 waits until a game gets focus: a fullscreen or borderless window that is not a known
non-game (config: games.auto_arm, games.allow, games.deny). Then it records that game until
the game ends.

Usage:
  fn8 [--game <exe name>] [--capture window|monitor] [--mic on|off] [--discord on|off]
      [--normalize on|off] [--balance on|off] [--seconds N] [--limit-mb N] [--out-dir <path>]
      [--library-db <path>] [--no-sound] [--no-clipboard] [--no-tray]
      [--synthetic] [--synthetic-size <w>x<h>] [--kill-feed] [--overwatch] [--capture-foreground]
      [--save-after <s>] [--run-for <s>] [--pipe <name>] [--no-ipc]
      [--test-fault <kind>@<s>] [--test-vendor <id>] [--test-free-mb <n>] [--console]
      [--after <pid>]
  fn8 --self-test

Flags:
  --game <exe>        Also record this game when it is not fullscreen (for example
                      Overwatch.exe). It joins games.allow for this run.
  --capture window|monitor
                      Record only the game window, or its whole monitor (config: capture.mode,
                      default window).
  --mic on|off        Mix the microphone into the clip (config: audio.microphone, default on;
                      the device: audio.microphone_device, default the Windows default input).
  --discord on|off    Mix Discord voice chat into the clip, as its own track (config:
                      audio.discord_voice, default on). The music apps: audio.music, default on.
  --normalize on|off  Even out the clip loudness on save (config: audio.normalize, default off).
                      It has no effect while --balance is on.
  --balance on|off    Make the game, the voices and the music about equally loud in each saved
                      clip (config: audio.balance, default off).
  --seconds N         Clip length in seconds (config: clip.seconds, default 30).
  --limit-mb N        Size limit of a clip in MB, 1 MB = 1,000,000 bytes (config: clip.limit_bytes,
                      default 20; at most 50 without Advanced mode).
  --out-dir <path>    Clip folder (default %USERPROFILE%\\Videos\\fn8).
  --library-db <path> Clip index (default %LOCALAPPDATA%\\fn8\\library.db).
  --no-sound          Do not play the save and error sounds.
  --no-clipboard      Do not put the saved clip on the clipboard.
  --no-tray           Do not show the system tray icon.
  --synthetic         Record a test pattern and a test tone instead of the screen and the audio.
  --synthetic-size <w>x<h>
                      With --synthetic only: the size of the test pattern (default 1920x1080;
                      even numbers, 32 or more), for example 2560x1440 (tests).
  --kill-feed         With --synthetic only: the test pattern shows a kill feed of Valorant
                      on a fixed script (2 own kills 9 s apart, a row of other players and
                      an own death, each 24 s), and the buffer counts as the game VALORANT
                      for the highlights. With highlights.enabled = true in the config, fn8
                      saves automatic clips with no game: the region tap reads the kill feed
                      from the GPU, the detector finds the rows, and fn8 saves the clips into
                      the folder Highlights of the clip folder (tests of the highlights, and
                      the third leg of scripts\\auto-fps-ab.ps1).
  --overwatch         With --synthetic only: the test pattern shows the 2 parts of the picture
                      that fn8 reads in Overwatch 2, on a fixed script (a multi-kill line of
                      level 2 that goes to level 3, a death box, and a view in which a line
                      shows again, each 24 s), and the buffer counts as the game Overwatch for
                      the highlights (tests of the highlights of Overwatch 2). Not with
                      --kill-feed.
  --capture-foreground
                      Record the window that has focus when fn8 starts, also if it is no game
                      (tests).
  --save-after <s>    Save one clip this many seconds after the buffer starts (tests).
  --run-for <s>       Stop this many seconds after fn8 starts (tests).
  --pipe <name>       Name of the pipe for the fn8 app, and of the one-copy lock (tests).
                      Letters, digits, - and _ only. Default: fn8-<user name>.
  --no-ipc            Do not open the pipe for the fn8 app (tests).
  --test-fault <kind>@<s>
                      With --synthetic only: make a fault this many seconds after fn8
                      starts (tests). Kinds: video-stall, gpu-lost, audio-device-change,
                      audio-stream-fail. Use the flag again for more faults.
  --test-vendor <id>  With --synthetic only: treat the GPU as one of this PCI vendor ID, for
                      example 0x8086 (tests of a GPU without a video encoder).
  --test-free-mb <n>  With --synthetic only: the drive of the clip folder has this many MB
                      free (tests of the low-disk warning and the save guard).
  --console           Print each line on the console (stdout) instead of the log file
                      %LOCALAPPDATA%\\fn8\\logs\\fn8.log (tests, and fn8 as a service).
  --after <pid>       Wait until this process ends, at most 20 s, then start. The tray item
                      Restart starts the new fn8 with it.
  --self-test         Test the video encoder of this PC and exit: list the GPUs, encode 3 s of
                      a test pattern (1080p60) with each codec of the GPU at two speeds into a
                      temp folder, check and delete the files, print a report. No window, no
                      screen capture, no sound, no microphone. Exit code 0 when all pass.
  --help              Show this text.

Stop fn8 with Ctrl+C, Exit in the tray menu, or the Quit request on the pipe (fn8-update sends
it). Restart in the tray menu starts fn8 again.
Only one fn8 runs for each user: a second copy exits with code 2.";

/// A failure that `--test-fault` makes in a `--synthetic` run, so tests can check the
/// recovery (`docs/PLAN.md` section 5.10) without a broken GPU or a removed device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestFault {
    /// Video packets stop reaching the ring until the video pipeline starts again.
    VideoStall,
    /// Like `VideoStall`, and the recorder sees the GPU device as lost.
    GpuLost,
    /// The audio stream goes silent and the default audio device changes.
    AudioDeviceChange,
    /// The audio stream stops with a read error, as after a removed device.
    AudioStreamFail,
}

impl TestFault {
    /// The name in `--test-fault`.
    pub fn name(self) -> &'static str {
        match self {
            TestFault::VideoStall => "video-stall",
            TestFault::GpuLost => "gpu-lost",
            TestFault::AudioDeviceChange => "audio-device-change",
            TestFault::AudioStreamFail => "audio-stream-fail",
        }
    }
}

/// The parsed flags. `None` and `false` mean: use the config file value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    /// `--game`: executable name of a game that arms also when it is not fullscreen.
    pub game: Option<String>,
    /// `--capture window|monitor`: overrides `capture.mode`.
    pub capture: Option<CaptureMode>,
    /// `--capture-foreground`: arm on the window that has focus at the start (tests).
    pub capture_foreground: bool,
    /// `--seconds`: clip length.
    pub seconds: Option<u32>,
    /// `--limit-mb`, converted to bytes (1 MB = 1,000,000 bytes).
    pub limit_bytes: Option<u64>,
    /// `--out-dir`: clip folder.
    pub out_dir: Option<PathBuf>,
    /// `--library-db`: clip index file.
    pub library_db: Option<PathBuf>,
    /// `--no-sound`.
    pub no_sound: bool,
    /// `--no-clipboard`.
    pub no_clipboard: bool,
    /// `--no-tray`.
    pub no_tray: bool,
    /// `--synthetic`: test pattern and test tone instead of the screen and the audio.
    pub synthetic: bool,
    /// `--synthetic-size`: the size of the test pattern.
    pub synthetic_size: Option<(u32, u32)>,
    /// `--kill-feed`: the test pattern is a kill feed, and the buffer counts as `VALORANT`
    /// for the highlights.
    pub kill_feed: bool,
    /// `--overwatch`: the test pattern shows the 2 parts of Overwatch 2, and the buffer counts
    /// as `Overwatch` for the highlights.
    pub overwatch: bool,
    /// `--mic on|off`: mix the microphone into the clip.
    pub mic: Option<bool>,
    /// `--discord on|off`: mix Discord voice chat into the clip.
    pub discord: Option<bool>,
    /// `--normalize on|off`: even out the clip loudness on save.
    pub normalize: Option<bool>,
    /// `--balance on|off`: make the sources of each saved clip about equally loud.
    pub balance: Option<bool>,
    /// `--save-after`: save one clip this long after the buffer started.
    pub save_after: Option<Duration>,
    /// `--run-for`: stop this long after fn8 started.
    pub run_for: Option<Duration>,
    /// `--pipe`: pipe name for the fn8 app and key of the one-copy lock.
    pub pipe: Option<String>,
    /// `--no-ipc`: no pipe for the fn8 app.
    pub no_ipc: bool,
    /// `--test-fault`: faults and their times after the start, in the order given.
    pub test_faults: Vec<(TestFault, Duration)>,
    /// `--test-vendor`: the PCI vendor ID that the recorder sees instead of the real one.
    pub test_vendor: Option<u32>,
    /// `--test-free-mb`, converted to bytes: the free space of the drive of the clip folder.
    pub test_free_bytes: Option<u64>,
    /// `--self-test`: test the video encoder and exit.
    pub self_test: bool,
    /// `--console`: lines to stdout, `tracing` messages to stderr, no log file.
    pub console: bool,
    /// `--after <pid>`: wait until this process ended before the start (`Restart`).
    pub after: Option<u32>,
    /// `--help`.
    pub help: bool,
}

/// Highest accepted `--seconds` value. 10 minutes of 50 MB-class video is about 1 GB of RAM.
pub const MAX_SECONDS: u32 = 600;

/// Parses the flags after the program name. Returns the message to print for a bad flag.
pub fn parse_args<I>(args: I) -> Result<Args, String>
where
    I: IntoIterator<Item = String>,
{
    let mut parsed = Args::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--game" => {
                let game = value("--game")?;
                if game.trim().is_empty() {
                    return Err("--game needs an exe name, for example Overwatch.exe".into());
                }
                parsed.game = Some(game);
            }
            "--capture" => {
                parsed.capture = Some(match value("--capture")?.to_ascii_lowercase().as_str() {
                    "window" => CaptureMode::Window,
                    "monitor" => CaptureMode::Monitor,
                    other => return Err(format!("--capture needs window or monitor, not {other}")),
                })
            }
            "--capture-foreground" => parsed.capture_foreground = true,
            "--seconds" => {
                let seconds: u32 = number(&value("--seconds")?, "--seconds")?;
                if seconds == 0 || seconds > MAX_SECONDS {
                    return Err(format!("--seconds must be 1 to {MAX_SECONDS}"));
                }
                parsed.seconds = Some(seconds);
            }
            "--limit-mb" => {
                let mb: u64 = number(&value("--limit-mb")?, "--limit-mb")?;
                if mb == 0 || mb > 10_000 {
                    return Err("--limit-mb must be 1 to 10000".into());
                }
                parsed.limit_bytes = Some(mb * 1_000_000);
            }
            "--out-dir" => parsed.out_dir = Some(PathBuf::from(value("--out-dir")?)),
            "--library-db" => parsed.library_db = Some(PathBuf::from(value("--library-db")?)),
            "--no-sound" => parsed.no_sound = true,
            "--no-clipboard" => parsed.no_clipboard = true,
            "--no-tray" => parsed.no_tray = true,
            "--synthetic" => parsed.synthetic = true,
            "--synthetic-size" => parsed.synthetic_size = Some(size(&value("--synthetic-size")?)?),
            "--kill-feed" => parsed.kill_feed = true,
            "--overwatch" => parsed.overwatch = true,
            "--mic" => parsed.mic = Some(on_off(&value("--mic")?, "--mic")?),
            "--discord" => parsed.discord = Some(on_off(&value("--discord")?, "--discord")?),
            "--normalize" => {
                parsed.normalize = Some(on_off(&value("--normalize")?, "--normalize")?)
            }
            "--balance" => parsed.balance = Some(on_off(&value("--balance")?, "--balance")?),
            "--save-after" => {
                parsed.save_after = Some(seconds(&value("--save-after")?, "--save-after")?)
            }
            "--run-for" => parsed.run_for = Some(seconds(&value("--run-for")?, "--run-for")?),
            "--pipe" => {
                let name = value("--pipe")?;
                let valid = !name.is_empty()
                    && name.len() <= 100
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if !valid {
                    return Err("--pipe needs 1 to 100 letters, digits, - or _ characters".into());
                }
                parsed.pipe = Some(name);
            }
            "--no-ipc" => parsed.no_ipc = true,
            "--test-fault" => {
                let spec = value("--test-fault")?;
                parsed.test_faults.push(test_fault(&spec)?);
            }
            "--test-vendor" => {
                let text = value("--test-vendor")?;
                let digits = text
                    .trim()
                    .trim_start_matches("0x")
                    .trim_start_matches("0X");
                parsed.test_vendor = Some(u32::from_str_radix(digits, 16).map_err(|_| {
                    format!("--test-vendor needs a hexadecimal vendor ID, not {text}")
                })?);
            }
            "--test-free-mb" => {
                let mb: u64 = number(&value("--test-free-mb")?, "--test-free-mb")?;
                parsed.test_free_bytes = Some(mb.saturating_mul(1_000_000));
            }
            "--self-test" => parsed.self_test = true,
            "--after" => parsed.after = Some(number(&value("--after")?, "--after")?),
            "--console" => parsed.console = true,
            "--help" | "-h" | "/?" => parsed.help = true,
            other => return Err(format!("unknown flag {other}. Run fn8 --help")),
        }
    }
    if !parsed.test_faults.is_empty() && !parsed.synthetic {
        return Err("--test-fault needs --synthetic".into());
    }
    if parsed.test_vendor.is_some() && !parsed.synthetic {
        return Err("--test-vendor needs --synthetic".into());
    }
    if parsed.test_free_bytes.is_some() && !parsed.synthetic {
        return Err("--test-free-mb needs --synthetic".into());
    }
    if parsed.kill_feed && !parsed.synthetic {
        return Err("--kill-feed needs --synthetic".into());
    }
    if parsed.overwatch && !parsed.synthetic {
        return Err("--overwatch needs --synthetic".into());
    }
    if parsed.overwatch && parsed.kill_feed {
        return Err("--overwatch and --kill-feed exclude each other".into());
    }
    if parsed.synthetic_size.is_some() && !parsed.synthetic {
        return Err("--synthetic-size needs --synthetic".into());
    }
    Ok(parsed)
}

/// The flags of the copy that the tray item `Restart` starts: the flags of this copy
/// (`args`, after the program name) without its own `--after`, and `--after <pid>` (this
/// process).
pub fn restart_args<I>(args: I, pid: u32) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut out = Vec::new();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        if arg == "--after" {
            it.next();
        } else {
            out.push(arg);
        }
    }
    out.push("--after".into());
    out.push(pid.to_string());
    out
}

fn test_fault(spec: &str) -> Result<(TestFault, Duration), String> {
    let (kind, at) = spec
        .split_once('@')
        .ok_or_else(|| format!("--test-fault needs <kind>@<seconds>, not {spec}"))?;
    let kind = match kind {
        "video-stall" => TestFault::VideoStall,
        "gpu-lost" => TestFault::GpuLost,
        "audio-device-change" => TestFault::AudioDeviceChange,
        "audio-stream-fail" => TestFault::AudioStreamFail,
        other => return Err(format!("--test-fault: unknown kind {other}")),
    };
    Ok((kind, seconds(at, "--test-fault")?))
}

fn on_off(text: &str, name: &str) -> Result<bool, String> {
    match text.to_ascii_lowercase().as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("{name} needs on or off, not {other}")),
    }
}

fn number<T: std::str::FromStr>(text: &str, name: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{name} needs a whole number, not {text}"))
}

/// `<w>x<h>`: both even, 32 to 8192.
fn size(text: &str) -> Result<(u32, u32), String> {
    let bad =
        || format!("--synthetic-size needs <width>x<height>, for example 2560x1440, not {text}");
    let (w, h) = text.trim().split_once(['x', 'X']).ok_or_else(bad)?;
    let w: u32 = w.parse().map_err(|_| bad())?;
    let h: u32 = h.parse().map_err(|_| bad())?;
    let fits = |v: u32| (32..=8192).contains(&v) && v.is_multiple_of(2);
    if !fits(w) || !fits(h) {
        return Err(format!(
            "--synthetic-size needs even sizes from 32 to 8192, not {text}"
        ));
    }
    Ok((w, h))
}

fn seconds(text: &str, name: &str) -> Result<Duration, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("{name} needs a number of seconds, not {text}"))?;
    if !value.is_finite() || value <= 0.0 || value > 86_400.0 {
        return Err(format!(
            "{name} must be more than 0 and at most 86400 seconds"
        ));
    }
    Ok(Duration::from_secs_f64(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        parse_args(line.split_whitespace().map(String::from))
    }

    #[test]
    fn test_flags_of_the_acceptance_run() {
        let args = parse(
            "--synthetic --seconds 30 --limit-mb 20 --save-after 35 --run-for 40 --no-sound \
             --no-clipboard --out-dir scratch/c1 --library-db scratch/c1/lib.db --mic off \
             --console",
        )
        .unwrap();
        assert_eq!(
            args,
            Args {
                seconds: Some(30),
                limit_bytes: Some(20_000_000),
                out_dir: Some(PathBuf::from("scratch/c1")),
                library_db: Some(PathBuf::from("scratch/c1/lib.db")),
                no_sound: true,
                no_clipboard: true,
                synthetic: true,
                save_after: Some(Duration::from_secs(35)),
                run_for: Some(Duration::from_secs(40)),
                mic: Some(false),
                console: true,
                ..Args::default()
            }
        );
    }

    #[test]
    fn limit_uses_decimal_megabytes() {
        assert_eq!(
            parse("--limit-mb 50").unwrap().limit_bytes,
            Some(50_000_000)
        );
    }

    #[test]
    fn mic_flag_takes_on_or_off() {
        assert_eq!(parse("--mic on").unwrap().mic, Some(true));
        assert_eq!(parse("--mic OFF").unwrap().mic, Some(false));
        assert_eq!(parse("").unwrap().mic, None);
    }

    #[test]
    fn discord_flag_takes_on_or_off() {
        assert_eq!(parse("--discord off").unwrap().discord, Some(false));
        assert_eq!(parse("--discord ON").unwrap().discord, Some(true));
        assert_eq!(parse("").unwrap().discord, None);
        assert!(parse("--discord maybe").is_err());
    }

    #[test]
    fn normalize_flag_takes_on_or_off() {
        assert_eq!(parse("--normalize off").unwrap().normalize, Some(false));
        assert_eq!(parse("--normalize ON").unwrap().normalize, Some(true));
        assert_eq!(parse("").unwrap().normalize, None);
        assert!(parse("--normalize").is_err());
        assert!(parse("--normalize maybe").is_err());
    }

    #[test]
    fn balance_flag_takes_on_or_off() {
        assert_eq!(parse("--balance off").unwrap().balance, Some(false));
        assert_eq!(parse("--balance ON").unwrap().balance, Some(true));
        assert_eq!(parse("").unwrap().balance, None);
        assert!(parse("--balance").is_err());
        assert!(parse("--balance maybe").is_err());
    }

    #[test]
    fn capture_flags_parse() {
        assert_eq!(
            parse("--capture window").unwrap().capture,
            Some(CaptureMode::Window)
        );
        assert_eq!(
            parse("--capture MONITOR").unwrap().capture,
            Some(CaptureMode::Monitor)
        );
        assert_eq!(parse("").unwrap().capture, None);
        assert!(parse("--capture-foreground").unwrap().capture_foreground);
        assert!(parse("--capture screen").is_err());
        assert!(parse("--capture").is_err());
    }

    #[test]
    fn test_flags_for_pipe_and_faults_parse() {
        let args = parse(
            "--synthetic --pipe fn8-test_1 --no-ipc --test-fault video-stall@3 \
             --test-fault audio-device-change@4.5",
        )
        .unwrap();
        assert_eq!(args.pipe.as_deref(), Some("fn8-test_1"));
        assert!(args.no_ipc);
        assert_eq!(
            args.test_faults,
            vec![
                (TestFault::VideoStall, Duration::from_secs(3)),
                (TestFault::AudioDeviceChange, Duration::from_millis(4500)),
            ]
        );
    }

    #[test]
    fn self_test_and_test_vendor_parse() {
        assert!(parse("--self-test").unwrap().self_test);
        assert!(!parse("").unwrap().self_test);
        assert_eq!(
            parse("--synthetic --test-vendor 0x8086")
                .unwrap()
                .test_vendor,
            Some(0x8086)
        );
        assert_eq!(
            parse("--synthetic --test-vendor 1002").unwrap().test_vendor,
            Some(0x1002)
        );
        assert!(parse("--test-vendor 0x8086").is_err());
        assert!(parse("--synthetic --test-vendor intel").is_err());
    }

    /// WP-AC7: the test flag of the highlights and the size of the test pattern need
    /// `--synthetic`.
    #[test]
    fn kill_feed_and_synthetic_size_parse() {
        let args = parse("--synthetic --kill-feed --synthetic-size 2560x1440").unwrap();
        assert!(args.kill_feed);
        assert_eq!(args.synthetic_size, Some((2560, 1440)));
        assert_eq!(
            parse("--synthetic --synthetic-size 1440X1080")
                .unwrap()
                .synthetic_size,
            Some((1440, 1080))
        );
        assert!(!parse("--synthetic").unwrap().kill_feed);
        for line in [
            "--kill-feed",
            "--synthetic-size 1920x1080",
            "--synthetic --synthetic-size 1921x1080",
            "--synthetic --synthetic-size 16x16",
            "--synthetic --synthetic-size 1920",
            "--synthetic --synthetic-size big",
        ] {
            assert!(parse(line).is_err(), "{line} was accepted");
        }
    }

    /// WP-AC19: the test flag of Overwatch 2 needs `--synthetic`, and it does not go with
    /// `--kill-feed`.
    #[test]
    fn overwatch_parses_with_synthetic_only() {
        let args = parse("--synthetic --overwatch --synthetic-size 2560x1440").unwrap();
        assert!(args.overwatch && !args.kill_feed);
        assert!(!parse("--synthetic").unwrap().overwatch);
        assert!(parse("--overwatch").is_err());
        assert!(parse("--synthetic --overwatch --kill-feed").is_err());
    }

    #[test]
    fn bad_values_are_rejected() {
        for line in [
            "--seconds 0",
            "--seconds 601",
            "--seconds x",
            "--limit-mb 0",
            "--save-after -1",
            "--run-for",
            "--game",
            "--fast",
            "--mic",
            "--mic yes",
            "--pipe",
            "--pipe a\\b",
            "--pipe a.b",
            "--test-fault video-stall@3",
            "--synthetic --test-fault video-stall",
            "--synthetic --test-fault melt@3",
            "--synthetic --test-fault gpu-lost@0",
        ] {
            assert!(parse(line).is_err(), "{line} was accepted");
        }
    }

    /// The tray item `Restart` starts fn8 with the same flags and `--after <pid>`; a flag
    /// `--after` of the old copy does not stay.
    #[test]
    fn restart_args_keep_the_flags_and_name_the_old_process() {
        let old = ["--console", "--after", "7", "--seconds", "45"].map(String::from);
        assert_eq!(
            restart_args(old, 1234),
            ["--console", "--seconds", "45", "--after", "1234"]
        );
        assert_eq!(restart_args(Vec::new(), 9), ["--after", "9"]);
        assert_eq!(parse("--after 1234").unwrap().after, Some(1234));
        assert!(parse("--after x").is_err());
    }
}
