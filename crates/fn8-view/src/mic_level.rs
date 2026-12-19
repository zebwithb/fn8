//! The row `Mic level` and microphone device selection of Settings > Audio
//! (`design/v2/spec.md` section 25, WP-U15, WP-MD5, WP-A5; `ui/src/lib/mic_level.ts`).

use fn8_ui::{InputDevice, MicHealth};

/// Number of level cells in the bar: 30 cells of 2 dB, from -60 dB to 0 dB (section 25.5).
pub const MIC_CELLS: usize = 30;
/// Decibels represented by one cell.
pub const MIC_STEP_DB: i32 = 2;
/// Lowest level of the bar in dBFS.
pub const MIC_FLOOR_DB: i32 = -60;
/// Number of top cells (above -6 dB) hatched while unlit: near the limit.
pub const MIC_HOT: usize = 3;
/// Maximum fall of the bar per 100 ms update in dB (section 25.7 rule 3).
pub const MIC_FALL_DB: i32 = 4;
/// Number of updates (2 s) that the peak mark holds before dropping to the bar.
pub const MIC_HOLD: u32 = 20;
/// Interval in milliseconds at which Settings > Audio renews `watch_mic(true)`.
pub const MIC_ASK_MS: u64 = 5_000;

/// Tooltip of the `Microphone` switch (way 2, section 25.3).
pub const TIP_MICROPHONE: &str =
    "Adds the microphone, which fn8 opens while the buffer is on or while this page is open.";
/// Tooltip of `Mic level` while the bar moves (section 25.6).
pub const TIP_MIC_LIVE: &str =
    "The sound of this microphone, also with the buffer off, while this page is open.";
/// Tooltip of `Mic level` when the peak mark is in the top cell (`Loud`).
pub const TIP_MIC_LOUD: &str =
    "The voice is near the limit and can distort, so lower the gain of the microphone.";
/// Tooltip of `Mic level` while push-to-talk holds the microphone (WP-MD5).
pub const TIP_MIC_HELD: &str =
    "Push to talk is set, so clips get the microphone only while its key is held.";
/// Tooltip of `Mic device` when the selected microphone is connected (or default).
pub const TIP_MIC_DEVICE: &str = "The microphone that fn8 adds to each clip.";
/// Tooltip of `Mic device` when the saved microphone is unplugged.
pub const TIP_MIC_DEVICE_MISSING: &str =
    "This microphone is not connected, so fn8 records the default device.";

/// Status mark shown for non-live mic states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MicMark {
    /// Warning mark (`Muted`).
    Warning,
    /// Waiting mark (`Reconnecting`).
    Wait,
    /// Failure mark (`Cannot open`).
    Fail,
}

/// The state of the `Mic level` row (section 25.6, WP-MD5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MicState {
    /// Open stream and active bar.
    Live,
    /// Only silence for 10 s.
    Muted,
    /// Opening or reopening after a stop.
    Reconnecting,
    /// Failed to open; retrying every 2 s.
    Failed,
    /// Push-to-talk is configured and its key is up.
    Held,
    /// `Microphone` setting is off.
    Off,
}

/// Static text, mark and tooltip for a [`MicState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicStateMeta {
    /// Display word (`""` for [`MicState::Live`]).
    pub word: &'static str,
    /// Optional status mark.
    pub mark: Option<MicMark>,
    /// Tooltip text.
    pub tip: &'static str,
}

/// Metadata for `state` (section 25.6).
pub const fn mic_state_meta(state: MicState) -> MicStateMeta {
    match state {
        MicState::Live => MicStateMeta {
            word: "",
            mark: None,
            tip: TIP_MIC_LIVE,
        },
        MicState::Muted => MicStateMeta {
            word: "Muted",
            mark: Some(MicMark::Warning),
            tip: "The microphone sends only silence for 10 s, so check its mute button and the microphone access of Windows.",
        },
        MicState::Reconnecting => MicStateMeta {
            word: "Reconnecting",
            mark: Some(MicMark::Wait),
            tip: "The microphone stopped, so fn8 opens it again, and clips have no voice until then.",
        },
        MicState::Failed => MicStateMeta {
            word: "Cannot open",
            mark: Some(MicMark::Fail),
            tip: "fn8 cannot open a microphone and tries again every 2 s, so check the cable and Mic device.",
        },
        MicState::Held => MicStateMeta {
            word: "Held",
            mark: None,
            tip: TIP_MIC_HELD,
        },
        MicState::Off => MicStateMeta {
            word: "Off",
            mark: None,
            tip: "Microphone is off, so clips have no voice.",
        },
    }
}

