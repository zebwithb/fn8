//! Settings > Audio (`Settings.svelte`, `current === "Audio"`): Source, Discord voice,
//! Microphone, Mic device, the row `Mic level` (`MicLevel.svelte`), Noise filter, Push to talk,
//! Loudness and Balance.
//!
//! The row `Mic level` asks the app for the level of the microphone while the section shows
//! with `Microphone` on: an ask at once and every 5 s while the window is visible (the lease of
//! the app ends 15 s after the last ask), a stop when the window hides, an ask at once when the
//! window is visible again or gets the focus, and a stop when the section hides (another
//! section, the user left Settings) and before the stream opens on a new device or with the
//! noise filter changed (`MicLevel.svelte` lines 69 to 92). The app also closes the stream at
//! once for a hidden or minimized window (`AppModel::set_window_shown`). The row draws again
//! only when its view changes (the lit cells, the peak mark, the state).

use std::time::Duration;

use fn8_types::config::{AudioSource, Config, KeyChord};
use fn8_ui::types::{InputDevice, MicHealth};
use fn8_ui::{AppEvent, UiEvent};
use fn8_view::format::KeyRole;
use fn8_view::mic_level::{
    MIC_ASK_MS, MicBallistics, MicFrame, MicView, TIP_MICROPHONE, mic_device_missing,
    mic_device_options, mic_device_tip, mic_state, mic_view,
};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Task, Window, div, px,
};

use super::save::{TIP_LISTENING, key_info, pick_key, reserved_notice, start_key_test, write_key};
use super::{KeyRowsState, Section, row};
use crate::kit::key_recorder::{KeyRecorder, KeyRecorderEvent};
use crate::kit::level::MicLevel;
use crate::kit::{Button, Mark, MarkKind, Segment, Segmented, Select, Switch};
use crate::model::{AppModel, PartKind};
use crate::shell::AppView;

/// The help of the row Source.
pub const TIP_SOURCE: &str = "Game keeps music players and browsers out of the clip.";
/// The help of the row Discord voice.
pub const TIP_DISCORD: &str = "Adds the voice chat of Discord to each clip.";
/// The help of the row Discord voice while Source is not Game.
pub const TIP_DISCORD_SYSTEM: &str = "System audio already has the voice chat.";
/// The help of the row Noise filter.
pub const TIP_NOISE: &str = "fn8 removes keyboard clicks, fans and room noise from the microphone.";
/// The help of the row Push to talk.
pub const TIP_TALK: &str =
    "Clips get the microphone only while you hold this key, and the game also receives it.";
/// The help of the row Push to talk while Microphone is off.
pub const TIP_TALK_MIC_OFF: &str = "Microphone is off, so clips have no voice.";
/// The help of the row Loudness.
pub const TIP_LOUDNESS: &str = "fn8 sets each saved clip to a common loudness.";
/// The help of the row Loudness while Balance is on.
pub const TIP_LOUDNESS_BALANCE: &str = "Balance already sets the loudness of each clip.";
/// The help of the row Balance.
pub const TIP_BALANCE: &str =
    "fn8 makes the game, the voices and the music about equally loud in each saved clip.";

/// What the stream of the mic meter is for: `Microphone`, the device and the noise filter.
type MicInputs = (bool, Option<String>, bool);

