//! The rows of the shared kit controls in the gallery (WP-GP0K fills this file): the hatch,
//! the bars (the disk bar, the cap meter, the progress bar), the keycap, the number field, the
//! findings of the PC check, the update bar, the lost bar and the name of a speaker. Each group
//! is (id, name, live controls, state rows); the gallery draws it as each other group.
//!
//! The live controls keep their value and react: the number fields take digits, the speaker
//! names take text and voices, `Step` moves the progress bar, `Change` makes the keycap listen,
//! `Install` starts a download that a timer of the gallery fakes (it runs only while the fake
//! download runs), and each other button shows a snackbar with its name. The live state is a
//! set of views for each window, kept in a global, so it outlives a change of the screen.
//! Nothing reaches the PC.

use std::collections::HashMap;
use std::time::Duration;

use fn8_subtitles::VoiceInfo;
use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{HighlightsStatus, LostDetection, LostReason};
use fn8_types::ipc::{DiskState, DiskStatus, Status};
use fn8_ui::{FindingGroup, FindingLevel, PcFinding, UpdateInfo};
use fn8_view::disk::{DiskBarView, disk_bar};
use fn8_view::highlights::lost_bar;
use fn8_view::update_check::DownloadState;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderOnce, SharedString, Styled as _, Subscription,
    Task, Window, WindowId, div, prelude::FluentBuilder as _, px, relative,
};

use crate::icons::IconName;
use crate::kit::bars::{CapMeter, DiskBar, ProgressBar};
use crate::kit::findings::Findings;
use crate::kit::hatch::Hatch;
use crate::kit::keycap::{Keycap, KeycapState};
use crate::kit::lost_bar::LostBar;
use crate::kit::number::{NumberField, NumberSpec};
use crate::kit::speaker_name::{SpeakerCell, SpeakerName, SpeakerNameEvent};
use crate::kit::update_bar::UpdateBar;
use crate::kit::{Button, StyleExt as _, data};
use crate::model::{Snack, UpdateState};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// A group of the gallery: its id, its name, its live controls and its state rows.
pub(super) type Group = (&'static str, &'static str, Vec<AnyElement>, Vec<AnyElement>);

/// The width of the info bars and the list of the findings in the gallery.
const BAR_WIDTH: f32 = 560.0;
/// The size of the fake download of `Install`.
const DOWNLOAD_BYTES: u64 = 31_800_000;
/// The steps of the fake download, 1 each [`DOWNLOAD_TICK`].
const DOWNLOAD_STEPS: u64 = 10;
/// The time of 1 step of the fake download.
const DOWNLOAD_TICK: Duration = Duration::from_millis(150);

/// The groups of the shared kit controls.
pub(super) fn groups(cx: &App) -> Vec<Group> {
    vec![
        ("k-hatch", "Hatch", hatch_live(cx), hatch_states(cx)),
        (
            "k-bars",
            "Bars",
            vec![Live::Bars.into_any_element()],
            bars_states(),
        ),
        (
            "k-keycap",
            "Keycap",
            vec![Live::Keycap.into_any_element()],
            keycap_states(),
        ),
        (
            "k-number",
            "Number field",
            vec![Live::Number.into_any_element()],
            vec![Live::NumberOff.into_any_element()],
        ),
        ("k-findings", "Findings", findings_live(), findings_states()),
        (
            "k-update",
            "Update bar",
            vec![Live::Update.into_any_element()],
            update_states(),
        ),
        ("k-lost", "Lost bar", lost_live(), Vec::new()),
        (
            "k-speaker",
            "Speaker name",
            vec![Live::Speaker.into_any_element()],
            speaker_states(),
        ),
    ]
}

/// A callback that shows a snackbar with `name` in the app of the window (none in a test
/// view with no app).
fn snack(name: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) + 'static {
    let name = name.into();
    move |window, cx| {
        if let Some(Some(app)) = window.root::<AppView>() {
            let model = app.read(cx).model().clone();
            let name = name.clone();
            model.update(cx, |model, cx| {
                model.show_snack(Snack::new(Some(IconName::Check), name), cx);
            });
        }
    }
}

/// A box of `width` px for a control that takes the width of its parent.
fn wide(width: f32, child: impl IntoElement) -> AnyElement {
    div().w(px(width)).child(child).into_any_element()
}

// ---------- The hatch ----------

