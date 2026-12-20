//! The first run (`FirstRun.svelte`, `design/v2/spec.md` section 8 and section 21.5): 3 steps
//! (`Encoder`, `Limit`, `Key`) on 1 screen. The top bar shows `fn8` and `Setup` only, and the
//! status bar shows `Setup` and `{step}/3` with no Queue and no Keys button.

use fn8_types::budget::{DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES};
use fn8_types::config::KeyChord;
use fn8_types::events::RecorderState;
use fn8_ui::{AppResult, FindingLevel, HotkeyTestResult, TestKey};
use fn8_view::format::clip_length;
use fn8_view::pc_check::{
    FIRST_RUN_LIMIT, FirstRunState, LEVELS, TIP_FIRST_RUN, TITLE_RUN, first_run_line,
};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Toggled, Window, actions, div, prelude::FluentBuilder as _,
    px,
};

use crate::icons::IconName;
use crate::kit::findings::Findings;
use crate::kit::keycap::{Keycap, KeycapState};
use crate::kit::{
    Button, ButtonKind, Help, Icon, IconButton, InfoBar, Look, Mark, MarkKind, Slider,
    StyleExt as _, data, focus_ring, key, text, use_focus,
};
use crate::model::{AppModel, PartKind, RealCall};
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_key, screen_root};
use crate::theme::{font, size, theme};

actions!(
    fn8_first_run,
    [
        /// Enter outside a button or control: advance to the next step or finish.
        Advance,
    ]
);

/// The entry of the first run in [`crate::shell::SCREENS`]: no tab, no keys.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<FirstRunView>(ScreenId::Setup, None, None, "Setup", &[]);

/// The names of the 3 setup steps.
pub const STEP_NAMES: [&str; 3] = ["Encoder", "Limit", "Key"];

/// The help tooltip of step 1 (`Encoder`).
pub const TIP_STEP_ENCODER: &str =
    "fn8 records with the encoder of your graphics card, which keeps the FPS cost low.";
/// The help tooltip of step 2 (`Limit`).
pub const TIP_STEP_LIMIT: &str =
    "fn8 makes each clip fit this limit, and you can change it in Settings.";
/// The help tooltip of the failed `Encoder` check row in step 1.
pub const TIP_ENCODER_FAILED: &str =
    "fn8 needs an NVIDIA or AMD graphics card with a video encoder and a current driver.";
/// The help tooltip of the `No key` info bar in step 3.
pub const TIP_NO_KEY: &str = "If the game runs as administrator, fn8 cannot see the key.";

/// Default virtual-key code of the save key (F8) before the config loads.
const DEFAULT_SAVE_VK: u16 = 0x77;
/// Default clip length in seconds before the config loads.
const DEFAULT_CLIP_SECONDS: u32 = 30;

/// One Discord upload limit choice of step 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitChoice {
    /// Size limit in bytes (`1 MB = 1,000,000 bytes`).
    pub bytes: u64,
    /// Short size label, for example `"20 MB"`.
    pub size: &'static str,
    /// Plan name, for example `"Discord free"`.
    pub name: &'static str,
    /// Target format detail, for example `"1600 x 900 · 60 fps"`.
    pub detail: &'static str,
}

/// The 2 Discord upload limit choices of step 2 (`FirstRun.svelte`).
pub const LIMIT_CHOICES: [LimitChoice; 2] = [
    LimitChoice {
        bytes: DISCORD_FREE_LIMIT_BYTES,
        size: "20 MB",
        name: "Discord free",
        detail: "1600 x 900 · 60 fps",
    },
    LimitChoice {
        bytes: DISCORD_NITRO_BASIC_LIMIT_BYTES,
        size: "50 MB",
        name: "Nitro Basic",
        detail: "1920 x 1080 · 60 fps",
    },
];

/// The state of the save-key test on step 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyState {
    /// Waiting for the user to press the save key.
    #[default]
    Waiting,
    /// The recorder confirmed the save key press.
    Received,
    /// The test timed out, failed, or the recorder was not running.
    Missed,
}