/// Compute the [`MicState`] of the row.
///
/// `Microphone` off always gives [`MicState::Off`]. An open stream gives [`MicState::Held`] while
/// push-to-talk is set and its key is up (`held`); stream faults (`Muted`, `Reconnecting`,
/// `Failed`) take precedence over `Held`. `None` health (no reading yet) is `Reconnecting`.
pub const fn mic_state(microphone: bool, health: Option<MicHealth>, held: bool) -> MicState {
    if !microphone {
        return MicState::Off;
    }
    match health {
        Some(MicHealth::Open) => {
            if held {
                MicState::Held
            } else {
                MicState::Live
            }
        }
        Some(MicHealth::Muted) => MicState::Muted,
        Some(MicHealth::Failed) => MicState::Failed,
        Some(MicHealth::Reopening) | None => MicState::Reconnecting,
    }
}

/// Count of lit cells for `db`: cell `k` (`1..=30`) is lit above `-60 + 2 * (k - 1)` dB.
pub fn cells_lit(db: i32) -> usize {
    if db <= MIC_FLOOR_DB {
        return 0;
    }
    let lit = (db - MIC_FLOOR_DB + MIC_STEP_DB - 1) / MIC_STEP_DB;
    (lit as usize).min(MIC_CELLS)
}

/// Bar level and peak-hold mark in dB after one 100 ms update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicFrame {
    /// Current bar level in dB.
    pub shown: i32,
    /// Peak-hold mark in dB (highest level of the last 2 s, never below `shown`).
    pub peak: i32,
}

/// Ballistics of the mic level bar (section 25.7): rises immediately, falls at most 4 dB per
/// update; the peak mark captures each higher value, holds for 20 updates, then drops to the bar.
#[derive(Clone, Debug)]
pub struct MicBallistics {
    shown: i32,
    peak: i32,
    age: u32,
}

impl Default for MicBallistics {
    fn default() -> Self {
        Self::new()
    }
}

impl MicBallistics {
    /// Create a meter starting at [`MIC_FLOOR_DB`].
    pub const fn new() -> Self {
        Self {
            shown: MIC_FLOOR_DB,
            peak: MIC_FLOOR_DB,
            age: 0,
        }
    }

    /// Feed one 100 ms peak reading in dB and return the resulting [`MicFrame`].
    pub fn push(&mut self, value: i32) -> MicFrame {
        self.shown = value.max(self.shown - MIC_FALL_DB).max(MIC_FLOOR_DB);
        if value >= self.peak {
            self.peak = value;
            self.age = 0;
        } else {
            self.age += 1;
            if self.age >= MIC_HOLD {
                self.peak = self.shown;
                self.age = 0;
            }
        }
        MicFrame {
            shown: self.shown,
            peak: self.peak.max(self.shown),
        }
    }

    /// Reset the bar and peak mark back to [`MIC_FLOOR_DB`].
    pub fn reset(&mut self) -> MicFrame {
        self.shown = MIC_FLOOR_DB;
        self.peak = MIC_FLOOR_DB;
        self.age = 0;
        MicFrame {
            shown: self.shown,
            peak: self.peak,
        }
    }
}

/// Complete view data for the `Mic level` row (sections 25.5, 25.6 and 25.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicView {
    /// Current row state.
    pub state: MicState,
    /// Number of lit cells from the left (`0..=30`).
    pub lit: usize,
    /// 1-based cell index of the peak mark (`1..=30`), or `0` for none.
    pub peak_cell: usize,
    /// Numeric readout such as `"-9 dB"`, or `None` when not live.
    pub readout: Option<String>,
    /// True when the peak mark is in the top cell (`Loud` inverse cell).
    pub loud: bool,
    /// Numeric value for accessibility (`aria-valuenow`), `-60` when not live.
    pub value_now: i32,
    /// Spoken value for accessibility (`"-9 dB"`, `"-1 dB, loud"`, or the state word).
    pub value_text: String,
    /// State display word (`""` when live).
    pub word: &'static str,
    /// Optional status mark.
    pub mark: Option<MicMark>,
    /// Tooltip text.
    pub tip: &'static str,
}