fn hatch_live(cx: &App) -> Vec<AnyElement> {
    let c = theme(cx).colors;
    // The size meter over its limit: the fill to the limit, then the hatch.
    let meter = div()
        .relative()
        .w(px(240.0))
        .h(px(12.0))
        .border(px(size::LINE))
        .border_color(c.stroke_control)
        .bg(c.sunken)
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(relative(0.75))
                .bg(c.text),
        )
        .child(
            Hatch::new()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(relative(0.25)),
        );
    // The whole-second range of Save copy (`.ghost`).
    let ghost = div()
        .w(px(160.0))
        .h(px(5.0))
        .border_x(px(size::LINE))
        .border_color(c.text)
        .child(Hatch::new().clear().size_full());
    // The last 3 cells of the mic meter while they are not lit.
    let cells = div()
        .flex()
        .gap(px(2.0))
        .p(px(2.0))
        .border(px(size::LINE))
        .border_color(c.stroke_control)
        .children((0..3).map(|_| Hatch::new().clear().w(px(6.0)).h(px(14.0))));
    vec![
        meter.into_any_element(),
        ghost.into_any_element(),
        cells.into_any_element(),
    ]
}

fn hatch_states(cx: &App) -> Vec<AnyElement> {
    let c = theme(cx).colors;
    vec![
        Hatch::new().w(px(48.0)).h(px(24.0)).into_any_element(),
        Hatch::new()
            .line(c.text_secondary)
            .w(px(48.0))
            .h(px(24.0))
            .into_any_element(),
    ]
}

// ---------- The bars ----------

/// The bar of the view logic for a drive in `state` with `free_bytes` free.
fn disk(state: DiskState, free_bytes: u64) -> DiskBarView {
    let status = Status {
        disk: DiskStatus { state, free_bytes },
        ..Status::default()
    };
    disk_bar(Some(&status)).expect("a drive that is low or full has a bar")
}

/// The live bars: the value of the progress bar.
struct BarsLive {
    progress: f64,
}

impl Render for BarsLive {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(size::SPACE_3))
            .child(wide(
                BAR_WIDTH,
                DiskBar::new(
                    "k-disk",
                    disk(DiskState::Low, 3_200_000_000),
                    snack("Storage"),
                ),
            ))
            .child(wide(
                size::SIDEBAR_WIDTH,
                CapMeter::new("k-cap", 3_000_000_000, 10_000_000_000),
            ))
            .child(ProgressBar::new("k-progress", "Export progress", self.progress).w(px(160.0)))
            .child(Button::new("k-step", "Step").on_click(move |_, _, cx| {
                this.update(cx, |bars, cx| {
                    bars.progress = if bars.progress >= 100.0 {
                        0.0
                    } else {
                        bars.progress + 25.0
                    };
                    cx.notify();
                });
            }))
    }
}

fn bars_states() -> Vec<AnyElement> {
    vec![
        wide(
            BAR_WIDTH,
            DiskBar::new(
                "k-disk-full",
                disk(DiskState::Full, 400_000_000),
                snack("Storage"),
            ),
        ),
        ProgressBar::new("k-progress-0", "Export progress", 0.0)
            .w(px(160.0))
            .into_any_element(),
        ProgressBar::new("k-progress-62", "Export progress", 62.0)
            .w(px(160.0))
            .into_any_element(),
        ProgressBar::new("k-progress-100", "Export progress", 100.0)
            .w(px(160.0))
            .into_any_element(),
        wide(
            size::SIDEBAR_WIDTH,
            CapMeter::new("k-cap-over", 12_400_000_000, 10_000_000_000),
        ),
    ]
}

// ---------- The keycap ----------

/// The live keycap: `Change` makes it listen, `Cancel` or Esc ends it.
struct KeycapLive {
    listening: bool,
}

impl Render for KeycapLive {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let listening = self.listening;
        let this = cx.entity();
        div()
            .id("k-keycap-live")
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if this.listening && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.listening = false;
                    cx.notify();
                }
            }))
            .child(Keycap::new("k-keycap", "F8").state(if listening {
                KeycapState::Listening
            } else {
                KeycapState::Rest
            }))
            .child(
                // 1 ID for both words: the button keeps the focus.
                Button::new("k-change", if listening { "Cancel" } else { "Change" })
                    .when(listening, |button| button.hint("Esc"))
                    .on_click(move |_, _, cx| {
                        this.update(cx, |keycap, cx| {
                            keycap.listening = !keycap.listening;
                            cx.notify();
                        });
                    }),
            )
    }
}