/// Map a `test_hotkey` backend result to [`KeyState`].
pub fn key_state_of(result: &AppResult<HotkeyTestResult>) -> KeyState {
    match result {
        Ok(reply) if reply.pressed => KeyState::Received,
        _ => KeyState::Missed,
    }
}

/// The help tooltip of step 3 (`Key`) for `key_name` and clip length `seconds`.
pub fn tip_step_key(key_name: &str, seconds: u32) -> String {
    format!(
        "In a game, {key_name} saves the last {}, so press {key_name} now to test it.",
        clip_length(seconds)
    )
}

/// The first run screen.
pub struct FirstRunView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    next_focus: FocusHandle,
    step: u8,
    checking: bool,
    limit: u64,
    key: KeyState,
    finishing: bool,
    /// Setup is the open screen. The shell keeps this view after the leave, so its observers
    /// live as long as the window: nothing of the view acts while another screen shows.
    shown: bool,
    /// Focus the main button (`Next` / `Finish`) on the next render when not blocked.
    need_focus_next: bool,
    /// Whether the main button was disabled on the previous render.
    was_blocked: bool,
    // CCR 2: tests and GPU pictures hold step 3 in `Waiting` because `MockBackend::test_hotkey`
    // replies immediately with `pressed: true`.
    hold_key_test: bool,
    check_task: Option<Task<()>>,
    key_task: Option<Task<()>>,
    finish_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Screen for FirstRunView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let next_focus = cx.focus_handle();
        let subscriptions = vec![
            AppModel::observe(&model, PartKind::Status, cx, |this: &mut Self, cx| {
                this.on_status_changed(cx);
            }),
            AppModel::observe(&model, PartKind::Config, cx, |this: &mut Self, cx| {
                if this.shown && this.step == 3 {
                    cx.notify();
                }
            }),
            AppModel::observe(&model, PartKind::Pc, cx, |this: &mut Self, cx| {
                if this.shown && this.step == 1 {
                    cx.notify();
                }
            }),
        ];
        let mut view = Self {
            model,
            app,
            focus,
            next_focus,
            step: 1,
            checking: true,
            limit: DISCORD_FREE_LIMIT_BYTES,
            key: KeyState::Waiting,
            finishing: false,
            shown: false,
            need_focus_next: true,
            was_blocked: true,
            hold_key_test: false,
            check_task: None,
            key_task: None,
            finish_task: None,
            _subscriptions: subscriptions,
        };
        view.set_status_data(cx);
        view.check(cx);
        view
    }

    fn open(&mut self, route: &Route, _window: &mut Window, cx: &mut Context<Self>) {
        if let Route::Setup { step } = route {
            let next_step = (*step).clamp(1, 3);
            if next_step != 3 {
                self.key_task = None;
            }
            self.step = next_step;
            self.shown = true;
            // A leave during a check dropped its task: run the check again.
            if self.checking && self.check_task.is_none() {
                self.check(cx);
            }
            self.need_focus_next = true;
            self.set_status_data(cx);
            if self.step == 3 {
                self.maybe_start_key_test(cx);
            }
            cx.notify();
        }
    }

    fn left(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        // The finish task stays: the model must read the config that `complete_first_run`
        // wrote, or the next write of a setting puts the old limit back.
        self.shown = false;
        self.check_task = None;
        self.key_task = None;
    }

    fn bind_keys(cx: &mut App) {
        cx.bind_keys([screen_key("enter", Advance, "Setup")]);
    }
}

impl FirstRunView {
    /// The step of the first run: 1, 2 or 3.
    pub fn step(&self) -> u8 {
        self.step
    }

    /// The selected Discord upload limit in bytes (step 2).
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// The current state of the save-key test (step 3).
    pub fn key_state(&self) -> KeyState {
        self.key
    }

    /// Whether the step 1 recorder/encoder check is in progress.
    pub fn checking(&self) -> bool {
        self.checking
    }