/// Compute the view of the `Mic level` row from `state` and `frame`.
pub fn mic_view(state: MicState, frame: MicFrame) -> MicView {
    let meta = mic_state_meta(state);
    if state != MicState::Live {
        return MicView {
            state,
            lit: 0,
            peak_cell: 0,
            readout: None,
            loud: false,
            value_now: MIC_FLOOR_DB,
            value_text: meta.word.to_owned(),
            word: meta.word,
            mark: meta.mark,
            tip: meta.tip,
        };
    }
    let lit = cells_lit(frame.shown);
    let peak_cell = cells_lit(frame.peak);
    let loud = peak_cell == MIC_CELLS;
    let readout = format!("{} dB", frame.peak);
    let value_text = if loud {
        format!("{readout}, loud")
    } else {
        readout.clone()
    };
    MicView {
        state,
        lit,
        peak_cell,
        readout: Some(readout),
        loud,
        value_now: frame.peak,
        value_text,
        word: meta.word,
        mark: meta.mark,
        tip: if loud { TIP_MIC_LOUD } else { meta.tip },
    }
}

/// One entry in the `Mic device` select dropdown (Settings > Audio, WP-A5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicDeviceOption {
    /// Endpoint ID (`None` selects the Windows default input device).
    pub value: Option<String>,
    /// Display label in the dropdown.
    pub label: String,
}

/// True when a specific microphone is saved in config and is absent from the active device list.
pub fn mic_device_missing(saved_mic: Option<&str>, devices: Option<&[InputDevice]>) -> bool {
    let (Some(saved), Some(list)) = (saved_mic, devices) else {
        return false;
    };
    !list.iter().any(|device| device.id == saved)
}

/// Build the dropdown options for `Mic device` in Settings > Audio.
pub fn mic_device_options(
    saved_mic: Option<&str>,
    devices: Option<&[InputDevice]>,
) -> Vec<MicDeviceOption> {
    let list = devices.unwrap_or(&[]);
    let missing = mic_device_missing(saved_mic, devices);
    let fallback = list.iter().find(|device| device.is_default);
    let mut options = Vec::with_capacity(list.len() + 2);
    options.push(MicDeviceOption {
        value: None,
        label: match fallback {
            Some(device) => format!("Default · {}", device.name),
            None => "Default".to_owned(),
        },
    });
    for device in list {
        options.push(MicDeviceOption {
            value: Some(device.id.clone()),
            label: device.name.clone(),
        });
    }
    if let Some(saved) = saved_mic
        && !list.iter().any(|device| device.id == saved)
    {
        options.push(MicDeviceOption {
            value: Some(saved.to_owned()),
            label: if missing { "Missing" } else { "…" }.to_owned(),
        });
    }
    options
}