fn keycap_states() -> Vec<AnyElement> {
    vec![
        Keycap::new("k-key-off", "Off").dim(true).into_any_element(),
        Keycap::new("k-key-listen", "Ctrl+")
            .state(KeycapState::Listening)
            .into_any_element(),
        Keycap::new("k-key-pressed", "F8")
            .state(KeycapState::Pressed)
            .into_any_element(),
        Keycap::new("k-hero", "F8").hero().into_any_element(),
        Keycap::new("k-hero-listen", "F8")
            .hero()
            .state(KeycapState::Listening)
            .into_any_element(),
        Keycap::new("k-hero-pressed", "F8")
            .hero()
            .state(KeycapState::Pressed)
            .into_any_element(),
    ]
}

// ---------- The number field ----------

/// The live number fields of `Settings.svelte` and `Editor.svelte`.
struct NumberLive {
    fields: Vec<Entity<NumberField>>,
}

impl NumberLive {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let specs = [
            (
                NumberSpec::new("Limit in MB", "MB")
                    .range(1.0, Some(50.0))
                    .fallback(25.0),
                20.0,
            ),
            (
                NumberSpec::new("Bitrate in Mbps", "Mbps")
                    .range(1.0, Some(200.0))
                    .fallback(20.0),
                20.0,
            ),
            (
                NumberSpec::new("Floor in bits per pixel", "bpp")
                    .range(0.005, Some(0.2))
                    .step(0.005, 3)
                    .fallback(0.035)
                    .wide(),
                0.035,
            ),
            (NumberSpec::new("Cap in GB", "GB").fallback(50.0), 50.0),
        ];
        Self {
            fields: specs
                .into_iter()
                .map(|(spec, value)| cx.new(|cx| NumberField::new(spec, value, window, cx)))
                .collect(),
        }
    }
}

impl Render for NumberLive {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(size::SPACE_4))
            .children(self.fields.iter().cloned())
    }
}

// ---------- The findings ----------

fn finding(
    id: &str,
    level: FindingLevel,
    name: &str,
    detail: &str,
    fix: Option<&str>,
) -> PcFinding {
    PcFinding {
        id: id.into(),
        group: FindingGroup::PcState,
        level,
        name: name.into(),
        detail: detail.into(),
        fix: fix.map(str::to_owned),
    }
}

/// Invented findings of each level, in no order (the list sorts them).
fn findings() -> Vec<PcFinding> {
    vec![
        finding(
            "overlay",
            FindingLevel::Info,
            "Discord overlay",
            "The overlay is on",
            None,
        ),
        finding(
            "xbox_game_bar",
            FindingLevel::MayAffect,
            "Xbox Game Bar",
            "Background capture is on and costs FPS",
            Some("Turn off the background capture of Game Bar."),
        ),
        finding(
            "save_key_taken",
            FindingLevel::Blocks,
            "Medal",
            "Medal uses F8 as its clip key",
            Some("Change the key of fn8 or of Medal."),
        ),
        finding(
            "driver_age",
            FindingLevel::MayAffect,
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            "The driver is 14 months old",
            Some("Install the newest driver."),
        ),
    ]
}

fn findings_live() -> Vec<AnyElement> {
    vec![wide(
        BAR_WIDTH + 80.0,
        Findings::new("k-findings-live", &findings()).on_action(|action, window, cx| {
            snack(action.label())(window, cx);
        }),
    )]
}

fn findings_states() -> Vec<AnyElement> {
    vec![wide(
        BAR_WIDTH,
        Findings::new("k-findings-first-run", &findings()[1..3])
            .no_buttons()
            .sub(),
    )]
}

// ---------- The update bar ----------

fn update_found() -> UpdateInfo {
    UpdateInfo {
        version: "0.1.418".into(),
        sha: "9b1c2d3".into(),
        built_at: "2026-12-05T14:03:22Z".into(),
        notes: vec![
            "Merge WP-UP1: install folder, one shortcut, in-app update".into(),
            "Merge WP-D5: F8 app icon".into(),
            "Merge WP-A5: choose the microphone (input device)".into(),
            "Merge WP-Q2: measurement, 1080p60 inside 20 MB".into(),
            "Merge WP-X1: export engine and editor cuts".into(),
            "Merge WP-U2F: whole playhead drag, removable split".into(),
        ],
        package: None,
    }
}

fn update_state(download: Option<DownloadState>) -> UpdateState {
    UpdateState {
        found: Some(update_found()),
        download,
        ..UpdateState::default()
    }
}