    /// Hold or release the automatic step 3 key test and set the key state directly.
    ///
    /// Used by tests and GPU picture runs because `MockBackend::test_hotkey` always resolves
    /// immediately with `pressed: true` (CCR 2).
    pub fn set_key_state(&mut self, state: KeyState, hold: bool, cx: &mut Context<Self>) {
        // CCR 2: local hook until `MockBackend` supports pending/missed hotkey test results.
        self.hold_key_test = hold;
        self.key_task = None;
        self.key = state;
        cx.notify();
    }

    /// Update the status bar data item to `{step}/3`.
    fn set_status_data(&self, cx: &mut Context<Self>) {
        let label: SharedString = format!("{}/3", self.step).into();
        self.model.update(cx, |model, cx| {
            model.set_screen_data(ScreenId::Setup, Some(label), cx);
        });
    }

    /// Whether `Next` / `Finish` is currently disabled (`blocked` in `FirstRun.svelte`).
    fn is_blocked(&self, cx: &App) -> bool {
        let recorder = self.model.read(cx).status(cx).flatten();
        let encoder_failed = recorder.is_some_and(|s| s.state == RecorderState::Error);
        (self.step == 1 && (self.checking || recorder.is_none() || encoder_failed))
            || (self.step == 3 && self.key == KeyState::Waiting)
    }

    /// The formatted save-key chord name, falling back to `F8` before config loads.
    fn key_name(&self, cx: &App) -> String {
        self.model
            .read(cx)
            .config(cx)
            .map(|c| c.hotkey.save_chord().label())
            .unwrap_or_else(|| KeyChord::new(DEFAULT_SAVE_VK, 0).label())
    }

    /// The clip length in seconds, falling back to 30 before config loads.
    fn clip_seconds(&self, cx: &App) -> u32 {
        self.model
            .read(cx)
            .config(cx)
            .map_or(DEFAULT_CLIP_SECONDS, |c| c.clip.seconds)
    }