/// The row `Mic level`: the lease of the meter, the ballistics and the view of the bar.
pub struct MicRow {
    model: Entity<AppModel>,
    shown: bool,
    inputs: MicInputs,
    /// Push to talk is set and its key is up.
    held: bool,
    /// The state of the stream of the app; `None` up to the first reading after an ask.
    health: Option<MicHealth>,
    ballistics: MicBallistics,
    frame: MicFrame,
    view: MicView,
    /// True while the row asks the app for the level.
    watching: bool,
    /// The window is visible (`document.visibilityState`): the row asks only then.
    visible: bool,
    /// The asks every 5 s while the row watches.
    lease: Option<Task<()>>,
    /// The last ask: the next one waits for it, so a stop lands before the next start.
    pending: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl MicRow {
    fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&model, |this, _, event: &AppEvent, cx| {
            if let AppEvent::Ui(UiEvent::MicLevel { health, peak_db }) = event {
                this.level(*health, i32::from(*peak_db), cx);
            }
        });
        // `visibilitychange`: a stop when the window hides, an ask at once when it shows.
        let visibility = cx.observe_window_visibility(window, |this, visibility, _, cx| {
            this.set_visible(visibility.is_visible(), cx);
        });
        // `focus` of the window: an ask at once.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.watching && this.visible {
                this.ask(true, cx);
            }
        });
        let mut ballistics = MicBallistics::new();
        let frame = ballistics.reset();
        Self {
            model,
            shown: false,
            inputs: (false, None, false),
            held: false,
            health: None,
            ballistics,
            frame,
            view: mic_view(mic_state(false, None, false), frame),
            watching: false,
            visible: window.is_visible(),
            lease: None,
            pending: None,
            _subscriptions: [events, visibility, activation],
        }
    }

    fn level(&mut self, health: MicHealth, peak_db: i32, cx: &mut Context<Self>) {
        if !self.watching {
            return;
        }
        self.health = Some(health);
        self.frame = if health == MicHealth::Open {
            self.ballistics.push(peak_db)
        } else {
            self.ballistics.reset()
        };
        self.refresh(cx);
    }

    /// The view of the bar again: a notify only when it changed.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let view = mic_view(mic_state(self.inputs.0, self.health, self.held), self.frame);
        if view != self.view {
            self.view = view;
            cx.notify();
        }
    }

    /// The window became visible or hidden: an ask at once, or a stop.
    fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if self.watching {
            self.ask(visible, cx);
        }
    }

    /// The section shows or hides, or the inputs of the stream changed.
    fn set(&mut self, shown: bool, inputs: MicInputs, held: bool, cx: &mut Context<Self>) {
        let restart = shown != self.shown || inputs != self.inputs;
        self.shown = shown;
        self.inputs = inputs;
        self.held = held;
        if restart {
            if self.watching {
                self.ask(false, cx);
                self.watching = false;
                self.lease = None;
            }
            if shown && self.inputs.0 {
                self.health = None;
                self.frame = self.ballistics.reset();
                self.watching = true;
                let visible = self.visible;
                self.ask(visible, cx);
                self.lease = Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(MIC_ASK_MS))
                            .await;
                        let asked = this.update(cx, |this, cx| {
                            if this.visible {
                                this.ask(true, cx);
                            }
                        });
                        if asked.is_err() {
                            break;
                        }
                    }
                }));
            }
        }
        self.refresh(cx);
    }

    /// Ask the app for the level (`on`) or stop it, after the ask before.
    fn ask(&mut self, on: bool, cx: &mut Context<Self>) {
        let before = self.pending.take();
        self.pending = Some(cx.spawn(async move |this, cx| {
            if let Some(before) = before {
                before.await;
            }
            let Ok(task) = this.update(cx, |this, cx| this.model.read(cx).watch_mic(on, cx)) else {
                return;
            };
            if let Err(error) = task.await {
                tracing::warn!("mic meter: {error}");
            }
        }));
    }
}

impl Render for MicRow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        row(
            "mic-level",
            "Mic level",
            self.view.tip,
            MicLevel::new("mic", self.view.clone()),
            cx,
        )
    }
}

/// The section Audio.
pub struct AudioSection {
    model: Entity<AppModel>,
    shown: bool,
    /// The active microphones. `None`: not read yet, or the list failed.
    devices: Option<Vec<InputDevice>>,
    talk: Entity<KeyRecorder>,
    mic: Entity<MicRow>,
    /// The state of the key rows of Settings ([`Section::key_rows`], right after `new`).
    rows: Option<Entity<KeyRowsState>>,
    /// The values of the status that the section draws now.
    shown_status: AudioStatus,
    _subscriptions: Vec<Subscription>,
}

/// The values of the status that the section Audio shows: whether the recorder runs (`Test`)
/// and whether the key of push to talk is up (`Held`). Another change draws nothing.
type AudioStatus = Option<bool>;

fn audio_status(model: &Entity<AppModel>, cx: &App) -> AudioStatus {
    model.read(cx).status(cx).flatten().map(|s| s.mic_held)
}