/// The live update bar: `Install` starts a fake download, `Cancel` stops it.
struct UpdateLive {
    state: UpdateState,
    installing: bool,
    download: Option<Task<()>>,
}

impl UpdateLive {
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.installing {
            return;
        }
        self.installing = true;
        self.state.download = Some(DownloadState {
            done_bytes: 0,
            total_bytes: DOWNLOAD_BYTES,
        });
        self.download = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(DOWNLOAD_TICK).await;
                let done = this.update_in(cx, |this, window, cx| this.step(window, cx));
                if done.unwrap_or(true) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// 1 step of the fake download; `true` at its end.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(download) = self.state.download.as_mut() else {
            return true;
        };
        download.done_bytes =
            (download.done_bytes + DOWNLOAD_BYTES / DOWNLOAD_STEPS).min(download.total_bytes);
        let done = download.done_bytes >= download.total_bytes;
        if done {
            self.state.download = None;
            self.installing = false;
            snack("Install")(window, cx);
        }
        cx.notify();
        done
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.download = None;
        self.state.download = None;
        self.installing = false;
        cx.notify();
    }
}

impl Render for UpdateLive {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let install = cx.entity();
        let cancel = cx.entity();
        wide(
            BAR_WIDTH,
            UpdateBar::new(
                "k-update-live",
                &self.state,
                move |window, cx| install.update(cx, |this, cx| this.install(window, cx)),
                move |_, cx| cancel.update(cx, |this, cx| this.cancel(cx)),
            )
            .installing(self.installing),
        )
    }
}

fn update_states() -> Vec<AnyElement> {
    vec![
        wide(
            BAR_WIDTH,
            UpdateBar::new(
                "k-update-downloading",
                &update_state(Some(DownloadState {
                    done_bytes: 12_400_000,
                    total_bytes: DOWNLOAD_BYTES,
                })),
                snack("Install"),
                snack("Cancel"),
            ),
        ),
        wide(
            BAR_WIDTH,
            UpdateBar::new(
                "k-update-installing",
                &update_state(None),
                snack("Install"),
                snack("Cancel"),
            )
            .installing(true),
        ),
    ]
}

// ---------- The lost bar ----------

fn lost_live() -> Vec<AnyElement> {
    let status = HighlightsStatus {
        lost: Some(LostDetection {
            game: "Valorant".into(),
            // 21:44 UTC.
            since_ms: 78_240_000,
            reason: LostReason::BlackBars,
        }),
        ..HighlightsStatus::default()
    };
    let config = HighlightsConfig {
        enabled: true,
        ..HighlightsConfig::default()
    };
    let view = lost_bar(Some(&status), Some(&config), 0).expect("a lost detection has a bar");
    vec![wide(
        BAR_WIDTH,
        LostBar::new("k-lost-live", view, |_, window, cx| {
            snack("Turn off")(window, cx);
        }),
    )]
}

// ---------- The speaker name ----------

fn voice(id: &str, name: &str, own: bool) -> VoiceInfo {
    VoiceInfo {
        id: id.into(),
        name: name.into(),
        color: "#FFFFFF".into(),
        own,
        clips: 4,
        last_unix_ms: 0,
    }
}

/// The width of the name in the panel of the subtitles in the gallery.
const PANEL_NAME_WIDTH: f32 = 240.0;

/// The live speaker names: a click makes a name current, the typing renames, a voice of the
/// list gives its name. Speaker 3 is hidden on the video (a lane), speaker 4 is the name of
/// the panel of the subtitles (large).
struct SpeakerLive {
    names: Vec<Entity<SpeakerName>>,
    _subscriptions: Vec<Subscription>,
}

