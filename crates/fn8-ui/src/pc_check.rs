//! The PC check (WP-PC1): the software and the PC state that can conflict with fn8, for
//! Settings > `PC check`, the first run and the log export (`summary.txt`, `pc_check.json`).
//!
//! The owner (2026-12-07): "making sure that the PC that function 8 is running on ensures that
//! every software that is running or might be conflicting is informed to the user ... So I can
//! also check why my version is running and why my friend's one is not running well."
//!
//! A run has 2 steps:
//!
//! 1. `probe::gather` reads local facts into [`Facts`]: the process list, a few registry
//!    values (read only), the OBS profiles, a `RegisterHotKey` probe of the save key that is
//!    released at once, the elevation of the game and of fn8, the Direct3D fullscreen state,
//!    the graphics cards (DXGI, no device and no encoder opens) with the driver version and
//!    date, the free space at the clip folder and the power state. No network, no admin
//!    rights, no window, no registry write.
//! 2. [`findings`] turns the facts into [`PcFinding`]s, most severe first. It reads nothing
//!    else, so the tests give it fake facts.
//!
//! The 5 groups of the owner's form: other recorders, the save key (taken, or a game that runs
//! as administrator), overlays and audio mixers, the PC state, and anti-cheat (information
//! only: fn8 does not inject code into games).
//!
//! [`PcChecks`] holds the last result and runs one check at a time. The app runs a check at
//! its start and when the recorder status names a new game ([`PcChecks::new_game`]); each run
//! ends with the event [`crate::UiEvent::PcCheck`].

mod probe;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use fn8_types::config::KeyChord;
use fn8_types::ipc::Status;
use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::log_export::Stamp;

/// The result of one run of the PC check: the answer of the commands `pc_check` and
/// `last_pc_check`, and of the event `pc_check`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcCheck {
    /// The end of the run: milliseconds since 1970-01-01 00:00 UTC.
    pub at_ms: u64,
    /// The findings, most severe first ([`FindingLevel`] order), else in the order of the checks.
    pub findings: Vec<PcFinding>,
}

/// How much a finding matters. The order is the order of the list: `blocks` first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingLevel {
    /// fn8 cannot record or save a clip until the user acts.
    Blocks,
    /// fn8 works, but this can cost FPS, take the save key or stop the capture.
    MayAffect,
    /// A fact for the comparison of 2 PCs. No action is needed.
    Info,
}

impl FindingLevel {
    /// The words of the level in `summary.txt`.
    pub fn words(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::MayAffect => "may affect",
            Self::Info => "info",
        }
    }
}

/// The group of a finding: the 5 groups of the owner's form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingGroup {
    /// Other recorders: NVIDIA Instant Replay, Medal, Outplayed, OBS, Steam, Xbox Game Bar.
    Recorders,
    /// The save key: taken by another program, or a game that runs as administrator.
    Hotkey,
    /// Overlays and audio mixers: Discord, RivaTuner, MSI Afterburner, Sonar, Voicemeeter.
    Overlays,
    /// The PC state: recorder, encoder, driver age, disk space, fullscreen mode, power.
    PcState,
    /// Anti-cheat software: information only.
    AntiCheat,
}

impl FindingGroup {
    /// The words of the group in `summary.txt`.
    pub fn words(self) -> &'static str {
        match self {
            Self::Recorders => "Recorders",
            Self::Hotkey => "Save key",
            Self::Overlays => "Overlays",
            Self::PcState => "PC",
            Self::AntiCheat => "Anti-cheat",
        }
    }
}

/// One thing that the check saw.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcFinding {
    /// The check, for example `medal` or `driver_age`. `id` with `name` is unique in a run (a
    /// check of each graphics card gives one finding for each card).
    pub id: String,
    /// The group of the check.
    pub group: FindingGroup,
    /// How much it matters.
    pub level: FindingLevel,
    /// The program or the item, for example `Medal` or `NVIDIA GeForce RTX 4070`.
    pub name: String,
    /// What fn8 saw (the process name, the registry value or the number) and what it costs,
    /// in Simplified Technical English.
    pub detail: String,
    /// One action that removes the problem, or `None` when no action is needed.
    pub fix: Option<String>,
}

/// A page of the Windows settings that the button `Open` of a finding opens (the command
/// `open_windows_settings`, `design/v2/spec.md` section 21.4). A fixed list: the app sends a
/// name, never an address, so no other page and no other program can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowsSettingsPage {
    /// Settings > Gaming > Captures: the background recording of Xbox Game Bar (finding
    /// `xbox_game_bar`).
    GamingCaptures,
}

impl WindowsSettingsPage {
    /// The `ms-settings:` address of the page.
    pub fn address(self) -> &'static str {
        match self {
            Self::GamingCaptures => "ms-settings:gaming-gamedvr",
        }
    }
}

