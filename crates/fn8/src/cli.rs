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
      [--normalize on|off] [--seconds N] [--limit-mb N] [--out-dir <path>]
      [--library-db <path>] [--no-sound] [--no-clipboard] [--no-tray]
      [--synthetic] [--capture-foreground] [--save-after <s>] [--run-for <s>]

Flags:
  --game <exe>        Also record this game when it is not fullscreen (for example
                      Overwatch.exe). It joins games.allow for this run.
  --capture window|monitor
                      Record only the game window, or its whole monitor (config: capture.mode,
                      default window).
  --mic on|off        Mix the default microphone into the clip (config: audio.microphone, default on).
  --discord on|off    Mix Discord voice chat into the clip, with --game (config: audio.discord_voice,
                      default on). System audio already contains Discord.
  --normalize on|off  Even out the clip loudness on save (config: audio.normalize, default on).
  --seconds N         Clip length in seconds (config: clip.seconds, default 30).
  --limit-mb N        Size limit of a clip in MB, 1 MB = 1,000,000 bytes (default 20).
  --out-dir <path>    Clip folder (default %USERPROFILE%\\Videos\\fn8).
  --library-db <path> Clip index (default %LOCALAPPDATA%\\fn8\\library.db).
  --no-sound          Do not play the save and error sounds.
  --no-clipboard      Do not put the saved clip on the clipboard.
  --no-tray           Do not show the system tray icon.
  --synthetic         Record a test pattern and a test tone instead of the screen and the audio.
  --capture-foreground
                      Record the window that has focus when fn8 starts, also if it is no game
                      (tests).
  --save-after <s>    Save one clip this many seconds after the buffer starts (tests).
  --run-for <s>       Stop this many seconds after fn8 starts (tests).
  --help              Show this text.

Stop fn8 with Ctrl+C.";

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
    /// `--mic on|off`: mix the microphone into the clip.
    pub mic: Option<bool>,
    /// `--discord on|off`: mix Discord voice chat into the clip.
    pub discord: Option<bool>,
    /// `--normalize on|off`: even out the clip loudness on save.
    pub normalize: Option<bool>,
    /// `--save-after`: save one clip this long after the buffer started.
    pub save_after: Option<Duration>,
    /// `--run-for`: stop this long after fn8 started.
    pub run_for: Option<Duration>,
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
            "--mic" => parsed.mic = Some(on_off(&value("--mic")?, "--mic")?),
            "--discord" => parsed.discord = Some(on_off(&value("--discord")?, "--discord")?),
            "--normalize" => {
                parsed.normalize = Some(on_off(&value("--normalize")?, "--normalize")?)
            }
            "--save-after" => {
                parsed.save_after = Some(seconds(&value("--save-after")?, "--save-after")?)
            }
            "--run-for" => parsed.run_for = Some(seconds(&value("--run-for")?, "--run-for")?),
            "--help" | "-h" | "/?" => parsed.help = true,
            other => return Err(format!("unknown flag {other}. Run fn8 --help")),
        }
    }
    Ok(parsed)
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
             --no-clipboard --out-dir scratch/c1 --library-db scratch/c1/lib.db --mic off",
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
        ] {
            assert!(parse(line).is_err(), "{line} was accepted");
        }
    }
}