    /// Refresh the recorder status on the background executor (`check()` in `FirstRun.svelte`).
    fn check(&mut self, cx: &mut Context<Self>) {
        self.checking = true;
        cx.notify();
        let task = self
            .model
            .update(cx, |model, cx| model.refresh_status_task(cx));
        self.check_task = Some(cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |view, cx| {
                view.checking = false;
                view.check_task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Start the recorder through the real-call gate, then run `check()`.
    fn launch_recorder_and_check(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.model.update(cx, |model, cx| {
            model.real(RealCall::StartRecorder, cx, |app| app.start_recorder())
        }) else {
            return;
        };
        self.checking = true;
        cx.notify();
        self.check_task = Some(cx.spawn(async move |this, cx| {
            let _ = task.await;
            this.update(cx, |view, cx| {
                view.check(cx);
            })
            .ok();
        }));
    }

    /// Run the step 3 save-key test against the backend (`testKey()` in `FirstRun.svelte`).
    fn test_key(&mut self, cx: &mut Context<Self>) {
        self.key = KeyState::Waiting;
        cx.notify();
        let task = self
            .model
            .read(cx)
            .call(cx, |app| app.test_hotkey(TestKey::Save));
        self.key_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |view, cx| {
                view.key = key_state_of(&result);
                view.key_task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Start the step 3 key test once the recorder status is known (`$effect` in `FirstRun.svelte`).
    fn maybe_start_key_test(&mut self, cx: &mut Context<Self>) {
        if self.step != 3
            || self.key != KeyState::Waiting
            || self.key_task.is_some()
            || self.hold_key_test
        {
            return;
        }
        match self.model.read(cx).status(cx) {
            Some(Some(_)) => self.test_key(cx),
            Some(None) => {
                self.key = KeyState::Missed;
                cx.notify();
            }
            None => {}
        }
    }

    /// React to a change of `PartKind::Status`.
    fn on_status_changed(&mut self, cx: &mut Context<Self>) {
        // After the leave, a key test would take the next press of the save key from the user:
        // the recorder would save no clip for it.
        if !self.shown {
            return;
        }
        match self.step {
            1 => cx.notify(),
            3 => self.maybe_start_key_test(cx),
            _ => {}
        }
    }

    /// Navigate to step `to` (1, 2 or 3).
    fn go(&mut self, to: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.finishing {
            return;
        }
        let to = to.clamp(1, 3);
        self.app.update(cx, |app, cx| {
            app.navigate(Route::Setup { step: to }, window, cx)
        });
    }

    /// Persist `chosen` via `complete_first_run`, reload config, and navigate to `next_route`.
    fn finish(
        &mut self,
        chosen: u64,
        next_route: Route,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.finishing {
            return;
        }
        self.finishing = true;
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.complete_first_run(chosen));
        self.finish_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                view.finish_task = None;
                view.finishing = false;
                match result {
                    Ok(_) => {
                        view.model.update(cx, |model, cx| model.reload_config(cx));
                        if view.shown {
                            let route = next_route.clone();
                            view.app
                                .update(cx, |app, cx| app.navigate(route, window, cx));
                        }
                    }
                    Err(error) => {
                        view.model.update(cx, |model, cx| model.fail(&error, cx));
                    }
                }
            })
            .ok();
        }));
    }

    /// Handle the `Advance` action (Enter outside a button or control) or main button click.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_blocked(cx) {
            return;
        }
        if self.step < 3 {
            self.go(self.step + 1, window, cx);
        } else {
            self.finish(self.limit, Route::Library, window, cx);
        }
    }

    /// Draw the 3-step stepper at the top of the screen.
    fn render_stepper(&self, key_name: &str, seconds: u32, cx: &Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let tips = [
            SharedString::from(TIP_STEP_ENCODER),
            SharedString::from(TIP_STEP_LIMIT),
            SharedString::from(tip_step_key(key_name, seconds)),
        ];
        let mut items = Vec::with_capacity(5);
        for (index, name) in STEP_NAMES.iter().enumerate() {
            let number = (index + 1) as u8;
            if index > 0 {
                items.push(
                    div()
                        .w(px(48.0))
                        .h(px(size::LINE))
                        .bg(c.stroke_control)
                        .into_any_element(),
                );
            }
            let done = number < self.step;
            let current = number == self.step;
            let (text_color, mark_border, mark_bg, mark_fg) = if current {
                (c.text, c.inv, Some(c.inv), c.on_inv)
            } else if done {
                (c.text, c.text, None, c.text)
            } else {
                (c.text_tertiary, c.stroke_control, None, c.text_tertiary)
            };
            let mark = div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .border(px(size::LINE))
                .border_color(mark_border)
                .when_some(mark_bg, |el, bg| el.bg(bg))
                .text_color(mark_fg)
                .type_style(font::CAPTION_STRONG)
                .map(|el| {
                    if done {
                        el.child(Icon::new(IconName::Check, mark_fg).size(12.0))
                    } else {
                        el.child(text(
                            SharedString::from(format!("first-run-step-num-{number}")),
                            number.to_string(),
                        ))
                    }
                });
            items.push(
                div()
                    .id(SharedString::from(format!("first-run-step-{number}")))
                    .role(Role::ListItem)
                    .aria_label(*name)
                    .aria_selected(current)
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .text_color(text_color)
                    .when(current, |el| el.font_weight(FontWeight::BOLD))
                    .child(mark)
                    .child(text(
                        SharedString::from(format!("first-run-step-name-{number}")),
                        *name,
                    ))
                    .when(current, |el| {
                        el.child(Help::new(
                            SharedString::from(format!("first-run-step-help-{number}")),
                            *name,
                            tips[index].clone(),
                        ))
                    })
                    .into_any_element(),
            );
        }
        div()
            .id("first-run-stepper")
            .role(Role::List)
            .aria_label("Setup steps")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_3))
            .h(px(64.0))
            .children(items)
            .into_any_element()
    }

    /// Draw step 1 (`Encoder`): Recorder, Encoder, PC check, and findings below PC check.
    fn render_step_1(&self, cx: &Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let model = self.model.read(cx);
        let recorder = model.status(cx).flatten().cloned();
        let encoder_failed = recorder
            .as_ref()
            .is_some_and(|s| s.state == RecorderState::Error);
        let pc_state = model.pc(cx).clone();
        let pc = first_run_line(pc_state.check.as_ref());
        let pc_running = pc.state == FirstRunState::Running || pc_state.running;
        let pc_level = pc
            .shown
            .first()
            .and_then(|first| LEVELS.iter().find(|meta| meta.level == first.level));

        let check_row = |id: &'static str, aria: &'static str, top_border: bool| {
            div()
                .id(id)
                .role(Role::ListItem)
                .aria_label(aria)
                .flex()
                .items_center()
                .gap(px(size::SPACE_3))
                .min_h(px(44.0))
                .px(px(size::SPACE_3))
                .whitespace_nowrap()
                .when(top_border, |el| {
                    el.border_t(px(size::LINE)).border_color(c.stroke)
                })
        };

        let check_data = |id: &'static str, value: String| {
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(c.text_secondary)
                .type_style(font::CAPTION)
                .child(data(id, value))
        };

        // Row 1: Recorder.
        let recorder_mark = if self.checking {
            MarkKind::Wait
        } else if recorder.is_some() {
            MarkKind::Ok
        } else {
            MarkKind::Fail
        };
        let this_start = cx.entity();
        let row_recorder = check_row("check-recorder", "Recorder", false)
            .child(Mark::new("check-recorder-mark", recorder_mark))
            .child(
                div()
                    .type_style(font::BODY_STRONG)
                    .child(text("check-recorder-name", "Recorder")),
            )
            .when(!self.checking && recorder.is_none(), |el| {
                el.child(check_data("check-recorder-data", "Not running".into()))
                    .child(
                        Button::new("first-run-start", "Start").on_click(move |_, _, cx| {
                            this_start.update(cx, |view, cx| view.launch_recorder_and_check(cx));
                        }),
                    )
            });

        // Row 2: Encoder.
        let encoder_mark = if self.checking || recorder.is_none() {
            MarkKind::Wait
        } else if encoder_failed {
            MarkKind::Fail
        } else {
            MarkKind::Ok
        };
        let this_retry = cx.entity();
        let row_encoder = check_row("check-encoder", "Encoder", true)
            .child(Mark::new("check-encoder-mark", encoder_mark))
            .child(
                div()
                    .type_style(font::BODY_STRONG)
                    .child(text("check-encoder-name", "Encoder")),
            )
            .when_some((!self.checking).then_some(recorder).flatten(), |el, rec| {
                let text_data = if encoder_failed {
                    rec.error.unwrap_or_default()
                } else {
                    rec.encoder
                };
                el.child(check_data("check-encoder-data", text_data))
                    .when(encoder_failed, |el| {
                        el.child(
                            Help::new("first-run-encoder-help", "Encoder", TIP_ENCODER_FAILED)
                                .end(),
                        )
                        .child(
                            Button::new("first-run-retry-encoder", "Retry").on_click(
                                move |_, _, cx| {
                                    this_retry.update(cx, |view, cx| view.check(cx));
                                },
                            ),
                        )
                    })
            });

        // Row 3: PC check.
        let pc_mark = if pc_running {
            Mark::new("check-pc-mark", MarkKind::Wait)
        } else if let Some(meta) = pc_level {
            let kind = match meta.level {
                FindingLevel::Blocks => MarkKind::Error,
                FindingLevel::MayAffect => MarkKind::Warning,
                FindingLevel::Info => MarkKind::Info,
            };
            Mark::new("check-pc-mark", kind).label(meta.word)
        } else {
            Mark::new("check-pc-mark", MarkKind::Ok)
        };
        let run_model = self.model.clone();
        let row_pc = check_row("check-pc", "PC check", true)
            .child(pc_mark)
            .child(
                div()
                    .type_style(font::BODY_STRONG)
                    .child(text("check-pc-name", "PC check")),
            )
            .when(!pc.shown.is_empty(), |el| {
                el.child(check_data("check-pc-data", format!("{} found", pc.count)))
                    .child(Help::new("first-run-pc-help", "PC check", TIP_FIRST_RUN).end())
                    .child(
                        Button::new("first-run-pc-run", "Run")
                            .aria("Run PC check")
                            .title(TITLE_RUN)
                            .on_click(move |_, _, cx| {
                                if !run_model.read(cx).pc(cx).running {
                                    run_model.update(cx, |model, cx| model.run_pc_check(cx));
                                }
                            }),
                    )
            });

        // Findings below PC check (at most `FIRST_RUN_LIMIT`, no buttons).
        debug_assert!(pc.shown.len() <= FIRST_RUN_LIMIT);
        let findings = (!pc.shown.is_empty()).then(|| {
            Findings::new("first-run-pc-findings", &pc.shown)
                .no_buttons()
                .sub()
        });

        div()
            .id("first-run-checks")
            .role(Role::List)
            .aria_label("Checks")
            .flex()
            .flex_col()
            .w_full()
            .border(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(row_recorder)
            .child(row_encoder)
            .child(row_pc)
            .children(findings)
            .into_any_element()
    }

    /// Draw step 2 (`Limit`): the 2 Discord upload limit radio choices.
    fn render_step_2(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let current = LIMIT_CHOICES
            .iter()
            .position(|choice| choice.bytes == self.limit)
            .unwrap_or(0);
        let focuses: Vec<FocusHandle> = (0..LIMIT_CHOICES.len())
            .map(|index| {
                use_focus(
                    &SharedString::from(format!("first-run-choice-{index}")).into(),
                    window,
                    cx,
                )
            })
            .collect();
        // Move focus to the selected choice if the other choice had focus before an arrow key.
        if focuses
            .iter()
            .enumerate()
            .any(|(index, focus)| index != current && focus.is_focused(window))
        {
            let target = focuses[current].clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }

        let cards = LIMIT_CHOICES.iter().enumerate().map(|(index, choice)| {
            let selected = index == current;
            let focus = focuses[index].clone();
            let ring = focus_ring(&focus, size::LINE, Look::Rest, window, cx);
            let id_name: SharedString = format!("first-run-choice-{index}").into();
            let this_click = cx.entity();
            let this_key = cx.entity();
            let bytes = choice.bytes;
            let aria: SharedString = format!("{}, {}", choice.size, choice.name).into();
            let radio_mark = div()
                .absolute()
                .top(px(size::SPACE_4))
                .right(px(size::SPACE_4))
                .flex()
                .items_center()
                .justify_center()
                .size(px(14.0))
                .border(px(size::LINE))
                .border_color(if selected { c.text } else { c.stroke_control })
                .bg(c.control)
                .when(selected, |el| el.child(div().size(px(6.0)).bg(c.text)));

            div()
                .id(id_name.clone())
                .debug_selector(move || id_name.to_string())
                .role(Role::RadioButton)
                .aria_label(aria)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .aria_position_in_set(index + 1)
                .aria_size_of_set(LIMIT_CHOICES.len())
                .key_context(crate::kit::CONTROL)
                .track_focus(&focus.clone().tab_stop(selected))
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(size::SPACE_1))
                .p(px(size::SPACE_4))
                .border(px(size::LINE))
                .cursor_pointer()
                .map(|el| {
                    if selected {
                        el.border_color(c.text).bg(c.selected)
                    } else {
                        el.border_color(c.stroke_control)
                            .bg(c.surface)
                            .hover(|s| s.bg(c.surface_hover))
                    }
                })
                .on_click(move |_, window, cx| {
                    window.focus(&focus, cx);
                    this_click.update(cx, |view, cx| {
                        if view.limit != bytes {
                            view.limit = bytes;
                            cx.notify();
                        }
                    });
                })
                .on_key_down(move |event, _, cx| {
                    let next = match key(event) {
                        Some("right" | "down") => (index + 1) % LIMIT_CHOICES.len(),
                        Some("left" | "up") => {
                            (index + LIMIT_CHOICES.len() - 1) % LIMIT_CHOICES.len()
                        }
                        Some("space") => index,
                        _ => return,
                    };
                    cx.stop_propagation();
                    let next_bytes = LIMIT_CHOICES[next].bytes;
                    this_key.update(cx, |view, cx| {
                        if view.limit != next_bytes {
                            view.limit = next_bytes;
                            cx.notify();
                        }
                    });
                })
                // CSS `outline: 1px solid var(--text)` on the selected choice: 1 px outside the
                // border of the card. The insets count from the inner edge of that border.
                .when(selected, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(-2.0 * size::LINE))
                            .left(px(-2.0 * size::LINE))
                            .right(px(-2.0 * size::LINE))
                            .bottom(px(-2.0 * size::LINE))
                            .border(px(size::LINE))
                            .border_color(c.text),
                    )
                })
                .child(radio_mark)
                .child(
                    div()
                        .type_style(font::TITLE)
                        .child(text(format!("choice-size-{index}"), choice.size)),
                )
                .child(text(format!("choice-name-{index}"), choice.name))
                .child(
                    div()
                        .text_color(c.text_secondary)
                        .type_style(font::CAPTION)
                        .child(data(format!("choice-detail-{index}"), choice.detail)),
                )
                .children(ring)
        });

        div()
            .id("first-run-choices")
            .role(Role::RadioGroup)
            .aria_label("Discord upload limit")
            .flex()
            .w_full()
            .gap(px(size::SPACE_3))
            .children(cards)
            .into_any_element()
    }

    /// Draw step 3 (`Key`): hero keycap, status line, and controls for received/missed states.
    fn render_step_3(&self, key_name: &str, cx: &Context<Self>) -> AnyElement {
        let cap_state = if self.key == KeyState::Received {
            KeycapState::Pressed
        } else {
            KeycapState::Listening
        };
        let keycap = Keycap::new("first-run-keycap", key_name.to_owned())
            .hero()
            .state(cap_state);

        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .items_center()
            .gap(px(size::SPACE_4))
            .child(keycap);

        match self.key {
            KeyState::Received => {
                let status = div()
                    .id("first-run-key-status")
                    .role(Role::Status)
                    .aria_label("Received")
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(Mark::new("first-run-key-ok", MarkKind::Ok))
                    .child(text("first-run-key-received", "Received"));
                let controls = self.model.read(cx).config(cx).map(|config| {
                    let volume = config.confirm.volume;
                    let vol_model = self.model.clone();
                    let play_model = self.model.clone();
                    let this_change = cx.entity();
                    let chosen = self.limit;
                    div()
                        .flex()
                        .items_center()
                        .gap(px(size::SPACE_2))
                        .child(
                            Slider::new("first-run-volume", "Sound volume", volume).on_change(
                                move |next, _, cx| {
                                    let next = *next;
                                    vol_model.update(cx, |model, cx| {
                                        model.update_config(|c| c.confirm.volume = next, cx);
                                    });
                                },
                            ),
                        )
                        .child(data("first-run-volume-value", volume.to_string()))
                        .child(
                            IconButton::new("first-run-play-sound", IconName::Play, "Play sound")
                                .title("Play sound")
                                .on_click(move |_, _, cx| {
                                    if let Some(task) = play_model.update(cx, |model, cx| {
                                        model.real(RealCall::PlaySaveSound, cx, move |app| {
                                            app.play_save_sound(volume)
                                        })
                                    }) {
                                        task.detach();
                                    }
                                }),
                        )
                        .child(Button::new("first-run-change-key", "Change key").on_click(
                            move |_, window, cx| {
                                this_change.update(cx, |view, cx| {
                                    view.finish(chosen, Route::settings(Some("save")), window, cx);
                                });
                            },
                        ))
                });
                body.child(status).children(controls).into_any_element()
            }
            KeyState::Missed => {
                let this_retry = cx.entity();
                let bar = InfoBar::new("first-run-key-missed", MarkKind::Warning, "No key")
                    .detail(key_name.to_owned())
                    .tip(TIP_NO_KEY)
                    .action(Button::new("first-run-retry-key", "Retry").on_click(
                        move |_, _, cx| {
                            this_retry.update(cx, |view, cx| view.test_key(cx));
                        },
                    ));
                // `.firstrun-body > .infobar { align-self: stretch }` (`ui/src/styles/app.css`).
                body.child(div().w_full().child(bar)).into_any_element()
            }
            KeyState::Waiting => {
                let press_label: SharedString = format!("Press {key_name}").into();
                let status = div()
                    .id("first-run-key-status")
                    .role(Role::Status)
                    .aria_label(press_label.clone())
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(Mark::new("first-run-key-wait", MarkKind::Wait))
                    .child(text("first-run-key-press", press_label));
                body.child(status).into_any_element()
            }
        }
    }

    /// Draw the footer: `Skip` on the left, `Back` (step > 1) and `Next`/`Finish` on the right.
    fn render_footer(&self, blocked: bool, cx: &Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let this_skip = cx.entity();
        let this_back = cx.entity();
        let this_next = cx.entity();
        let chosen = self.limit;
        let step = self.step;
        let main_label = if step < 3 { "Next" } else { "Finish" };

        div()
            .id("first-run-foot")
            .flex()
            .flex_none()
            .justify_between()
            .w(px(size::FIRSTRUN_WIDTH))
            .pt(px(size::SPACE_4))
            .pb(px(size::SPACE_6))
            .border_t(px(size::LINE))
            .border_color(c.stroke)
            .child(
                Button::new("first-run-skip", "Skip")
                    .kind(ButtonKind::Quiet)
                    .on_click(move |_, window, cx| {
                        this_skip.update(cx, |view, cx| {
                            view.finish(chosen, Route::Library, window, cx);
                        });
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .when(step > 1, |el| {
                        el.child(Button::new("first-run-back", "Back").on_click(
                            move |_, window, cx| {
                                this_back.update(cx, |view, cx| view.go(step - 1, window, cx));
                            },
                        ))
                    })
                    .child(
                        Button::new("first-run-next", main_label)
                            .kind(ButtonKind::Primary)
                            .hint("Enter")
                            .disabled(blocked)
                            .with_focus(self.next_focus.clone())
                            .on_click(move |_, window, cx| {
                                this_next.update(cx, |view, cx| view.advance(window, cx));
                            }),
                    ),
            )
            .into_any_element()
    }
}

impl Render for FirstRunView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocked = self.is_blocked(cx);
        if self.was_blocked && !blocked {
            self.need_focus_next = true;
        }
        self.was_blocked = blocked;
        if self.need_focus_next && !blocked {
            self.need_focus_next = false;
            let target = self.next_focus.clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }

        let key_name = self.key_name(cx);
        let seconds = self.clip_seconds(cx);
        let stepper = self.render_stepper(&key_name, seconds, cx);
        let body = match self.step {
            1 => self.render_step_1(cx),
            2 => self.render_step_2(window, cx),
            _ => self.render_step_3(&key_name, cx),
        };
        let footer = self.render_footer(blocked, cx);

        screen_root("Setup", &self.focus)
            .on_action(cx.listener(|view, _: &Advance, window, cx| {
                view.advance(window, cx);
            }))
            .flex()
            .flex_col()
            .items_center()
            .min_h_0()
            .child(stepper)
            .child(
                div()
                    .id("first-run-body")
                    .flex()
                    .flex_1()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(size::SPACE_4))
                    .w(px(size::FIRSTRUN_WIDTH))
                    .min_h_0()
                    .child(body),
            )
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::config::KeyChord;
    use fn8_ui::HotkeyTestResult;

    use super::*;

    #[test]
    fn key_state_maps_pressed_missed_and_error() {
        let chord = KeyChord::new(DEFAULT_SAVE_VK, 0);
        assert_eq!(
            key_state_of(&Ok(HotkeyTestResult::new(chord, true))),
            KeyState::Received
        );
        assert_eq!(
            key_state_of(&Ok(HotkeyTestResult::new(chord, false))),
            KeyState::Missed
        );
        assert_eq!(
            key_state_of(&Err("the recorder is not running".into())),
            KeyState::Missed
        );
    }

    #[test]
    fn tip_step_key_uses_key_and_clip_length() {
        assert_eq!(
            tip_step_key("F8", 30),
            "In a game, F8 saves the last 30 s, so press F8 now to test it."
        );
        assert_eq!(
            tip_step_key("Ctrl+F9", 120),
            "In a game, Ctrl+F9 saves the last 2 min, so press Ctrl+F9 now to test it."
        );
    }
}
