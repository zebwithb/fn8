//! Settings > Save (`Settings.svelte`, `current === "Save"`): the save key with its test and
//! its change, the long key with `Off` and its test, the long length, the save sound and its
//! volume with `Play sound`.
//!
//! The orders of a route (`Route::Settings { test, change }`: the tray of the recorder, a PC
//! check finding) reach this section once each through [`Section::order`]: `Test` starts the
//! test of the save key, `Change` starts the listening of its recorder (`startTest`,
//! `startChange` of `Settings.svelte`).
//!
//! The rules of a key row (the notices `Same key`, `Game key`, `Key not permitted`, the test,
//! `F8 clash`) are here once; Settings > Audio uses them for `Push to talk`.

use std::collections::HashMap;

use fn8_types::budget::MAX_BITS_PER_PIXEL;
use fn8_types::config::{Config, KeyChord, LONG_SECONDS_CHOICES, SizeRule, VK_F8};
use fn8_types::events::RecorderState;
use fn8_ui::types::{ExportPrediction, HotkeyTestResult, TestKey};
use fn8_ui::{AppResult, RunningProgram};
use fn8_view::format::{KeyRole, KeySet, clip_length, is_function_key, key_clash};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EntityId, Global, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};

use super::clip::{Asked, asked, predict, predictions, screen_size, status_of};
use super::{Section, SectionOrder, row};
use crate::icons::IconName;
use crate::kit::key_recorder::{KeyRecorder, KeyRecorderEvent};
use crate::kit::{Button, IconButton, InfoBar, MarkKind, Segment, Segmented, Slider, Switch, data};
use crate::model::{AppModel, PartKind, RealCall};
use crate::shell::{AppView, ScreenId};
use crate::theme::size;

/// The help of a key row while its recorder listens.
pub const TIP_LISTENING: &str = "Press a key, Ctrl and a key, or a mouse side button.";
/// The help of the row Key.
pub const TIP_KEY: &str = "The game also receives this key.";
/// The help of the row Long key.
pub const TIP_LONG_KEY: &str = "This key saves a longer clip, and the game also receives it.";
/// The help of the row Long length with no long key.
pub const TIP_LONG_OFF: &str = "Set a long key first.";
/// The help of the row Sound.
pub const TIP_SOUND: &str = "fn8 plays a short sound when the clip is on the disk.";
/// The help of the row Volume.
pub const TIP_VOLUME: &str = "The volume of the save sound and the error sound.";
/// The help of `Key not permitted`.
pub const TIP_RESERVED: &str = "Esc, Enter, Space and Tab control the UI, so fn8 cannot use them.";
/// The help of `Game key`.
pub const TIP_GAME_KEY: &str = "Games and chat use this key, so a function key or Ctrl is safer.";
/// The help of `No key` after a test.
pub const TIP_NO_KEY: &str = "If the game runs as administrator, fn8 cannot see the key.";
/// The help of `<key> works` of the save key and the long key.
pub const TIP_WORKS: &str = "fn8 received the key and played the save sound.";
/// The help of `<key> works` of push to talk.
pub const TIP_TALK_WORKS: &str =
    "fn8 received the key, so the microphone records while it is held.";
/// The programs that also use F8 by default: the program file and its name.
pub const F8_PROGRAMS: [(&str, &str); 1] = [("medal.exe", "Medal")];

/// The last notice of a key row: the info bar under it.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyNotice {
    /// The mark of the info bar.
    pub kind: MarkKind,
    /// The title of 1 to 3 words.
    pub title: String,
    /// Data after the title (a key name).
    pub detail: Option<String>,
    /// The sentence of the help glyph.
    pub tip: String,
    /// The bar has `Retry` (a test that heard no key).
    pub retry: bool,
}

impl KeyNotice {
    fn new(kind: MarkKind, title: impl Into<String>, detail: Option<String>, tip: &str) -> Self {
        Self {
            kind,
            title: title.into(),
            detail,
            tip: tip.to_owned(),
            retry: false,
        }
    }
}

/// The name of a key in the tips of `Same key`.
fn key_name(role: KeyRole) -> &'static str {
    match role {
        KeyRole::Save => "The save key",
        KeyRole::Long => "The long key",
        KeyRole::Talk => "Push to talk",
    }
}