impl AudioSection {
    /// The recorder and the row `Mic level` follow the config, the status and the section.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return;
        };
        let audio = &config.audio;
        let talk = audio.talk_chord().unwrap_or_default();
        let microphone = audio.microphone;
        self.talk.update(cx, |r, cx| {
            r.set_key(talk, cx);
            r.set_disabled(!microphone, window, cx);
        });
        let mic_held = self
            .model
            .read(cx)
            .status(cx)
            .flatten()
            .is_some_and(|s| s.mic_held);
        let held = audio.push_to_talk_vk != 0 && mic_held;
        let inputs = (
            audio.microphone,
            audio.microphone_device.clone(),
            audio.noise_suppression,
        );
        let shown = self.shown;
        self.mic
            .update(cx, |mic, cx| mic.set(shown, inputs, held, cx));
    }

    fn read_devices(&mut self, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, |app| app.list_input_devices());
        cx.spawn(async move |this, cx| {
            let devices = task.await.ok();
            this.update(cx, |this, cx| {
                if this.devices != devices {
                    this.devices = devices;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn recorder_event(&mut self, event: &KeyRecorderEvent, cx: &mut Context<Self>) {
        let role = KeyRole::Talk;
        let Some(rows) = self.rows.clone() else {
            return;
        };
        match *event {
            // A start clears the notices of each key row (`listen` of `Settings.svelte`).
            KeyRecorderEvent::Listening(true) => {
                rows.update(cx, |rows, cx| rows.clear_notices(cx));
            }
            KeyRecorderEvent::Listening(false) => {}
            KeyRecorderEvent::Picked(chord) => {
                let Some(config) = self.model.read(cx).config(cx).cloned() else {
                    return;
                };
                let notice = pick_key(role, chord, &config);
                let shown = match &notice {
                    Err(notice) | Ok(Some(notice)) => Some(notice.clone()),
                    Ok(None) => None,
                };
                rows.update(cx, |rows, cx| rows.set_notice(role, shown, cx));
                if notice.is_ok() {
                    self.model.update(cx, |m, cx| {
                        m.update_config(|c| write_key(c, role, chord), cx)
                    });
                }
            }
            KeyRecorderEvent::Reserved(name) => {
                rows.update(cx, |rows, cx| {
                    rows.set_notice(role, Some(reserved_notice(name)), cx);
                });
            }
        }
        cx.notify();
    }

    /// `Test` of the row Push to talk: the recorder waits for the key-down of the key. Nothing
    /// while a key test of Save or Audio runs.
    fn test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        if self.model.read(cx).config(cx).is_none() || rows.read(cx).testing().is_some() {
            return;
        }
        self.talk.update(cx, |r, cx| r.listen(false, window, cx));
        start_key_test(
            &self.model,
            &rows,
            KeyRole::Talk,
            Some(self.talk.clone()),
            cx,
        );
        cx.notify();
    }

    fn talk_row(&self, config: &Config, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let audio = &config.audio;
        let talk_on = audio.push_to_talk_vk != 0;
        let microphone = audio.microphone;
        let listening = self.talk.read(cx).is_listening();
        let status = self.model.read(cx).status(cx).flatten().is_some();
        let (testing, notice) = self.rows.as_ref().map_or((false, None), |rows| {
            let rows = rows.read(cx);
            (
                rows.testing().is_some(),
                rows.notice(KeyRole::Talk).cloned(),
            )
        });
        let mut control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(self.talk.clone());
        if !listening {
            if talk_on {
                let rows = self.rows.clone();
                let model = self.model.clone();
                control = control.child(
                    Button::new("talk-off", "Off")
                        .aria("Push to talk off")
                        .disabled(!microphone)
                        .on_click(move |_, _, cx| {
                            if let Some(rows) = &rows {
                                rows.update(cx, |rows, cx| {
                                    rows.set_notice(KeyRole::Talk, None, cx)
                                });
                            }
                            model.update(cx, |m, cx| {
                                m.update_config(
                                    |c| write_key(c, KeyRole::Talk, KeyChord::default()),
                                    cx,
                                )
                            });
                        }),
                );
            }
            let this = cx.entity();
            control = control.child(
                Button::new("talk-test", "Test")
                    .aria("Test push to talk")
                    .disabled(!talk_on || !microphone || testing || !status)
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| this.test(window, cx));
                    }),
            );
        }
        let tip = if listening {
            TIP_LISTENING
        } else if microphone {
            TIP_TALK
        } else {
            TIP_TALK_MIC_OFF
        };
        let this = cx.entity();
        let info = key_info(KeyRole::Talk, notice.as_ref(), None, move |window, cx| {
            this.update(cx, |this, cx| this.test(window, cx));
        });
        let mut rows = vec![row("push-to-talk", "Push to talk", tip, control, cx)];
        rows.extend(info);
        rows
    }
}

impl Section for AudioSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = model.read(cx).config(cx).cloned().unwrap_or_default();
        let talk = cx.new(|cx| {
            KeyRecorder::new(
                "talk-key",
                Some("push to talk"),
                config.audio.talk_chord().unwrap_or_default(),
                window,
                cx,
            )
        });
        let mic = cx.new(|cx| MicRow::new(model.clone(), window, cx));
        let subscriptions = vec![
            // A kept section that does not show follows nothing: `shown(true)` reads again.
            AppModel::observe_in(&model, PartKind::Config, window, cx, |this, window, cx| {
                if !this.shown {
                    return;
                }
                this.sync(window, cx);
                cx.notify();
            }),
            AppModel::observe_in(&model, PartKind::Status, window, cx, |this, window, cx| {
                if !this.shown {
                    return;
                }
                let now = audio_status(&this.model, cx);
                if now == this.shown_status {
                    return;
                }
                this.shown_status = now;
                this.sync(window, cx);
                cx.notify();
            }),
            cx.subscribe(&talk, |this, _, event, cx| this.recorder_event(event, cx)),
        ];
        let shown_status = audio_status(&model, cx);
        let mut section = Self {
            model,
            shown: false,
            devices: None,
            talk,
            mic,
            rows: None,
            shown_status,
            _subscriptions: subscriptions,
        };
        section.sync(window, cx);
        section
    }

    fn key_rows(&mut self, rows: Entity<KeyRowsState>, cx: &mut Context<Self>) {
        self._subscriptions
            .push(cx.observe(&rows, |_, _, cx| cx.notify()));
        self.rows = Some(rows);
    }

    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        if shown {
            self.shown_status = audio_status(&self.model, cx);
            self.read_devices(cx);
            cx.notify();
        } else {
            self.talk.update(cx, |r, cx| r.listen(false, window, cx));
        }
        self.sync(window, cx);
    }
}