impl SpeakerLive {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let voices = vec![
            voice("own", "Sam", true),
            voice("v-mira", "Mira", false),
            voice("v-max", "Max", false),
            voice("v-mo", "Mo", false),
        ];
        let rows = [
            (1, "Sam", false, false),
            (2, "Speaker 2", false, false),
            (3, "Mo", true, false),
            (4, "Kai", false, true),
        ];
        let names: Vec<_> = rows
            .into_iter()
            .map(|(number, label, hidden, large)| {
                let voices = voices.clone();
                cx.new(|cx| {
                    let mut name = SpeakerName::new(number, label, window, cx);
                    name.set_voices(voices, Vec::new(), cx);
                    name.set_hidden(hidden, cx);
                    name.set_large(large, cx);
                    name
                })
            })
            .collect();
        let subscriptions = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let number = index as u32 + 1;
                let voices = voices.clone();
                cx.subscribe(name, move |this, name, event: &SpeakerNameEvent, cx| {
                    match event {
                        SpeakerNameEvent::Select => {
                            for (other, entity) in this.names.iter().enumerate() {
                                entity.update(cx, |n, cx| n.set_current(other == index, cx));
                            }
                        }
                        SpeakerNameEvent::End(Some(text)) => {
                            let trimmed = text.trim();
                            let label = if trimmed.is_empty() {
                                format!("Speaker {number}")
                            } else {
                                trimmed.to_owned()
                            };
                            name.update(cx, |n, cx| n.set_label(label, cx));
                        }
                        SpeakerNameEvent::Take(id) => {
                            if let Some(voice) = voices.iter().find(|v| &v.id == id) {
                                let label = voice.name.clone();
                                name.update(cx, |n, cx| n.set_label(label, cx));
                            }
                        }
                        SpeakerNameEvent::Start | SpeakerNameEvent::End(None) => {}
                    }
                    cx.notify();
                })
            })
            .collect();
        Self {
            names,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for SpeakerLive {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = |name: &Entity<SpeakerName>| name.read(cx).number() == 4;
        let rows: Vec<_> = self
            .names
            .iter()
            .map(|name| {
                let width = if panel(name) {
                    PANEL_NAME_WIDTH
                } else {
                    size::LANE_HEAD_WIDTH
                };
                div().w(px(width)).child(name.clone())
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(size::SPACE_2))
            .children(rows)
    }
}

fn speaker_states() -> Vec<AnyElement> {
    vec![
        SpeakerCell::new("k-cell", 3).into_any_element(),
        SpeakerCell::new("k-cell-unsure", 3)
            .unsure(true)
            .into_any_element(),
        SpeakerCell::new("k-cell-hidden", 3)
            .hidden(true)
            .into_any_element(),
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .type_style(font::CAPTION)
            .child(SpeakerCell::new("k-cell-item", 4))
            .child(data("k-cell-name", "Speaker 4"))
            .into_any_element(),
    ]
}

// ---------- The live views of each window ----------

/// The live views of the shared groups in 1 window.
#[derive(Clone)]
struct Views {
    bars: Entity<BarsLive>,
    keycap: Entity<KeycapLive>,
    number: Entity<NumberLive>,
    number_off: Entity<NumberField>,
    update: Entity<UpdateLive>,
    speaker: Entity<SpeakerLive>,
}

/// The live views of each window: they keep their values while another screen shows.
#[derive(Default)]
struct Lives(HashMap<WindowId, Views>);

impl Global for Lives {}

/// The views of the window, made the first time that the gallery draws in it.
fn views(window: &mut Window, cx: &mut App) -> Views {
    let id = window.window_handle().window_id();
    if let Some(views) = cx.try_global::<Lives>().and_then(|lives| lives.0.get(&id)) {
        return views.clone();
    }
    let views = Views {
        bars: cx.new(|_| BarsLive { progress: 25.0 }),
        keycap: cx.new(|_| KeycapLive { listening: false }),
        number: cx.new(|cx| NumberLive::new(window, cx)),
        number_off: cx.new(|cx| {
            let mut field = NumberField::new(
                NumberSpec::new("Cap in GB", "GB").fallback(50.0),
                50.0,
                window,
                cx,
            );
            field.set_disabled(true, window, cx);
            field
        }),
        update: cx.new(|_| UpdateLive {
            state: update_state(None),
            installing: false,
            download: None,
        }),
        speaker: cx.new(|cx| SpeakerLive::new(window, cx)),
    };
    cx.default_global::<Lives>().0.insert(id, views.clone());
    views
}

/// A live group: its view of the window.
#[derive(Clone, Copy, IntoElement)]
enum Live {
    Bars,
    Keycap,
    Number,
    NumberOff,
    Update,
    Speaker,
}

impl RenderOnce for Live {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let views = views(window, cx);
        match self {
            Live::Bars => views.bars.into_any_element(),
            Live::Keycap => views.keycap.into_any_element(),
            Live::Number => views.number.into_any_element(),
            Live::NumberOff => views.number_off.into_any_element(),
            Live::Update => views.update.into_any_element(),
            Live::Speaker => views.speaker.into_any_element(),
        }
    }
}