/// The key of a test.
pub fn test_key(role: KeyRole) -> TestKey {
    match role {
        KeyRole::Save => TestKey::Save,
        KeyRole::Long => TestKey::Long,
        KeyRole::Talk => TestKey::Talk,
    }
}

/// A new key of the recorder of `role` (`pickKey`): `Err` with `Same key` when another row
/// uses it (the key is refused), else the notice of the row (`Game key` for a letter or a
/// digit alone, except for push to talk) and the config gets the key.
pub fn pick_key(
    role: KeyRole,
    chord: KeyChord,
    config: &Config,
) -> Result<Option<KeyNotice>, KeyNotice> {
    if let Some(other) = key_clash(role, chord, &KeySet::from_config(config)) {
        return Err(KeyNotice::new(
            MarkKind::Error,
            "Same key",
            Some(chord.label()),
            &format!(
                "{} already uses this key, so pick a different one.",
                key_name(other)
            ),
        ));
    }
    let plain =
        role != KeyRole::Talk && chord.mods == 0 && !chord.is_mouse() && !is_function_key(chord.vk);
    Ok(plain.then(|| {
        KeyNotice::new(
            MarkKind::Warning,
            "Game key",
            Some(chord.label()),
            TIP_GAME_KEY,
        )
    }))
}

/// Write `chord` as the key of `role`.
pub fn write_key(config: &mut Config, role: KeyRole, chord: KeyChord) {
    match role {
        KeyRole::Save => {
            config.hotkey.save_vk = chord.vk;
            config.hotkey.save_mods = chord.mods;
        }
        KeyRole::Long => {
            config.hotkey.long_vk = chord.vk;
            config.hotkey.long_mods = chord.mods;
        }
        KeyRole::Talk => {
            config.audio.push_to_talk_vk = chord.vk;
            config.audio.push_to_talk_mods = chord.mods;
        }
    }
}

/// The notice of a key that the UI needs (`reservedKey`).
pub fn reserved_notice(name: &str) -> KeyNotice {
    KeyNotice::new(
        MarkKind::Error,
        "Key not permitted",
        Some(name.to_owned()),
        TIP_RESERVED,
    )
}

/// The notice of a test of `role` that ended with `result`.
pub fn test_notice(role: KeyRole, result: &HotkeyTestResult) -> KeyNotice {
    if result.pressed {
        let tip = if role == KeyRole::Talk {
            TIP_TALK_WORKS
        } else {
            TIP_WORKS
        };
        KeyNotice::new(
            MarkKind::Ok,
            format!("{} works", result.key_name),
            None,
            tip,
        )
    } else {
        KeyNotice {
            retry: true,
            ..KeyNotice::new(
                MarkKind::Warning,
                "No key",
                Some(result.key_name.clone()),
                TIP_NO_KEY,
            )
        }
    }
}