/// Tooltip for the `Mic device` row depending on whether the saved device is missing.
pub fn mic_device_tip(saved_mic: Option<&str>, devices: Option<&[InputDevice]>) -> &'static str {
    if mic_device_missing(saved_mic, devices) {
        TIP_MIC_DEVICE_MISSING
    } else {
        TIP_MIC_DEVICE
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use fn8_ui::{Backend, MockBackend};

    use super::*;

    fn run(peaks: &[i32]) -> Vec<(i32, i32)> {
        let mut bar = MicBallistics::new();
        peaks
            .iter()
            .map(|&value| {
                let frame = bar.push(value);
                (frame.shown, frame.peak)
            })
            .collect()
    }

    #[test]
    fn cell_k_is_lit_above_minus_60_plus_2_times_k_minus_1_db() {
        assert_eq!(cells_lit(-60), 0);
        assert_eq!(cells_lit(-61), 0);
        assert_eq!(cells_lit(-59), 1);
        assert_eq!(cells_lit(-58), 1);
        assert_eq!(cells_lit(-57), 2);
        assert_eq!(cells_lit(-14), 23);
        assert_eq!(cells_lit(-6), 27);
        assert_eq!(cells_lit(-2), 29);
        assert_eq!(cells_lit(-1), 30);
        assert_eq!(cells_lit(0), MIC_CELLS);
    }

    #[test]
    fn one_word_then_silence_matches_design_v2_ballistics() {
        let mut peaks = vec![-57, -20, -9, -12, -15];
        peaks.extend(std::iter::repeat_n(-57, 25));
        let frames = run(&peaks);
        assert_eq!(frames[0], (-57, -57));
        assert_eq!(frames[1], (-20, -20));
        assert_eq!(frames[2], (-9, -9));
        assert_eq!(frames[3], (-12, -9));
        assert_eq!(frames[5], (-19, -9));
        assert_eq!(frames[8], (-31, -9));
        assert_eq!(frames[12], (-47, -9));
        assert_eq!(frames[22], (-57, -57));
    }

    #[test]
    fn the_bar_rises_at_once_and_falls_at_most_4_db_in_1_update() {
        let frames = run(&[-10, -60, -60, -60]);
        let shown: Vec<i32> = frames.into_iter().map(|(s, _)| s).collect();
        assert_eq!(shown, [-10, -14, -18, -22]);
    }

    #[test]
    fn the_peak_mark_holds_20_updates_then_goes_to_the_bar_not_lower() {
        let mut peaks = vec![-5];
        peaks.extend(std::iter::repeat_n(-30, MIC_HOLD as usize));
        let frames = run(&peaks);
        assert_eq!(frames[MIC_HOLD as usize - 1].1, -5);
        assert_eq!(frames[MIC_HOLD as usize], (-30, -30));
        assert_eq!(run(&[-30, -20])[1], (-20, -20));
    }

    #[test]
    fn reset_starts_again_at_minus_60_db() {
        let mut bar = MicBallistics::new();
        bar.push(-3);
        assert_eq!(
            bar.reset(),
            MicFrame {
                shown: MIC_FLOOR_DB,
                peak: MIC_FLOOR_DB,
            }
        );
        assert_eq!(
            bar.push(-50),
            MicFrame {
                shown: -50,
                peak: -50,
            }
        );
    }

    #[test]
    fn microphone_off_is_off_and_stream_health_gives_the_rest() {
        assert_eq!(
            mic_state(false, Some(MicHealth::Open), false),
            MicState::Off
        );
        assert_eq!(mic_state(true, None, false), MicState::Reconnecting);
        assert_eq!(
            mic_state(true, Some(MicHealth::Reopening), false),
            MicState::Reconnecting
        );
        assert_eq!(
            mic_state(true, Some(MicHealth::Failed), false),
            MicState::Failed
        );
        assert_eq!(
            mic_state(true, Some(MicHealth::Muted), false),
            MicState::Muted
        );
        assert_eq!(
            mic_state(true, Some(MicHealth::Open), false),
            MicState::Live
        );
    }

    #[test]
    fn push_to_talk_held_shows_when_open_while_faults_and_off_win_over_it() {
        assert_eq!(mic_state(true, Some(MicHealth::Open), true), MicState::Held);
        assert_eq!(
            mic_state(true, Some(MicHealth::Muted), true),
            MicState::Muted
        );
        assert_eq!(
            mic_state(true, Some(MicHealth::Failed), true),
            MicState::Failed
        );
        assert_eq!(
            mic_state(true, Some(MicHealth::Reopening), true),
            MicState::Reconnecting
        );
        assert_eq!(mic_state(true, None, true), MicState::Reconnecting);
        assert_eq!(mic_state(false, Some(MicHealth::Open), true), MicState::Off);
        assert_eq!(
            mic_state(true, Some(MicHealth::Open), false),
            MicState::Live
        );
        let held = mic_view(
            MicState::Held,
            MicFrame {
                shown: -14,
                peak: -9,
            },
        );
        assert_eq!(held.lit, 0);
        assert_eq!(held.readout, None);
        assert_eq!(held.value_text, "Held");
        assert_eq!(held.word, "Held");
        assert_eq!(held.mark, None);
        assert_eq!(held.tip, TIP_MIC_HELD);
    }

    #[test]
    fn live_view_reports_lit_cells_peak_readout_and_meter_value() {
        let view = mic_view(
            MicState::Live,
            MicFrame {
                shown: -14,
                peak: -9,
            },
        );
        assert_eq!(
            view,
            MicView {
                state: MicState::Live,
                lit: 23,
                peak_cell: 26,
                readout: Some("-9 dB".into()),
                loud: false,
                value_now: -9,
                value_text: "-9 dB".into(),
                word: "",
                mark: None,
                tip: TIP_MIC_LIVE,
            }
        );
    }

    #[test]
    fn loud_shows_exactly_while_the_peak_mark_is_in_the_top_cell() {
        let loud = mic_view(
            MicState::Live,
            MicFrame {
                shown: -3,
                peak: -1,
            },
        );
        assert!(loud.loud);
        assert_eq!(loud.value_text, "-1 dB, loud");
        assert_eq!(loud.tip, TIP_MIC_LOUD);
        assert_eq!(loud.peak_cell, 30);

        let below = mic_view(
            MicState::Live,
            MicFrame {
                shown: -3,
                peak: -2,
            },
        );
        assert!(!below.loud);
        assert_eq!(below.value_text, "-2 dB");
        assert_eq!(below.tip, TIP_MIC_LIVE);
    }

    #[test]
    fn silence_before_muted_reads_minus_60_db_with_no_lit_cell_and_no_peak_mark() {
        let view = mic_view(
            MicState::Live,
            MicFrame {
                shown: -60,
                peak: -60,
            },
        );
        assert_eq!(view.lit, 0);
        assert_eq!(view.peak_cell, 0);
        assert_eq!(view.readout.as_deref(), Some("-60 dB"));
        assert_eq!(view.value_now, -60);
        assert_eq!(view.value_text, "-60 dB");
    }

    #[test]
    fn each_non_live_state_has_no_cells_no_readout_no_loud_value_minus_60_and_its_word() {
        let cases = [
            (MicState::Muted, "Muted", Some(MicMark::Warning)),
            (MicState::Reconnecting, "Reconnecting", Some(MicMark::Wait)),
            (MicState::Failed, "Cannot open", Some(MicMark::Fail)),
            (MicState::Held, "Held", None),
            (MicState::Off, "Off", None),
        ];
        for (state, word, mark) in cases {
            let view = mic_view(
                state,
                MicFrame {
                    shown: -3,
                    peak: -1,
                },
            );
            assert_eq!(view.lit, 0);
            assert_eq!(view.peak_cell, 0);
            assert_eq!(view.readout, None);
            assert!(!view.loud);
            assert_eq!(view.value_now, -60);
            assert_eq!(view.value_text, word);
            assert_eq!(view.word, word);
            assert_eq!(view.mark, mark);
        }
    }

    // ---- input_devices.test.ts (WP-A5) ----

    #[test]
    fn input_device_serializes_with_exact_wire_keys() {
        let devices = MockBackend::new().list_input_devices().unwrap();
        for device in &devices {
            let value = serde_json::to_value(device).unwrap();
            let obj = value.as_object().unwrap();
            let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(keys, ["id", "is_default", "name"]);
            assert!(obj["id"].is_string());
            assert!(obj["name"].is_string());
            assert!(obj["is_default"].is_boolean());
        }
    }

    #[test]
    fn mock_lists_3_input_devices_one_default_and_one_long_sonar_name() {
        let devices = MockBackend::new().list_input_devices().unwrap();
        assert_eq!(devices.len(), 3);
        assert_eq!(devices.iter().filter(|d| d.is_default).count(), 1);
        assert!(
            devices
                .iter()
                .any(|d| d.name.starts_with("Sonar - ") && d.name.split(' ').count() > 6)
        );
        let ids: HashSet<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn saved_unplugged_device_is_flagged_missing_and_shown_in_options() {
        let backend = MockBackend::new();
        let devices = backend.list_input_devices().unwrap();
        assert_eq!(backend.read_config().unwrap().audio.microphone_device, None);

        let unplugged = "{0.0.1.00000000}.{fn8-unplugged-mic}";
        assert!(!devices.iter().any(|d| d.id == unplugged));
        assert!(mic_device_missing(Some(unplugged), Some(&devices)));
        assert!(!mic_device_missing(None, Some(&devices)));
        assert!(!mic_device_missing(Some(unplugged), None));
        assert_eq!(
            mic_device_tip(Some(unplugged), Some(&devices)),
            TIP_MIC_DEVICE_MISSING
        );
        assert_eq!(mic_device_tip(None, Some(&devices)), TIP_MIC_DEVICE);

        let options = mic_device_options(Some(unplugged), Some(&devices));
        assert_eq!(options[0].value, None);
        assert!(options[0].label.starts_with("Default · "));
        assert_eq!(
            options.last().unwrap(),
            &MicDeviceOption {
                value: Some(unplugged.into()),
                label: "Missing".into(),
            }
        );

        let loading = mic_device_options(Some(unplugged), None);
        assert_eq!(loading[0].label, "Default");
        assert_eq!(loading[1].label, "…");
    }
}