/// The local facts of one run. [`findings`] reads only these.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The executable names of the running processes as Windows gives them, for example
    /// `Medal.exe`. The checks compare them without letter case.
    pub processes: Vec<String>,
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR\HistoricalCaptureEnabled`: 1
    /// when Xbox Game Bar records in the background. `None`: the value is absent.
    pub game_bar_background: Option<u32>,
    /// True when an OBS profile has the replay buffer on (`RecRB=true` in a `basic.ini`).
    pub obs_replay_buffer: bool,
    /// The name of the save key, for example `F8`.
    pub save_key: String,
    /// `Some(true)` when `RegisterHotKey` refused the save key because another program holds
    /// it. `None`: the probe did not run or failed for another reason.
    pub save_key_taken: Option<bool>,
    /// `Some(false)` when the recorder (`fn8.exe`) does not run. `None`: unknown.
    pub recorder_runs: Option<bool>,
    /// The encoder line of the recorder (`Status.encoder`), empty when the recorder does not run.
    pub encoder_line: String,
    /// True when fn8 runs as administrator. `None`: unknown.
    pub fn8_elevated: Option<bool>,
    /// The game that the recorder records, or `None`.
    pub game: Option<GameFacts>,
    /// The graphics cards, in high-performance order.
    pub gpus: Vec<GpuFacts>,
    /// The free space at the clip folder, or `None` when Windows did not give it.
    pub disk: Option<DiskFacts>,
    /// The power state.
    pub power: PowerFacts,
    /// The time of the run: seconds since 1970 UTC.
    pub now_unix_s: i64,
}

/// The facts of the game that the recorder records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameFacts {
    /// The name of the game (`Status.game`), for example `VALORANT`.
    pub name: String,
    /// Its program file name, for example `VALORANT-Win64-Shipping.exe`.
    pub exe: String,
    /// `TokenElevation` of its process. `None`: the process refused the query (anti-cheat), or
    /// fn8 did not find it.
    pub elevated: Option<bool>,
    /// `Some(true)` when Windows reports a Direct3D exclusive fullscreen app and the game has
    /// the focus. `None`: the game does not have the focus, so fn8 cannot tell.
    pub exclusive_fullscreen: Option<bool>,
    /// The compatibility flags of its program (`AppCompatFlags\Layers`), for example
    /// `~ DISABLEDXMAXIMIZEDWINDOWEDMODE RUNASADMIN`, or `None`.
    pub compat_layers: Option<String>,
}

/// One graphics card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuFacts {
    /// For example `NVIDIA GeForce RTX 4070`.
    pub name: String,
    /// The PCI vendor ID (NVIDIA `0x10DE`, AMD `0x1002`).
    pub vendor_id: u32,
    /// `DriverVersion` of the display class key, for example `32.0.15.6094`.
    pub driver_version: Option<String>,
    /// `DriverDate` of the display class key.
    pub driver_date: Option<Stamp>,
}

/// The free space at the clip folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskFacts {
    /// The clip folder.
    pub folder: PathBuf,
    /// The bytes free for this user on its disk.
    pub free_bytes: u64,
}

/// The power state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerFacts {
    /// The GUID of the active power plan in lower case (`PowerGetActiveScheme`), or `None`.
    pub scheme: Option<String>,
    /// True when the PC runs on battery (`ACLineStatus` 0).
    pub on_battery: bool,
    /// True when Energy saver (battery saver) is on (`SystemStatusFlag` 1).
    pub energy_saver: bool,
}

impl Facts {
    /// The first running process with one of the names `exes` (lower case), as Windows gives it.
    fn running(&self, exes: &[&str]) -> Option<&str> {
        self.processes
            .iter()
            .find(|exe| exes.iter().any(|want| exe.eq_ignore_ascii_case(want)))
            .map(String::as_str)
    }
}

/// The GUID of the power plan `Power saver`.
const POWER_SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
/// The other power plans of Windows by GUID.
const PLANS: [(&str, &str); 3] = [
    ("381b4222-f694-41f0-9685-ff5bb260df2e", "Balanced"),
    ("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", "High performance"),
    (
        "e9a42b02-d5df-448d-aa00-03f14749eb61",
        "Ultimate performance",
    ),
];
/// Below this free space at the clip folder, fn8 cannot save clips for long: blocks.
const DISK_BLOCKS_BYTES: u64 = 1_000_000_000;
/// Below this free space at the clip folder: may affect.
const DISK_LOW_BYTES: u64 = 5_000_000_000;
/// A graphics driver older than this many days: may affect.
const OLD_DRIVER_DAYS: i64 = 365;
/// The compatibility flag that turns off fullscreen optimizations (exclusive fullscreen).
const NO_FSO_FLAG: &str = "DISABLEDXMAXIMIZEDWINDOWEDMODE";
/// The compatibility flag that always starts a program as administrator.
const RUN_AS_ADMIN_FLAG: &str = "RUNASADMIN";
/// The PCI vendor ID of NVIDIA.
const NVIDIA: u32 = 0x10DE;
/// The PCI vendor ID of AMD.
const AMD: u32 = 0x1002;

/// A check that gives one finding when one of its processes runs.
struct Program {
    id: &'static str,
    group: FindingGroup,
    level: FindingLevel,
    name: &'static str,
    /// The process names, lower case.
    exes: &'static [&'static str],
    /// The detail; `{exe}` becomes the process name that runs.
    detail: &'static str,
    fix: Option<&'static str>,
}

/// The detail of each anti-cheat finding.
const ANTI_CHEAT: &str = "{exe} runs. Information only: fn8 does not inject code into games.";

/// The checks of running programs, in the order of the list.
const PROGRAMS: &[Program] = &[
    Program {
        id: "nvidia_instant_replay",
        group: FindingGroup::Recorders,
        level: FindingLevel::MayAffect,
        name: "NVIDIA Instant Replay",
        exes: &["nvidia share.exe", "nvsphelper64.exe"],
        detail: "The NVIDIA overlay runs ({exe}). With Instant Replay on, it records all the time: a second NVENC session and GPU time.",
        fix: Some("Press Alt+Z, then turn off Instant Replay."),
    },
    Program {
        id: "medal",
        group: FindingGroup::Recorders,
        level: FindingLevel::MayAffect,
        name: "Medal",
        exes: &["medal.exe", "medalencoder.exe"],
        detail: "Medal runs ({exe}). It keeps its own clip buffer: a second encoder session, GPU time and a second clip key.",
        fix: Some("Close Medal, or turn off its clip recording."),
    },
    Program {
        id: "outplayed",
        group: FindingGroup::Recorders,
        level: FindingLevel::MayAffect,
        name: "Outplayed",
        exes: &["outplayed.exe"],
        detail: "Outplayed runs ({exe}). It records games: a second encoder session and GPU time.",
        fix: Some("Close Outplayed, or turn off its game recording."),
    },
    Program {
        id: "overwolf",
        group: FindingGroup::Recorders,
        level: FindingLevel::Info,
        name: "Overwolf",
        exes: &["overwolf.exe"],
        detail: "Overwolf runs ({exe}). Overwolf apps such as Outplayed can record games with a second encoder session.",
        fix: Some("Close the Overwolf apps that record games."),
    },
    Program {
        id: "steam_recording",
        group: FindingGroup::Recorders,
        level: FindingLevel::Info,
        name: "Steam game recording",
        exes: &["steam.exe"],
        detail: "Steam runs ({exe}). With Record in background, Steam records each game with a second encoder session. fn8 cannot read this setting.",
        fix: Some("Set Steam > Settings > Game Recording to Off or Record manually."),
    },
    Program {
        id: "discord_overlay",
        group: FindingGroup::Overlays,
        level: FindingLevel::Info,
        name: "Discord overlay",
        exes: &["discord.exe", "discordptb.exe", "discordcanary.exe"],
        detail: "Discord runs ({exe}). Its in-game overlay draws into the game and costs some FPS. fn8 cannot read whether it is on.",
        fix: Some("Turn off Discord > Settings > Game Overlay if you do not use it."),
    },
    Program {
        id: "rivatuner",
        group: FindingGroup::Overlays,
        level: FindingLevel::MayAffect,
        name: "RivaTuner",
        exes: &["rtss.exe"],
        detail: "RivaTuner Statistics Server runs ({exe}). It hooks each game to draw an overlay or limit FPS. This costs FPS and can stop the capture.",
        fix: Some("Close RivaTuner, or set its Application detection level to None."),
    },
    Program {
        id: "afterburner",
        group: FindingGroup::Overlays,
        level: FindingLevel::Info,
        name: "MSI Afterburner",
        exes: &["msiafterburner.exe"],
        detail: "MSI Afterburner runs ({exe}). Its in-game overlay comes from RivaTuner.",
        fix: None,
    },
    Program {
        id: "sonar",
        group: FindingGroup::Overlays,
        level: FindingLevel::Info,
        name: "SteelSeries Sonar",
        exes: &["steelseriessonar.exe"],
        detail: "SteelSeries Sonar runs ({exe}). fn8 records game and Discord sound for each program, so Sonar does not change these tracks.",
        fix: None,
    },
    Program {
        id: "voicemeeter",
        group: FindingGroup::Overlays,
        level: FindingLevel::Info,
        name: "Voicemeeter",
        exes: &[
            "voicemeeter.exe",
            "voicemeeter_x64.exe",
            "voicemeeterpro.exe",
            "voicemeeterpro_x64.exe",
            "voicemeeter8.exe",
            "voicemeeter8x64.exe",
        ],
        detail: "Voicemeeter runs ({exe}). fn8 records game and Discord sound for each program, but the microphone comes from Mic device.",
        fix: Some("Check that Settings > Audio > Mic device names your microphone."),
    },
    Program {
        id: "vanguard",
        group: FindingGroup::AntiCheat,
        level: FindingLevel::Info,
        name: "Riot Vanguard",
        exes: &["vgc.exe", "vgtray.exe"],
        detail: ANTI_CHEAT,
        fix: None,
    },
    Program {
        id: "faceit",
        group: FindingGroup::AntiCheat,
        level: FindingLevel::Info,
        name: "FACEIT",
        exes: &["faceitservice.exe", "faceitclient.exe", "faceit.exe"],
        detail: ANTI_CHEAT,
        fix: None,
    },
    Program {
        id: "easyanticheat",
        group: FindingGroup::AntiCheat,
        level: FindingLevel::Info,
        name: "EasyAntiCheat",
        exes: &["easyanticheat.exe", "easyanticheat_eos.exe"],
        detail: ANTI_CHEAT,
        fix: None,
    },
    Program {
        id: "battleye",
        group: FindingGroup::AntiCheat,
        level: FindingLevel::Info,
        name: "BattlEye",
        exes: &["beservice.exe", "beservice_x64.exe"],
        detail: ANTI_CHEAT,
        fix: None,
    },
];

/// The OBS programs.
const OBS: [&str; 2] = ["obs64.exe", "obs32.exe"];

/// Collects the findings of one run.
struct Out(Vec<PcFinding>);

impl Out {
    fn push(
        &mut self,
        (id, group, level): (&str, FindingGroup, FindingLevel),
        name: impl Into<String>,
        detail: impl Into<String>,
        fix: Option<String>,
    ) {
        self.0.push(PcFinding {
            id: id.to_owned(),
            group,
            level,
            name: name.into(),
            detail: detail.into(),
            fix,
        });
    }
}

/// The findings of `facts`, most severe first; the same level keeps the order of the checks.
pub fn findings(facts: &Facts) -> Vec<PcFinding> {
    use FindingGroup::{Hotkey, PcState, Recorders};
    use FindingLevel::{Blocks, Info, MayAffect};

    let mut out = Out(Vec::new());
    let key = facts.save_key.as_str();

    if facts.recorder_runs == Some(false) {
        out.push(
            ("recorder", PcState, Blocks),
            "fn8 recorder",
            format!("The recorder (fn8.exe) does not run, so {key} saves no clip."),
            Some("Click Start in fn8, or start fn8 again.".into()),
        );
    }

    for program in PROGRAMS {
        if let Some(exe) = facts.running(program.exes) {
            out.push(
                (program.id, program.group, program.level),
                program.name,
                program.detail.replace("{exe}", exe),
                program.fix.map(str::to_owned),
            );
        }
    }
    if let Some(exe) = facts.running(&OBS) {
        let (level, detail) = if facts.obs_replay_buffer {
            (
                MayAffect,
                format!(
                    "OBS runs ({exe}), and an OBS profile has the replay buffer on (RecRB=true). A running replay buffer uses a second encoder session."
                ),
            )
        } else {
            (
                Info,
                format!(
                    "OBS runs ({exe}). A recording, stream or replay buffer of OBS uses a second encoder session."
                ),
            )
        };
        out.push(
            ("obs", Recorders, level),
            "OBS",
            detail,
            Some("Stop the replay buffer and the recording of OBS while you play.".into()),
        );
    }
    if facts.game_bar_background == Some(1) {
        out.push(
            ("xbox_game_bar", Recorders, MayAffect),
            "Xbox Game Bar",
            "Xbox Game Bar records in the background (GameDVR HistoricalCaptureEnabled = 1): a second encoder session and GPU time.",
            Some("Turn off Settings > Gaming > Captures > Record what happened.".into()),
        );
    }

    if facts.save_key_taken == Some(true) {
        out.push(
            ("save_key_taken", Hotkey, MayAffect),
            key,
            format!(
                "Another program registered {key} as a global hotkey (RegisterHotKey refused {key}). {key} then also starts the action of that program."
            ),
            Some(
                "Change the key in the other program, or choose another key in Settings > Save > Key."
                    .into(),
            ),
        );
    }
    game_checks(facts, &mut out);

    encoder_checks(facts, &mut out);
    if let Some(disk) = &facts.disk {
        let gb = format!("{:.1}", disk.free_bytes as f64 / 1e9);
        let folder = disk.folder.display();
        let fix = Some("Free space on this disk, or choose another clip folder.".to_owned());
        let (level, detail, fix) = if disk.free_bytes < DISK_BLOCKS_BYTES {
            (
                Blocks,
                format!(
                    "{gb} GB free on the disk of the clip folder ({folder}). A save can fail, and an export needs more space."
                ),
                fix,
            )
        } else if disk.free_bytes < DISK_LOW_BYTES {
            (
                MayAffect,
                format!(
                    "{gb} GB free on the disk of the clip folder ({folder}). A clip needs up to 50 MB, and an export needs more."
                ),
                fix,
            )
        } else {
            (
                Info,
                format!("{gb} GB free on the disk of the clip folder ({folder})."),
                None,
            )
        };
        out.push(("disk_space", PcState, level), "Disk space", detail, fix);
    }
    power_checks(&facts.power, &mut out);

    let mut list = out.0;
    list.sort_by_key(|finding| finding.level);
    list
}

/// The checks of the game: administrator rights, fullscreen mode and compatibility flags.
fn game_checks(facts: &Facts, out: &mut Out) {
    use FindingGroup::{Hotkey, PcState};
    use FindingLevel::{Blocks, Info, MayAffect};

    let key = facts.save_key.as_str();
    let Some(game) = &facts.game else {
        out.push(
            ("no_game", Hotkey, Info),
            "Game",
            "No game runs, so fn8 did not check the administrator rights and the fullscreen mode of a game.",
            Some("Start a game, then click Run again.".into()),
        );
        return;
    };
    let layers = game
        .compat_layers
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase();
    let has_flag = |flag: &str| layers.split_whitespace().any(|word| word == flag);
    let fn8_normal = facts.fn8_elevated == Some(false);
    let admin_fix = Some(format!(
        "Start {} without administrator rights, or start fn8 as administrator.",
        game.name
    ));
    if fn8_normal && game.elevated == Some(true) {
        out.push(
            ("game_elevated", Hotkey, Blocks),
            game.name.as_str(),
            format!(
                "{} runs as administrator ({}), and fn8 does not. Windows then keeps {key} from fn8.",
                game.name, game.exe
            ),
            admin_fix,
        );
    } else if fn8_normal && game.elevated.is_none() && has_flag(RUN_AS_ADMIN_FLAG) {
        out.push(
            ("game_elevated", Hotkey, Blocks),
            game.name.as_str(),
            format!(
                "The compatibility flag {RUN_AS_ADMIN_FLAG} starts {} as administrator, and fn8 does not run as administrator. Windows then keeps {key} from fn8.",
                game.exe
            ),
            admin_fix,
        );
    }
    if game.exclusive_fullscreen == Some(true) {
        out.push(
            ("exclusive_fullscreen", PcState, MayAffect),
            game.name.as_str(),
            format!(
                "{} runs in exclusive fullscreen (Windows reports a Direct3D fullscreen app). Window capture can freeze, and fn8 then records the monitor.",
                game.name
            ),
            Some("Set the display mode of the game to borderless or windowed fullscreen.".into()),
        );
    }
    if has_flag(NO_FSO_FLAG) {
        out.push(
            ("fullscreen_optimizations_off", PcState, MayAffect),
            game.name.as_str(),
            format!(
                "Fullscreen optimizations are off for {} (compatibility flag {NO_FSO_FLAG}), so the game uses exclusive fullscreen.",
                game.exe
            ),
            Some(format!(
                "Clear Disable fullscreen optimizations on the Compatibility tab of {}.",
                game.exe
            )),
        );
    }
}

/// The encoder of the PC and the age of each graphics driver.
fn encoder_checks(facts: &Facts, out: &mut Out) {
    use FindingGroup::PcState;
    use FindingLevel::{Blocks, Info, MayAffect};

    let encoding: Vec<(&GpuFacts, bool)> = facts
        .gpus
        .iter()
        .filter_map(|gpu| {
            let (h264, av1) = crate::gpus::encoders(gpu.vendor_id, &gpu.name);
            h264.then_some((gpu, av1))
        })
        .collect();
    match encoding.first() {
        None => {
            let cards = if facts.gpus.is_empty() {
                "none".to_owned()
            } else {
                facts
                    .gpus
                    .iter()
                    .map(|gpu| gpu.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out.push(
                ("encoder", PcState, Blocks),
                "Video encoder",
                format!(
                    "No graphics card with NVENC (NVIDIA) or AMF (AMD) found. Graphics cards: {cards}."
                ),
                Some("Install the newest driver of your NVIDIA or AMD graphics card.".into()),
            );
        }
        Some((gpu, av1)) => {
            let kind = if gpu.vendor_id == NVIDIA {
                "NVENC"
            } else {
                "AMF"
            };
            let codecs = if *av1 { "H.264 and AV1" } else { "H.264" };
            let mut detail = format!("{kind} {codecs} on {}.", gpu.name);
            if !facts.encoder_line.is_empty() {
                detail.push_str(&format!(" The recorder uses {}.", facts.encoder_line));
            }
            out.push(("encoder", PcState, Info), "Video encoder", detail, None);
        }
    }

    for gpu in facts
        .gpus
        .iter()
        .filter(|gpu| matches!(gpu.vendor_id, NVIDIA | AMD))
    {
        let version = gpu.driver_version.as_deref().unwrap_or("unknown");
        let Some(date) = gpu.driver_date else {
            out.push(
                ("driver_age", PcState, Info),
                gpu.name.as_str(),
                format!("Driver {version}. Windows gave no driver date."),
                None,
            );
            continue;
        };
        let days = (facts.now_unix_s - date.to_unix())
            .div_euclid(86_400)
            .max(0);
        let when = format!("{}-{:02}-{:02}", date.year, date.month, date.day);
        if days > OLD_DRIVER_DAYS {
            out.push(
                ("driver_age", PcState, MayAffect),
                gpu.name.as_str(),
                format!(
                    "Driver {version} is from {when}: {days} days old. An old driver can lack encoder and capture fixes."
                ),
                Some("Install the newest driver of your graphics card.".into()),
            );
        } else {
            out.push(
                ("driver_age", PcState, Info),
                gpu.name.as_str(),
                format!("Driver {version} from {when} ({days} days old)."),
                None,
            );
        }
    }
}

/// The power plan, the battery and Energy saver.
fn power_checks(power: &PowerFacts, out: &mut Out) {
    use FindingGroup::PcState;
    use FindingLevel::{Info, MayAffect};

    if let Some(scheme) = &power.scheme {
        if scheme == POWER_SAVER {
            out.push(
                ("power_plan", PcState, MayAffect),
                "Power plan",
                format!(
                    "The power plan is Power saver ({scheme}). Windows then slows the processor, so the game and fn8 get less time."
                ),
                Some("Choose Balanced or High performance in Control Panel > Power Options.".into()),
            );
        } else {
            let name = PLANS.iter().find(|(guid, _)| guid == scheme).map_or_else(
                || format!("a custom plan ({scheme})"),
                |(_, name)| (*name).to_owned(),
            );
            out.push(
                ("power_plan", PcState, Info),
                "Power plan",
                format!("The power plan is {name}."),
                None,
            );
        }
    }
    if power.on_battery {
        out.push(
            ("battery", PcState, MayAffect),
            "Battery",
            "The PC runs on battery. Windows and the graphics card then run slower.",
            Some("Connect the charger while you play.".into()),
        );
    }
    if power.energy_saver {
        out.push(
            ("energy_saver", PcState, MayAffect),
            "Energy saver",
            "Energy saver is on. Windows then limits background programs such as fn8.",
            Some("Turn off Energy saver in Settings > System > Power & battery.".into()),
        );
    }
}

/// What a live run needs from the app.
#[derive(Clone, Debug, Default)]
pub struct RunInput {
    /// The save key with its modifiers (`hotkey.save_vk`, `hotkey.save_mods`).
    pub save_key: KeyChord,
    /// The clip folder.
    pub clip_folder: PathBuf,
    /// The recorder status: `Some(None)` when the recorder does not run, `None` when fn8 could
    /// not ask it.
    pub status: Option<Option<Status>>,
}

/// One live run on this PC: reads the local facts, then gives the findings. Opens no window,
/// writes nothing and uses no network.
pub fn check(input: &RunInput) -> PcCheck {
    let facts = probe::gather(input);
    PcCheck {
        at_ms: (facts.now_unix_s.max(0) as u64) * 1000,
        findings: findings(&facts),
    }
}

/// The input of a live run from `backend`: the save key and the clip folder of the config (the
/// default config when it cannot be read), and the recorder status.
pub fn input_of(backend: &dyn Backend) -> RunInput {
    let config = backend.read_config().unwrap_or_default();
    let clip_folder = config.storage.folder.clone().unwrap_or_else(|| {
        crate::real::RealPaths::from_env()
            .map(|paths| paths.default_clip_folder)
            .unwrap_or_default()
    });
    RunInput {
        save_key: config.hotkey.save_chord(),
        clip_folder,
        status: backend.status().ok(),
    }
}

/// The PC check state of the app: the last result, one run at a time, and the game of the last
/// status (for the run at a game start).
#[derive(Debug, Default)]
pub struct PcChecks {
    /// Held during a run.
    running: Mutex<()>,
    last: Mutex<Option<PcCheck>>,
    game: Mutex<Option<String>>,
}

impl PcChecks {
    /// Runs a check, after the run that runs now, and keeps the result.
    pub fn run(&self, backend: &dyn Backend) -> PcCheck {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        self.store(check(&input_of(backend)))
    }

    /// Runs a check when no check runs now, and keeps the result. `None`: a check ran already.
    pub fn try_run(&self, backend: &dyn Backend) -> Option<PcCheck> {
        let _running = match self.running.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poison)) => poison.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        Some(self.store(check(&input_of(backend))))
    }

    fn store(&self, check: PcCheck) -> PcCheck {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(check.clone());
        check
    }

    /// The result of the last run, or `None` before the first run ends.
    pub fn last(&self) -> Option<PcCheck> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// True when `status` names a game and the status before did not name the same game: a
    /// game started. The recorder sends a status for each change, so the same game in the next
    /// status gives `false`.
    pub fn new_game(&self, status: Option<&Status>) -> bool {
        let game = status.and_then(|s| s.game.clone());
        let mut last = self.game.lock().unwrap_or_else(PoisonError::into_inner);
        let started = game.is_some() && *last != game;
        *last = game;
        started
    }
}

/// Spawns `fn8-ui-pc-check` at below-normal Windows priority so PC checks stay behind a running
/// game.
fn spawn_pc_check_thread(
    run: impl FnOnce() + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("fn8-ui-pc-check".into())
        .spawn(move || {
            crate::system::set_below_normal("fn8-ui-pc-check");
            run();
        })
}

/// Runs a check with `checks` on a thread of its own when no check runs, then gives the event
/// `pc_check` to `emit`. For the start of the app and a game start.
pub fn run_in_background(
    checks: std::sync::Arc<PcChecks>,
    backend: std::sync::Arc<dyn Backend>,
    emit: impl FnOnce(crate::UiEvent) + Send + 'static,
) {
    let spawned = spawn_pc_check_thread(move || {
        let Some(check) = checks.try_run(backend.as_ref()) else {
            return;
        };
        tracing::info!("PC check: {} findings", check.findings.len());
        emit(crate::UiEvent::PcCheck { check });
    });
    if let Err(err) = spawned {
        tracing::warn!("cannot start the PC check: {err}");
    }
}

/// The lines of the section `PC check` of `summary.txt`: the findings, most severe first, with
/// their fix. `local` gives the local time of a time in seconds since 1970 UTC.
pub fn summary_lines(check: Option<&PcCheck>, local: &dyn Fn(i64) -> Stamp) -> Vec<String> {
    let Some(check) = check else {
        return vec!["- The check did not run.".to_owned()];
    };
    let at = local((check.at_ms / 1000) as i64);
    let mut lines = vec![format!(
        "Run at {:02}:{:02}, {} findings, most severe first.",
        at.hour,
        at.minute,
        check.findings.len()
    )];
    if check.findings.is_empty() {
        lines.push("- Nothing found.".to_owned());
    }
    let mut sorted: Vec<&PcFinding> = check.findings.iter().collect();
    sorted.sort_by_key(|finding| finding.level);
    for finding in sorted {
        let mut line = format!(
            "- [{}] {}: {}: {}",
            finding.level.words(),
            finding.group.words(),
            finding.name,
            finding.detail
        );
        if let Some(fix) = &finding.fix {
            line.push_str(" Fix: ");
            line.push_str(fix);
        }
        lines.push(line);
    }
    lines
}

/// Invented facts with a finding in each level and each group: the user `Sam` and programs
/// that everybody knows. For the fixture `pc_check.json` and the tests.
pub fn sample_facts() -> Facts {
    Facts {
        processes: [
            "System",
            "explorer.exe",
            "Medal.exe",
            "obs64.exe",
            "Discord.exe",
            "RTSS.exe",
            "vgc.exe",
            "VALORANT-Win64-Shipping.exe",
            "fn8.exe",
        ]
        .map(String::from)
        .to_vec(),
        game_bar_background: Some(1),
        obs_replay_buffer: true,
        save_key: "F8".into(),
        save_key_taken: Some(false),
        recorder_runs: Some(true),
        encoder_line: "h264_nvenc 1600x900 60 fps 4.94 Mbps".into(),
        fn8_elevated: Some(false),
        game: Some(GameFacts {
            name: "VALORANT".into(),
            exe: "VALORANT-Win64-Shipping.exe".into(),
            elevated: Some(true),
            exclusive_fullscreen: Some(false),
            compat_layers: None,
        }),
        gpus: vec![GpuFacts {
            name: "NVIDIA GeForce RTX 4070".into(),
            vendor_id: NVIDIA,
            driver_version: Some("32.0.15.6094".into()),
            driver_date: Some(date(2024, 9, 10)),
        }],
        disk: Some(DiskFacts {
            folder: PathBuf::from(r"C:\Users\Sam\Videos\fn8"),
            free_bytes: 3_200_000_000,
        }),
        power: PowerFacts {
            scheme: Some(PLANS[0].0.into()),
            on_battery: false,
            energy_saver: false,
        },
        // 2026-12-07 20:30:00 UTC.
        now_unix_s: 1_796_675_400,
    }
}

/// The check of [`sample_facts`].
pub fn sample_pc_check() -> PcCheck {
    let facts = sample_facts();
    PcCheck {
        at_ms: facts.now_unix_s as u64 * 1000,
        findings: findings(&facts),
    }
}

/// Midnight of a date.
fn date(year: i64, month: u32, day: u32) -> Stamp {
    Stamp {
        year,
        month,
        day,
        hour: 0,
        minute: 0,
        second: 0,
    }
}

/// `DriverDate` of the display class key (`M-D-YYYY`, for example `9-10-2024`) as a date.
fn parse_driver_date(text: &str) -> Option<Stamp> {
    let mut parts = text.trim().split('-').map(str::parse::<u32>);
    let (month, day, year) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && year >= 1990;
    (valid && parts.next().is_none()).then(|| date(i64::from(year), month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `Open` button sends a name, and each name maps to one `ms-settings:` page.
    #[test]
    fn each_windows_settings_page_is_a_fixed_settings_address() {
        let page: WindowsSettingsPage = serde_json::from_str("\"gaming_captures\"").unwrap();
        assert_eq!(page.address(), "ms-settings:gaming-gamedvr");
        assert!(serde_json::from_str::<WindowsSettingsPage>("\"ms-settings:privacy\"").is_err());
    }

    /// Facts with nothing to report but the PC state: a recorder that runs, a current driver,
    /// enough disk space and the Balanced plan.
    fn quiet() -> Facts {
        Facts {
            processes: vec!["explorer.exe".into(), "fn8.exe".into()],
            game_bar_background: None,
            obs_replay_buffer: false,
            save_key: "F8".into(),
            save_key_taken: Some(false),
            game: None,
            disk: Some(DiskFacts {
                folder: PathBuf::from(r"C:\Users\Sam\Videos\fn8"),
                free_bytes: 200_000_000_000,
            }),
            gpus: vec![GpuFacts {
                driver_date: Some(date(2026, 11, 20)),
                ..sample_facts().gpus[0].clone()
            }],
            ..sample_facts()
        }
    }

    /// The `(id, level)` of each finding of `facts` that is not in [`quiet`].
    fn new_findings(facts: &Facts) -> Vec<(String, FindingLevel)> {
        let base: Vec<String> = findings(&quiet()).into_iter().map(|f| f.id).collect();
        findings(facts)
            .into_iter()
            .filter(|f| !base.contains(&f.id) || f.level != FindingLevel::Info)
            .map(|f| (f.id, f.level))
            .collect()
    }

    fn one(facts: &Facts, id: &str) -> PcFinding {
        let list: Vec<PcFinding> = findings(facts).into_iter().filter(|f| f.id == id).collect();
        assert_eq!(list.len(), 1, "{id}: {list:?}");
        list.into_iter().next().unwrap()
    }

    #[test]
    fn quiet_facts_give_only_the_pc_state_as_info() {
        let list = findings(&quiet());
        let ids: Vec<&str> = list.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "no_game",
                "encoder",
                "driver_age",
                "disk_space",
                "power_plan"
            ]
        );
        assert!(list.iter().all(|f| f.level == FindingLevel::Info));
    }

    #[test]
    fn each_program_of_the_owner_list_gives_its_finding_and_none_when_absent() {
        use FindingGroup::{AntiCheat, Overlays, Recorders};
        use FindingLevel::{Info, MayAffect};
        let rows: [(&str, &str, FindingGroup, FindingLevel); 18] = [
            (
                "nvsphelper64.exe",
                "nvidia_instant_replay",
                Recorders,
                MayAffect,
            ),
            (
                "NVIDIA Share.exe",
                "nvidia_instant_replay",
                Recorders,
                MayAffect,
            ),
            ("Medal.exe", "medal", Recorders, MayAffect),
            ("MedalEncoder.exe", "medal", Recorders, MayAffect),
            ("Outplayed.exe", "outplayed", Recorders, MayAffect),
            ("Overwolf.exe", "overwolf", Recorders, Info),
            ("obs64.exe", "obs", Recorders, Info),
            ("steam.exe", "steam_recording", Recorders, Info),
            ("Discord.exe", "discord_overlay", Overlays, Info),
            ("RTSS.exe", "rivatuner", Overlays, MayAffect),
            ("MSIAfterburner.exe", "afterburner", Overlays, Info),
            ("SteelSeriesSonar.exe", "sonar", Overlays, Info),
            ("voicemeeterpro.exe", "voicemeeter", Overlays, Info),
            ("vgc.exe", "vanguard", AntiCheat, Info),
            ("FACEITService.exe", "faceit", AntiCheat, Info),
            ("EasyAntiCheat_EOS.exe", "easyanticheat", AntiCheat, Info),
            ("BEService.exe", "battleye", AntiCheat, Info),
            ("BEService_x64.exe", "battleye", AntiCheat, Info),
        ];
        for (exe, id, group, level) in rows {
            let mut facts = quiet();
            facts.processes.push(exe.into());
            let finding = one(&facts, id);
            assert_eq!((finding.group, finding.level), (group, level), "{exe}");
            // The finding names what it saw.
            assert!(finding.detail.contains(exe), "{exe}: {}", finding.detail);
            assert!(!finding.detail.contains("{exe}"), "{}", finding.detail);
            assert_eq!(new_findings(&facts).len(), 1, "{exe}");
        }
        // A similar name is not the program.
        let mut facts = quiet();
        facts.processes.extend(
            [
                "medal-helper.exe",
                "obs-browser-page.exe",
                "steamwebhelper.exe",
            ]
            .map(String::from),
        );
        assert!(
            new_findings(&facts).is_empty(),
            "{:?}",
            new_findings(&facts)
        );
    }

    #[test]
    fn obs_with_a_replay_buffer_and_game_bar_background_recording_may_affect() {
        let mut facts = quiet();
        facts.obs_replay_buffer = true;
        // OBS does not run: the profile alone is no finding.
        assert!(new_findings(&facts).is_empty());
        facts.processes.push("obs64.exe".into());
        let obs = one(&facts, "obs");
        assert_eq!(obs.level, FindingLevel::MayAffect);
        assert!(obs.detail.contains("RecRB=true"), "{}", obs.detail);

        let mut facts = quiet();
        facts.game_bar_background = Some(0);
        assert!(new_findings(&facts).is_empty());
        facts.game_bar_background = Some(1);
        let bar = one(&facts, "xbox_game_bar");
        assert_eq!(bar.level, FindingLevel::MayAffect);
        assert!(bar.detail.contains("HistoricalCaptureEnabled = 1"));
    }

    #[test]
    fn a_taken_save_key_and_an_elevated_game_are_found() {
        let mut facts = quiet();
        facts.save_key = "F9".into();
        facts.save_key_taken = Some(true);
        let taken = one(&facts, "save_key_taken");
        assert_eq!(
            (taken.level, taken.name.as_str()),
            (FindingLevel::MayAffect, "F9")
        );
        assert!(taken.detail.contains("RegisterHotKey refused F9"));
        facts.save_key_taken = None;
        assert!(new_findings(&facts).is_empty());

        let game = GameFacts {
            name: "Counter-Strike 2".into(),
            exe: "cs2.exe".into(),
            elevated: Some(true),
            exclusive_fullscreen: None,
            compat_layers: None,
        };
        let mut facts = quiet();
        facts.game = Some(game.clone());
        let elevated = one(&facts, "game_elevated");
        assert_eq!(elevated.level, FindingLevel::Blocks);
        assert!(elevated.detail.contains("cs2.exe"), "{}", elevated.detail);
        assert_eq!(
            findings(&facts)[0].id,
            "game_elevated",
            "blocks comes first"
        );
        // fn8 also runs as administrator, or its rights are unknown: no finding.
        for fn8 in [Some(true), None] {
            facts.fn8_elevated = fn8;
            assert!(new_findings(&facts).is_empty(), "{fn8:?}");
        }
        // A game that refuses the query is unknown, not a finding.
        let mut facts = quiet();
        facts.game = Some(GameFacts {
            elevated: None,
            ..game.clone()
        });
        assert!(new_findings(&facts).is_empty());
        // Unless its compatibility flags start it as administrator.
        facts.game.as_mut().unwrap().compat_layers = Some("~ RUNASADMIN".into());
        let flagged = one(&facts, "game_elevated");
        assert!(flagged.detail.contains("RUNASADMIN"), "{}", flagged.detail);
        // A game that runs as a normal user: no finding.
        facts.game = Some(GameFacts {
            elevated: Some(false),
            ..game
        });
        assert!(new_findings(&facts).is_empty());
        // No game: the info that the game checks did not run.
        assert_eq!(one(&quiet(), "no_game").level, FindingLevel::Info);
    }

    #[test]
    fn exclusive_fullscreen_and_its_compatibility_flag_are_found() {
        let game = GameFacts {
            name: "Overwatch 2".into(),
            exe: "Overwatch.exe".into(),
            elevated: Some(false),
            exclusive_fullscreen: Some(true),
            compat_layers: None,
        };
        let mut facts = quiet();
        facts.game = Some(game.clone());
        assert_eq!(
            new_findings(&facts),
            [("exclusive_fullscreen".to_owned(), FindingLevel::MayAffect)]
        );
        for unknown in [Some(false), None] {
            facts.game.as_mut().unwrap().exclusive_fullscreen = unknown;
            assert!(new_findings(&facts).is_empty());
        }
        facts.game.as_mut().unwrap().compat_layers =
            Some("~ disabledxmaximizedwindowedmode HIGHDPIAWARE".into());
        let flag = one(&facts, "fullscreen_optimizations_off");
        assert!(flag.detail.contains("Overwatch.exe"), "{}", flag.detail);
        facts.game.as_mut().unwrap().compat_layers = Some("~ HIGHDPIAWARE".into());
        assert!(new_findings(&facts).is_empty());
    }

    #[test]
    fn the_recorder_encoder_and_driver_age_are_found() {
        let mut facts = quiet();
        facts.recorder_runs = Some(false);
        let recorder = one(&facts, "recorder");
        assert_eq!(recorder.level, FindingLevel::Blocks);
        facts.recorder_runs = None;
        assert!(new_findings(&facts).is_empty());

        // The encoder: the info names the card and the line of the recorder.
        let encoder = one(&quiet(), "encoder");
        assert_eq!(
            encoder.detail,
            "NVENC H.264 and AV1 on NVIDIA GeForce RTX 4070. The recorder uses h264_nvenc 1600x900 60 fps 4.94 Mbps."
        );
        // Only an Intel card, or no card: blocks.
        let mut facts = quiet();
        facts.gpus = vec![GpuFacts {
            name: "Intel UHD Graphics 770".into(),
            vendor_id: 0x8086,
            driver_version: None,
            driver_date: None,
        }];
        let none = one(&facts, "encoder");
        assert_eq!(none.level, FindingLevel::Blocks);
        assert!(none.detail.contains("Intel UHD Graphics 770"));
        facts.gpus.clear();
        assert_eq!(one(&facts, "encoder").level, FindingLevel::Blocks);
        // An AMD card with no AV1.
        let mut facts = quiet();
        facts.gpus[0].name = "AMD Radeon RX 6600".into();
        facts.gpus[0].vendor_id = AMD;
        assert!(
            one(&facts, "encoder")
                .detail
                .starts_with("AMF H.264 on AMD Radeon RX 6600.")
        );

        // The driver age: 366 days may affect, 365 days is info.
        let mut facts = quiet();
        let now = facts.now_unix_s;
        facts.gpus[0].driver_date = Some(Stamp::from_unix(now - 366 * 86_400, 0));
        let old = one(&facts, "driver_age");
        assert_eq!(old.level, FindingLevel::MayAffect);
        assert!(
            old.detail.contains("32.0.15.6094") && old.detail.contains("366 days"),
            "{}",
            old.detail
        );
        facts.gpus[0].driver_date = Some(Stamp::from_unix(now - 365 * 86_400, 0));
        assert_eq!(one(&facts, "driver_age").level, FindingLevel::Info);
        facts.gpus[0].driver_date = None;
        assert_eq!(one(&facts, "driver_age").level, FindingLevel::Info);
    }

    #[test]
    fn the_disk_space_limits_are_exact() {
        let level = |free_bytes: u64| {
            let mut facts = quiet();
            facts.disk.as_mut().unwrap().free_bytes = free_bytes;
            one(&facts, "disk_space")
        };
        assert_eq!(level(DISK_BLOCKS_BYTES - 1).level, FindingLevel::Blocks);
        assert_eq!(level(DISK_BLOCKS_BYTES).level, FindingLevel::MayAffect);
        assert_eq!(level(DISK_LOW_BYTES - 1).level, FindingLevel::MayAffect);
        assert_eq!(level(DISK_LOW_BYTES).level, FindingLevel::Info);
        let low = level(3_200_000_000);
        assert!(
            low.detail.starts_with(
                r"3.2 GB free on the disk of the clip folder (C:\Users\Sam\Videos\fn8)."
            ),
            "{}",
            low.detail
        );
        let mut facts = quiet();
        facts.disk = None;
        assert!(findings(&facts).iter().all(|f| f.id != "disk_space"));
    }

    #[test]
    fn the_power_plan_battery_and_energy_saver_are_found() {
        let mut facts = quiet();
        facts.power.scheme = Some(POWER_SAVER.into());
        assert_eq!(
            new_findings(&facts),
            [("power_plan".to_owned(), FindingLevel::MayAffect)]
        );
        facts.power.scheme = Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into());
        assert_eq!(
            one(&facts, "power_plan").detail,
            "The power plan is High performance."
        );
        facts.power.scheme = Some("00000000-1111-2222-3333-444444444444".into());
        assert!(
            one(&facts, "power_plan")
                .detail
                .contains("a custom plan (00000000-1111")
        );
        facts.power.scheme = None;
        assert!(findings(&facts).iter().all(|f| f.id != "power_plan"));

        let mut facts = quiet();
        facts.power.on_battery = true;
        facts.power.energy_saver = true;
        assert_eq!(
            new_findings(&facts),
            [
                ("battery".to_owned(), FindingLevel::MayAffect),
                ("energy_saver".to_owned(), FindingLevel::MayAffect)
            ]
        );
    }

    #[test]
    fn the_findings_are_sorted_by_level_and_the_samples_have_each_level_and_group() {
        let check = sample_pc_check();
        let levels: Vec<FindingLevel> = check.findings.iter().map(|f| f.level).collect();
        let mut sorted = levels.clone();
        sorted.sort();
        assert_eq!(levels, sorted);
        for level in [
            FindingLevel::Blocks,
            FindingLevel::MayAffect,
            FindingLevel::Info,
        ] {
            assert!(levels.contains(&level), "{level:?}");
        }
        for group in [
            FindingGroup::Recorders,
            FindingGroup::Hotkey,
            FindingGroup::Overlays,
            FindingGroup::PcState,
            FindingGroup::AntiCheat,
        ] {
            assert!(check.findings.iter().any(|f| f.group == group), "{group:?}");
        }
        // The JSON keys and words of the window. The order of the keys of a `Value` depends
        // on a feature of `serde_json` that another crate of the workspace can turn on
        // (`preserve_order`, with GPUI), so the test sorts them.
        let json = serde_json::to_value(&check.findings[0]).unwrap();
        let mut keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["detail", "fix", "group", "id", "level", "name"]);
        assert_eq!(json["level"], "blocks");
        assert_eq!(
            serde_json::to_value(FindingLevel::MayAffect).unwrap(),
            "may_affect"
        );
        assert_eq!(
            serde_json::to_value(FindingGroup::AntiCheat).unwrap(),
            "anti_cheat"
        );
    }

    #[test]
    fn the_summary_lists_the_findings_most_severe_first_with_the_fix() {
        let mut check = sample_pc_check();
        // Out of order on purpose: the summary sorts again.
        check.findings.reverse();
        let lines = summary_lines(Some(&check), &|s| Stamp::from_unix(s, 60));
        assert!(lines[0].starts_with("Run at 21:30, "), "{lines:?}");
        assert!(lines[1].starts_with("- [blocks] "), "{lines:?}");
        assert!(lines.last().unwrap().starts_with("- [info] "), "{lines:?}");
        let first_info = lines
            .iter()
            .position(|l| l.starts_with("- [info]"))
            .unwrap();
        let last_may = lines
            .iter()
            .rposition(|l| l.starts_with("- [may affect]"))
            .unwrap();
        assert!(last_may < first_info, "{lines:?}");
        assert!(
            lines
                .iter()
                .any(|l| l.contains("Medal runs (Medal.exe)") && l.contains(" Fix: Close Medal"))
        );
        let empty = PcCheck {
            at_ms: 0,
            findings: Vec::new(),
        };
        assert_eq!(
            summary_lines(Some(&empty), &|s| Stamp::from_unix(s, 0))[1],
            "- Nothing found."
        );
        assert_eq!(
            summary_lines(None, &|s| Stamp::from_unix(s, 0)),
            ["- The check did not run."]
        );
    }

    #[test]
    fn a_game_start_is_a_new_game_in_the_status() {
        let checks = PcChecks::default();
        let status = |game: Option<&str>| Status {
            game: game.map(str::to_owned),
            ..Status::default()
        };
        assert!(!checks.new_game(None));
        assert!(!checks.new_game(Some(&status(None))));
        assert!(checks.new_game(Some(&status(Some("VALORANT")))));
        assert!(!checks.new_game(Some(&status(Some("VALORANT")))));
        assert!(checks.new_game(Some(&status(Some("Overwatch 2")))));
        // The recorder stops, then the same game starts again.
        assert!(!checks.new_game(None));
        assert!(checks.new_game(Some(&status(Some("Overwatch 2")))));
    }

    #[test]
    fn a_driver_date_of_the_registry_parses() {
        assert_eq!(parse_driver_date("9-10-2024"), Some(date(2024, 9, 10)));
        assert_eq!(parse_driver_date("11-14-2024 "), Some(date(2024, 11, 14)));
        for bad in ["", "2024-09-10", "13-1-2024", "1-1", "1-1-2024-1", "a-b-c"] {
            assert_eq!(parse_driver_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn pc_check_background_thread_runs_below_normal_priority() {
        use std::sync::mpsc;
        use windows::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL;

        let (tx, rx) = mpsc::channel();
        let handle = spawn_pc_check_thread(move || {
            tx.send(crate::system::current_thread_priority()).unwrap();
        })
        .unwrap();
        let priority = rx.recv().unwrap();
        handle.join().unwrap();
        assert_eq!(
            priority, THREAD_PRIORITY_BELOW_NORMAL.0,
            "fn8-ui-pc-check priority was {priority}"
        );
    }
}