/// The info bar under a key row: its last notice, else `F8 clash` for the row whose key is F8
/// alone while a program that also uses F8 runs. `retry` runs the test again.
pub fn key_info(
    role: KeyRole,
    notice: Option<&KeyNotice>,
    clash: Option<&(String, KeyRole)>,
    retry: impl Fn(&mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let id = match role {
        KeyRole::Save => "save",
        KeyRole::Long => "long",
        KeyRole::Talk => "talk",
    };
    let bar = if let Some(notice) = notice {
        let mut bar = InfoBar::new(
            SharedString::from(format!("{id}-notice")),
            notice.kind,
            notice.title.clone(),
        )
        .tip(notice.tip.clone());
        if let Some(detail) = &notice.detail {
            bar = bar.detail(detail.clone());
        }
        if notice.retry {
            let mut button = Button::new(SharedString::from(format!("{id}-retry")), "Retry")
                .on_click(move |_, window, cx| retry(window, cx));
            match role {
                KeyRole::Save => {}
                KeyRole::Long => button = button.aria("Retry long key"),
                KeyRole::Talk => button = button.aria("Retry push to talk"),
            }
            bar = bar.action(button);
        }
        bar
    } else {
        let (program, _) = clash.filter(|(_, clash_role)| *clash_role == role)?;
        InfoBar::new(
            SharedString::from(format!("{id}-clash")),
            MarkKind::Warning,
            "F8 clash",
        )
        .detail(program.clone())
        .tip(format!(
            "{program} is running and also uses F8, so change the key in one program."
        ))
    };
    Some(div().my(px(size::SPACE_2)).child(bar).into_any_element())
}

/// The row whose key is F8 alone (the default key of Medal too): the save key first.
pub fn f8_role(config: &Config) -> Option<KeyRole> {
    let hotkey = &config.hotkey;
    if hotkey.save_vk == VK_F8 && hotkey.save_mods == 0 {
        Some(KeyRole::Save)
    } else if hotkey.long_vk == VK_F8 && hotkey.long_mods == 0 {
        Some(KeyRole::Long)
    } else {
        None
    }
}

/// The memory of the buffer with the long key at the bitrate of now: the ring keeps the longer
/// of the 2 lengths (`longMemoryTip`). Empty with no prediction.
fn long_memory_tip(config: &Config, output: Option<&ExportPrediction>) -> String {
    let Some(output) = output else {
        return String::new();
    };
    let encode = config.clip_encode();
    let keep = config.clip.seconds.max(config.clip.long_seconds);
    let out = output.output;
    let video = match (encode.size, output.video_bitrate) {
        (SizeRule::Quality(_), _) | (_, None) => {
            2.0 * MAX_BITS_PER_PIXEL
                * f64::from(out.width)
                * f64::from(out.height)
                * f64::from(out.fps)
        }
        (_, Some(bitrate)) => f64::from(bitrate),
    };
    let megabytes =
        ((video + f64::from(encode.audio_bitrate)) * f64::from(keep) / 8.0 / 1_000_000.0).round();
    let length = if LONG_SECONDS_CHOICES.contains(&config.clip.long_seconds) {
        format!("{} min", config.clip.long_seconds / 60)
    } else {
        clip_length(config.clip.long_seconds)
    };
    format!("About {megabytes} MB of memory at {length}.")
}

/// Run `left` each time the user leaves Settings (the route of the app goes from Settings to
/// another screen): Svelte loses the state of the screen then (`Settings.svelte` unmounts).
/// The kept section keeps it, so it clears it here.
// CCR 1: `Section` has no call for a leave of Settings (`shown(false)` comes also for another
// section), so the section observes the route of the app view.
pub fn on_leave_settings<V: 'static>(
    app: &Entity<AppView>,
    cx: &mut Context<V>,
    mut left: impl FnMut(&mut V, &mut Context<V>) + 'static,
) -> Subscription {
    let mut in_settings = true;
    cx.observe(app, move |this, app, cx| {
        let now = app.read(cx).route().screen() == ScreenId::Settings;
        if in_settings && !now {
            left(this, cx);
        }
        in_settings = now;
    })
}

/// The state of the key rows of Save and Audio together (`testing` and `notices` of
/// `Settings.svelte`): 1 key test at a time for the 3 rows, and the last notice of each row.
#[derive(Clone, Debug, Default)]
pub struct KeyRows {
    /// The row whose key test runs.
    pub testing: Option<KeyRole>,
    /// The last notice of each row.
    pub notices: HashMap<KeyRole, KeyNotice>,
    /// The count of the leaves of Settings: a test that ends after a leave shows nothing.
    visit: u64,
}

// CCR 2: Settings gives its sections no shared state, so the state of the key rows of Save and
// Audio is a global with 1 entry for each model.
/// The [`KeyRows`] of each model of the app.
#[derive(Default)]
struct AllKeyRows(HashMap<EntityId, KeyRows>);

impl Global for AllKeyRows {}

/// The key rows of `model`.
pub fn key_rows(model: &Entity<AppModel>, cx: &App) -> KeyRows {
    cx.try_global::<AllKeyRows>()
        .and_then(|all| all.0.get(&model.entity_id()).cloned())
        .unwrap_or_default()
}

/// Change the key rows of `model`: each section that observes [`AllKeyRows`] draws again.
pub fn update_key_rows<T>(
    model: &Entity<AppModel>,
    cx: &mut App,
    change: impl FnOnce(&mut KeyRows) -> T,
) -> T {
    let id = model.entity_id();
    change(cx.default_global::<AllKeyRows>().0.entry(id).or_default())
}