impl Render for AudioSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let audio = &config.audio;
        let mut rows: Vec<AnyElement> = Vec::with_capacity(10);

        let model = self.model.clone();
        rows.push(row(
            "audio-source",
            "Source",
            TIP_SOURCE,
            Segmented::new(
                "audio-source",
                "Source",
                vec![
                    Segment::new(AudioSource::GameOnly, "Game"),
                    Segment::new(AudioSource::System, "System"),
                    Segment::new(AudioSource::Off, "Off"),
                ],
                Some(audio.source),
            )
            .on_change(move |source, _, cx| {
                let source = *source;
                model.update(cx, |m, cx| m.update_config(|c| c.audio.source = source, cx));
            }),
            cx,
        ));

        let game = audio.source == AudioSource::GameOnly;
        let model = self.model.clone();
        rows.push(row(
            "discord-voice",
            "Discord voice",
            if game {
                TIP_DISCORD
            } else {
                TIP_DISCORD_SYSTEM
            },
            Switch::new("discord-voice", "Discord voice", audio.discord_voice)
                .disabled(!game)
                .on_change(move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| {
                        m.update_config(|c| c.audio.discord_voice = on, cx)
                    });
                }),
            cx,
        ));

        let model = self.model.clone();
        rows.push(row(
            "microphone",
            "Microphone",
            TIP_MICROPHONE,
            Switch::new("microphone", "Microphone", audio.microphone).on_change(
                move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| m.update_config(|c| c.audio.microphone = on, cx));
                },
            ),
            cx,
        ));

        let saved = audio.microphone_device.as_deref();
        let devices = self.devices.as_deref();
        let missing = mic_device_missing(saved, devices);
        let options = mic_device_options(saved, devices)
            .into_iter()
            .map(|option| (option.value, SharedString::from(option.label)))
            .collect();
        let model = self.model.clone();
        let select = Select::new(
            "mic-device",
            "Mic device",
            options,
            audio.microphone_device.clone(),
        )
        .disabled(!audio.microphone)
        .on_change(move |device: &Option<String>, _, cx| {
            let device = device.clone();
            model.update(cx, |m, cx| {
                m.update_config(|c| c.audio.microphone_device = device, cx)
            });
        });
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(missing.then(|| Mark::new("mic-device-mark", MarkKind::Warning)))
            .child(select);
        rows.push(row(
            "mic-device",
            "Mic device",
            mic_device_tip(saved, devices),
            control,
            cx,
        ));

        rows.push(self.mic.clone().into_any_element());

        let model = self.model.clone();
        rows.push(row(
            "noise-filter",
            "Noise filter",
            TIP_NOISE,
            Switch::new("noise-filter", "Noise filter", audio.noise_suppression)
                .disabled(!audio.microphone)
                .on_change(move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| {
                        m.update_config(|c| c.audio.noise_suppression = on, cx)
                    });
                }),
            cx,
        ));

        rows.extend(self.talk_row(&config, cx));

        let audio_off = audio.source == AudioSource::Off && !audio.microphone;
        let model = self.model.clone();
        rows.push(row(
            "loudness",
            "Loudness",
            if audio.balance {
                TIP_LOUDNESS_BALANCE
            } else {
                TIP_LOUDNESS
            },
            Switch::new("loudness", "Loudness", audio.normalize)
                .disabled(audio_off || audio.balance)
                .on_change(move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| m.update_config(|c| c.audio.normalize = on, cx));
                }),
            cx,
        ));

        let model = self.model.clone();
        rows.push(row(
            "balance",
            "Balance",
            TIP_BALANCE,
            Switch::new("balance", "Balance", audio.balance)
                .disabled(audio_off)
                .on_change(move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| m.update_config(|c| c.audio.balance = on, cx));
                }),
            cx,
        ));
        section.children(rows)
    }
}