/// A section draws again when the key rows change.
pub fn observe_key_rows<V: 'static>(cx: &mut Context<V>) -> Subscription {
    cx.observe_global::<AllKeyRows>(|_, cx| cx.notify())
}

/// The user left Settings: the notices go, and a test that ends later shows no notice.
pub fn leave_key_rows(model: &Entity<AppModel>, cx: &mut App) {
    update_key_rows(model, cx, |rows| {
        rows.notices.clear();
        rows.visit += 1;
    });
}

/// `Test` of the key row `role` with its recorder (`testKey` of `Settings.svelte`): the
/// backend waits for the next press of the key. Nothing while a test of any row runs. The
/// caller stops its recorders first.
pub fn start_key_test(
    model: &Entity<AppModel>,
    role: KeyRole,
    recorder: Option<Entity<KeyRecorder>>,
    cx: &mut App,
) {
    let visit = update_key_rows(model, cx, |rows| {
        rows.testing.is_none().then(|| {
            rows.testing = Some(role);
            rows.notices.remove(&role);
            rows.visit
        })
    });
    let Some(visit) = visit else {
        return;
    };
    if let Some(recorder) = &recorder {
        recorder.update(cx, |r, cx| r.set_busy(true, cx));
    }
    let key = test_key(role);
    // The backend reads the key from the config file: the newest config is written first.
    let flush = model.read(cx).config_flush();
    let task = model.read(cx).call(cx, move |app| {
        flush.flush(app);
        app.test_hotkey(key)
    });
    let model = model.clone();
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            if let Err(error) = &result {
                model.update(cx, |m, cx| m.fail(error, cx));
            }
            update_key_rows(&model, cx, |rows| {
                rows.testing = None;
                // A test that ends after the user left Settings shows nothing.
                if let Ok(result) = &result
                    && rows.visit == visit
                {
                    rows.notices.insert(role, test_notice(role, result));
                }
            });
            if let Some(recorder) = recorder {
                recorder.update(cx, |r, cx| r.set_busy(false, cx));
            }
        });
    })
    .detach();
}

/// The values of the status that the section Save shows: whether the recorder runs (`Test`),
/// and the state and the encoder line that the memory of the long key reads. Another change
/// draws nothing.
type SaveStatus = Option<(RecorderState, String)>;

fn save_status(status: Option<&fn8_types::ipc::Status>) -> SaveStatus {
    status.map(|s| (s.state, s.encoder.clone()))
}

/// The program of `F8_PROGRAMS` in `programs`, with `role`: the info bar `F8 clash`.
fn clash_in(programs: &[RunningProgram], role: KeyRole) -> Option<(String, KeyRole)> {
    programs.iter().find_map(|p| {
        F8_PROGRAMS
            .iter()
            .find(|(exe, _)| p.exe.eq_ignore_ascii_case(exe))
            .map(|(_, name)| ((*name).to_owned(), role))
    })
}

/// The section Save.
pub struct SaveSection {
    model: Entity<AppModel>,
    orders: Vec<SectionOrder>,
    shown: bool,
    save: Entity<KeyRecorder>,
    long: Entity<KeyRecorder>,
    /// A program that also uses F8, and the row whose key is F8 alone.
    clash: Option<(String, KeyRole)>,
    /// The row that the last read of the running programs was for; `None` while the section
    /// hides or no key is F8 alone.
    clash_role: Option<KeyRole>,
    /// The count of the reads of the running programs.
    clash_reads: u64,
    /// The output format of the recorder, for the memory of the long key.
    output: Option<ExportPrediction>,
    asked: Option<Asked>,
    /// The values of the status that the section draws now.
    shown_status: SaveStatus,
    /// The order `Test` came before the config: it runs when the config arrives.
    pending_test: bool,
    screen: (u32, u32),
    _subscriptions: Vec<Subscription>,
}

impl SaveSection {
    /// The orders that the section got, oldest first.
    pub fn orders(&self) -> &[SectionOrder] {
        &self.orders
    }

    /// The section shows ([`Section::shown`]).
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// The count of the reads of the running programs for `F8 clash`: 1 for each open of
    /// Save and each change of the row whose key is F8 alone (a test reads it).
    pub fn clash_reads(&self) -> u64 {
        self.clash_reads
    }

    // CCR 3: the tests cannot reach `ClipSection` and `AudioSection` (`settings/mod.rs`
    // exports only `SaveSection`), so the count of both sections is read here.
    /// The count of the predictions of the output format that Clip and Save started in this
    /// app: a section that does not show starts none (a test reads it).
    pub fn predictions(cx: &App) -> u64 {
        predictions(cx)
    }

    /// The key rows of Save and Audio of `model`: the test that runs and the notices.
    pub fn key_rows(model: &Entity<AppModel>, cx: &App) -> KeyRows {
        key_rows(model, cx)
    }

    /// The recorder of `role` (the save key or the long key).
    fn recorder(&self, role: KeyRole) -> Option<&Entity<KeyRecorder>> {
        match role {
            KeyRole::Save => Some(&self.save),
            KeyRole::Long => Some(&self.long),
            KeyRole::Talk => None,
        }
    }

    /// The recorders, the prediction and `F8 clash` follow the config and the status. An
    /// order `Test` that came before the config runs now.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return;
        };
        let save = config.hotkey.save_chord();
        let long = config.hotkey.long_chord().unwrap_or_default();
        self.save.update(cx, |r, cx| r.set_key(save, cx));
        self.long.update(cx, |r, cx| r.set_key(long, cx));
        let status = status_of(&self.model, cx);
        let asked = asked(&config, status.as_ref(), self.screen);
        if self.asked.as_ref() != Some(&asked) {
            self.asked = Some(asked.clone());
            let task = predict(&self.model, asked.0.clone(), cx);
            cx.spawn(async move |this, cx| {
                let output = task.await;
                this.update(cx, |this, cx| {
                    if this.asked.as_ref() == Some(&asked) && this.output != output {
                        this.output = output;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        self.read_clash(cx);
        if self.pending_test && self.shown {
            self.pending_test = false;
            self.test_key(KeyRole::Save, window, cx);
        }
    }

    /// `F8 clash`: read the running programs once for each open of Save and each change of the
    /// row whose key is F8 alone (`Settings.svelte` lines 331 to 342).
    fn read_clash(&mut self, cx: &mut Context<Self>) {
        let role = if self.shown {
            self.model.read(cx).config(cx).and_then(f8_role)
        } else {
            None
        };
        if role == self.clash_role {
            return;
        }
        self.clash_role = role;
        if self.clash.take().is_some() {
            cx.notify();
        }
        let Some(role) = role else {
            return;
        };
        self.clash_reads += 1;
        let task = self.model.update(cx, |m, cx| m.running_programs(cx));
        cx.spawn(async move |this, cx| {
            let programs = task.await;
            this.update(cx, |this, cx| this.clash_result(role, programs, cx))
                .ok();
        })
        .detach();
    }

    /// The running programs that the read for the row `role` gave. A result for a row that is
    /// no longer the row of F8 (the key changed, or the section hid) shows nothing.
    pub fn clash_result(
        &mut self,
        role: KeyRole,
        programs: AppResult<Vec<RunningProgram>>,
        cx: &mut Context<Self>,
    ) {
        if self.clash_role != Some(role) {
            return;
        }
        let clash = programs.ok().and_then(|programs| clash_in(&programs, role));
        if self.clash != clash {
            self.clash = clash;
            cx.notify();
        }
    }

    fn recorder_event(
        &mut self,
        role: KeyRole,
        event: &KeyRecorderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            KeyRecorderEvent::Listening(true) => {
                // 1 recorder at a time, and a start clears the notices of each key row (also
                // the one of push to talk: `listen` of `Settings.svelte`).
                for other in [KeyRole::Save, KeyRole::Long] {
                    if other != role
                        && let Some(recorder) = self.recorder(other).cloned()
                    {
                        recorder.update(cx, |r, cx| r.listen(false, window, cx));
                    }
                }
                update_key_rows(&self.model, cx, |rows| rows.notices.clear());
            }
            KeyRecorderEvent::Listening(false) => {}
            KeyRecorderEvent::Picked(chord) => {
                let Some(config) = self.model.read(cx).config(cx).cloned() else {
                    return;
                };
                let notice = pick_key(role, chord, &config);
                update_key_rows(&self.model, cx, |rows| match &notice {
                    Err(notice) | Ok(Some(notice)) => {
                        rows.notices.insert(role, notice.clone());
                    }
                    Ok(None) => {
                        rows.notices.remove(&role);
                    }
                });
                if notice.is_ok() {
                    self.model.update(cx, |m, cx| {
                        m.update_config(|c| write_key(c, role, chord), cx)
                    });
                }
            }
            KeyRecorderEvent::Reserved(name) => {
                update_key_rows(&self.model, cx, |rows| {
                    rows.notices.insert(role, reserved_notice(name));
                });
            }
        }
        cx.notify();
    }

    /// `Test` of the row Key or Long key: the recorder takes the next press of that key and
    /// does not save. Nothing while a key test of Save or Audio runs. With no config yet (a
    /// start of the window on the route of the test), the test runs when the config arrives.
    pub fn test_key(&mut self, role: KeyRole, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.read(cx).config(cx).is_none() {
            self.pending_test = true;
            return;
        }
        if key_rows(&self.model, cx).testing.is_some() {
            return;
        }
        for recorder in [self.save.clone(), self.long.clone()] {
            recorder.update(cx, |r, cx| r.listen(false, window, cx));
        }
        let recorder = self.recorder(role).cloned();
        start_key_test(&self.model, role, recorder, cx);
        cx.notify();
    }

    fn key_row(
        &self,
        role: KeyRole,
        config: &Config,
        rows_state: &KeyRows,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(recorder) = self.recorder(role).cloned() else {
            return Vec::new();
        };
        let listening = recorder.read(cx).is_listening();
        let status = self.model.read(cx).status(cx).flatten().is_some();
        let this = cx.entity();
        let long_on = config.hotkey.long_vk != 0;
        let mut control = div().flex().items_center().gap(px(6.0)).child(recorder);
        if !listening {
            if role == KeyRole::Long && long_on {
                let model = self.model.clone();
                let off = Button::new("long-off", "Off")
                    .aria("Long key off")
                    .on_click(move |_, _, cx| {
                        update_key_rows(&model, cx, |rows| rows.notices.remove(&KeyRole::Long));
                        model.update(cx, |m, cx| {
                            m.update_config(
                                |c| write_key(c, KeyRole::Long, KeyChord::default()),
                                cx,
                            )
                        });
                    });
                control = control.child(off);
            }
            let mut test = Button::new(
                if role == KeyRole::Save {
                    "save-test"
                } else {
                    "long-test"
                },
                "Test",
            )
            .disabled(
                rows_state.testing.is_some() || !status || (role == KeyRole::Long && !long_on),
            )
            .on_click(move |_, window, cx| {
                this.update(cx, |this, cx| this.test_key(role, window, cx));
            });
            if role == KeyRole::Long {
                test = test.aria("Test long key");
            }
            control = control.child(test);
        }
        let (id, name, tip) = match role {
            KeyRole::Save => ("key", "Key", TIP_KEY),
            _ => ("long-key", "Long key", TIP_LONG_KEY),
        };
        let tip = if listening { TIP_LISTENING } else { tip };
        let this = cx.entity();
        let info = key_info(
            role,
            rows_state.notices.get(&role),
            self.clash.as_ref(),
            move |window, cx| this.update(cx, |this, cx| this.test_key(role, window, cx)),
        );
        let mut rows = vec![row(id, name, tip, control, cx)];
        rows.extend(info);
        rows
    }
}

impl Section for SaveSection {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = model.read(cx).config(cx).cloned().unwrap_or_default();
        let save =
            cx.new(|cx| KeyRecorder::new("save-key", None, config.hotkey.save_chord(), window, cx));
        let long = cx.new(|cx| {
            KeyRecorder::new(
                "long-key-recorder",
                Some("long key"),
                config.hotkey.long_chord().unwrap_or_default(),
                window,
                cx,
            )
        });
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
                let now = save_status(status_of(&this.model, cx).as_ref());
                if now == this.shown_status {
                    return;
                }
                this.shown_status = now;
                this.sync(window, cx);
                cx.notify();
            }),
            observe_key_rows(cx),
            on_leave_settings(&app, cx, |this: &mut Self, cx| {
                leave_key_rows(&this.model, cx);
            }),
            cx.subscribe_in(&save, window, |this, _, event, window, cx| {
                this.recorder_event(KeyRole::Save, event, window, cx)
            }),
            cx.subscribe_in(&long, window, |this, _, event, window, cx| {
                this.recorder_event(KeyRole::Long, event, window, cx)
            }),
        ];
        let shown_status = save_status(status_of(&model, cx).as_ref());
        let mut section = Self {
            model,
            orders: Vec::new(),
            shown: false,
            save,
            long,
            clash: None,
            clash_role: None,
            clash_reads: 0,
            output: None,
            asked: None,
            shown_status,
            pending_test: false,
            screen: screen_size(window, cx),
            _subscriptions: subscriptions,
        };
        section.sync(window, cx);
        section
    }

    fn order(&mut self, order: SectionOrder, window: &mut Window, cx: &mut Context<Self>) {
        self.orders.push(order);
        // The order runs inside the open of the route; the shell gives the focus to the screen
        // after it, so the order runs after that.
        cx.defer_in(window, move |this, window, cx| match order {
            SectionOrder::Test => this.test_key(KeyRole::Save, window, cx),
            SectionOrder::Change => this
                .save
                .clone()
                .update(cx, |r, cx| r.listen(true, window, cx)),
        });
    }

    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        if shown {
            // The observers did nothing while the section hid: read the screen, the config and
            // the status of now.
            self.screen = screen_size(window, cx);
            self.shown_status = save_status(status_of(&self.model, cx).as_ref());
            self.sync(window, cx);
            cx.notify();
        } else {
            self.pending_test = false;
            for recorder in [self.save.clone(), self.long.clone()] {
                recorder.update(cx, |r, cx| r.listen(false, window, cx));
            }
            self.read_clash(cx);
        }
    }
}

impl Render for SaveSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let key_rows = key_rows(&self.model, cx);
        let mut rows = self.key_row(KeyRole::Save, &config, &key_rows, cx);
        rows.extend(self.key_row(KeyRole::Long, &config, &key_rows, cx));

        let long_on = config.hotkey.long_vk != 0;
        let model = self.model.clone();
        let lengths = Segmented::new(
            "long-length",
            "Long length",
            LONG_SECONDS_CHOICES
                .iter()
                .map(|s| Segment::new(*s, format!("{} min", s / 60)))
                .collect(),
            Some(config.clip.long_seconds),
        )
        .disabled(!long_on)
        .on_change(move |seconds, _, cx| {
            let seconds = *seconds;
            model.update(cx, |m, cx| {
                m.update_config(|c| c.clip.long_seconds = seconds, cx)
            });
        });
        let tip = if long_on {
            format!(
                "{} A long clip can be over the size limit, so use Fit in the library.",
                long_memory_tip(&config, self.output.as_ref())
            )
        } else {
            TIP_LONG_OFF.to_owned()
        };
        rows.push(row("long-length", "Long length", &tip, lengths, cx));

        let model = self.model.clone();
        rows.push(row(
            "sound",
            "Sound",
            TIP_SOUND,
            Switch::new("sound", "Sound", config.confirm.sound).on_change(move |on, _, cx| {
                let on = *on;
                model.update(cx, |m, cx| m.update_config(|c| c.confirm.sound = on, cx));
            }),
            cx,
        ));

        let volume = config.confirm.volume;
        let model = self.model.clone();
        let play = self.model.clone();
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                Slider::new("volume", "Volume", volume).on_change(move |value, _, cx| {
                    let value = *value;
                    model.update(cx, |m, cx| {
                        m.update_config(|c| c.confirm.volume = value, cx)
                    });
                }),
            )
            .child(data("volume-value", volume.to_string()))
            .child(
                IconButton::new("play-sound", IconName::Play, "Play sound")
                    .title("Play sound")
                    .on_click(move |_, _, cx| {
                        play.update(cx, |m, cx| {
                            let sound = m.real(RealCall::PlaySaveSound, cx, move |app| {
                                app.play_save_sound(volume)
                            });
                            if let Some(sound) = sound {
                                sound.detach();
                            }
                        });
                    }),
            );
        rows.push(row("volume", "Volume", TIP_VOLUME, control, cx));
        section.children(rows)
    }
}
