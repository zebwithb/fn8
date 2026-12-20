//! Settings > Save (`Settings.svelte`, `current === "Save"`): the save key with its test and
//! its change, the long key with `Off` and its test, the long length, the mark key with `Off`
//! and its test (WP-MD6, `design/v2/spec.md` section 26.1), the save sound and its volume with
//! `Play sound`.
//!
//! The orders of a route (`Route::Settings { test, change }`: the tray of the recorder, a PC
//! check finding) reach this section once each through [`Section::order`]: `Test` starts the
//! test of the save key, `Change` starts the listening of its recorder (`startTest`,
//! `startChange` of `Settings.svelte`).
//!
//! The rules of a key row (the notices `Same key`, `Game key`, `Key not permitted`, the test,
//! `F8 clash`) are here once; Settings > Audio uses them for `Push to talk`. The state of the key
//! rows (1 test at a time, the last notice of each row) is the [`KeyRowsState`] of Settings.

use fn8_types::budget::MAX_BITS_PER_PIXEL;
use fn8_types::config::{Config, KeyChord, LONG_SECONDS_CHOICES, SizeRule};
use fn8_ui::types::{ExportPrediction, HotkeyTestResult, TestKey};
use fn8_ui::{AppResult, RunningProgram};
use fn8_view::format::{KeyRole, KeySet, clip_length, f8_role, is_function_key, key_clash};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};

use super::clip::{Asked, asked, is_recording, predict, screen_size, status_of};
use super::{KeyRowsState, Section, SectionOrder, row};
use crate::icons::IconName;
use crate::kit::key_recorder::{KeyRecorder, KeyRecorderEvent};
use crate::kit::{Button, IconButton, InfoBar, MarkKind, Segment, Segmented, Slider, Switch, data};
use crate::model::{AppModel, PartKind, RealCall};
use crate::shell::AppView;
use crate::theme::size;

/// The help of a key row while its recorder listens.
pub const TIP_LISTENING: &str = "Press a key, Ctrl and a key, or a mouse side button.";
/// The help of the row Key.
pub const TIP_KEY: &str = "The game also receives this key.";
/// The help of the row Long key.
pub const TIP_LONG_KEY: &str = "This key saves a longer clip, and the game also receives it.";
/// The help of the row Long length with no long key.
pub const TIP_LONG_OFF: &str = "Set a long key first.";
/// The help of the row Mark key.
pub const TIP_MARK_KEY: &str =
    "This key marks the moment, and the editor shows a mark there. The game also receives it.";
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
/// The help of `<key> works` of the save key, the long key and the mark key.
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

/// The name of a key in the tips of `Same key` (`KEY_NAMES` of `Settings.svelte`).
fn key_name(role: KeyRole) -> &'static str {
    match role {
        KeyRole::Save => "The save key",
        KeyRole::Long => "The long key",
        KeyRole::Talk => "Push to talk",
        KeyRole::Bookmark => "The mark key",
    }
}

/// The key of a test.
pub fn test_key(role: KeyRole) -> TestKey {
    match role {
        KeyRole::Save => TestKey::Save,
        KeyRole::Long => TestKey::Long,
        KeyRole::Talk => TestKey::Talk,
        KeyRole::Bookmark => TestKey::Bookmark,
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

/// Write `chord` as the key of `role` (`KeyChord::default()`: no key, `keyOff`).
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
        KeyRole::Bookmark => {
            config.hotkey.bookmark_vk = chord.vk;
            config.hotkey.bookmark_mods = chord.mods;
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
        KeyRole::Bookmark => "mark",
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
                KeyRole::Bookmark => button = button.aria("Retry mark key"),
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

/// `Test` of the key row `role` with its recorder (`testKey` of `Settings.svelte`): the
/// backend waits for the next press of the key. Nothing while a test of any row runs
/// ([`KeyRowsState::start`]). The caller stops its recorders first. Each end of the test, also
/// a failed call, ends it in `rows` ([`KeyRowsState::end`]); a failed call shows `Failed` or
/// `Not running`.
pub fn start_key_test(
    model: &Entity<AppModel>,
    rows: &Entity<KeyRowsState>,
    role: KeyRole,
    recorder: Option<Entity<KeyRecorder>>,
    cx: &mut App,
) {
    let Some(visit) = rows.update(cx, |rows, cx| rows.start(role, cx)) else {
        return;
    };
    if let Some(recorder) = &recorder {
        recorder.update(cx, |r, cx| r.set_busy(true, cx));
    }
    // The model writes the newest config first: the backend reads the key from the file.
    let task = model.update(cx, |m, cx| m.test_key(test_key(role), cx));
    let (model, rows) = (model.clone(), rows.clone());
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            if let Err(error) = &result {
                model.update(cx, |m, cx| m.fail(error, cx));
            }
            let notice = result.ok().map(|result| test_notice(role, &result));
            rows.update(cx, |rows, cx| rows.end(role, visit, notice, cx));
            if let Some(recorder) = recorder {
                recorder.update(cx, |r, cx| r.set_busy(false, cx));
            }
        });
    })
    .detach();
}

/// The values of the status that the section Save shows: whether the recorder runs (`Test`),
/// and whether it records and the encoder line that the memory of the long key reads. Another
/// change draws nothing: a save (`Buffering`, `Saving`, `Buffering`) changes none.
type SaveStatus = Option<(bool, String)>;

fn save_status(status: Option<&fn8_types::ipc::Status>) -> SaveStatus {
    status.map(|s| (is_recording(s), s.encoder.clone()))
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
    mark: Entity<KeyRecorder>,
    /// The state of the key rows of Settings ([`Section::key_rows`], right after `new`).
    rows: Option<Entity<KeyRowsState>>,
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
    /// The count of the predictions that the section started.
    predictions: u64,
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

    /// The count of the predictions of the output format that the section started: a section
    /// that does not show starts none (a test reads it).
    pub fn predictions(&self) -> u64 {
        self.predictions
    }

    /// The recorder of `role` (the save key, the long key or the mark key).
    fn recorder(&self, role: KeyRole) -> Option<&Entity<KeyRecorder>> {
        match role {
            KeyRole::Save => Some(&self.save),
            KeyRole::Long => Some(&self.long),
            KeyRole::Bookmark => Some(&self.mark),
            KeyRole::Talk => None,
        }
    }

    /// The 3 recorders of the section.
    fn recorders(&self) -> [Entity<KeyRecorder>; 3] {
        [self.save.clone(), self.long.clone(), self.mark.clone()]
    }

    /// The recorders, the prediction and `F8 clash` follow the config and the status. An
    /// order `Test` that came before the config runs now.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return;
        };
        let hotkey = &config.hotkey;
        let keys = [
            (self.save.clone(), hotkey.save_chord()),
            (self.long.clone(), hotkey.long_chord().unwrap_or_default()),
            (
                self.mark.clone(),
                hotkey.bookmark_chord().unwrap_or_default(),
            ),
        ];
        for (recorder, chord) in keys {
            recorder.update(cx, |r, cx| r.set_key(chord, cx));
        }
        let status = status_of(&self.model, cx);
        let asked = asked(&config, status.as_ref(), self.screen);
        if self.asked.as_ref() != Some(&asked) {
            self.asked = Some(asked.clone());
            self.predictions += 1;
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
            self.model
                .read(cx)
                .config(cx)
                .and_then(|config| f8_role(&KeySet::from_config(config)))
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
        let Some(rows) = self.rows.clone() else {
            return;
        };
        match *event {
            KeyRecorderEvent::Listening(true) => {
                // 1 recorder at a time, and a start clears the notices of each key row (also
                // the one of push to talk: `listen` of `Settings.svelte`).
                for other in self.recorders() {
                    if Some(&other) != self.recorder(role) {
                        other.update(cx, |r, cx| r.listen(false, window, cx));
                    }
                }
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

    /// `Test` of the row Key, Long key or Mark key: the recorder takes the next press of that
    /// key and does not save or mark. Nothing while a key test of Save or Audio runs. With no
    /// config yet (a start of the window on the route of the test), the test runs when the
    /// config arrives.
    pub fn test_key(&mut self, role: KeyRole, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.read(cx).config(cx).is_none() {
            self.pending_test = true;
            return;
        }
        let Some(rows) = self.rows.clone() else {
            return;
        };
        if rows.read(cx).testing().is_some() {
            return;
        }
        for recorder in self.recorders() {
            recorder.update(cx, |r, cx| r.listen(false, window, cx));
        }
        let recorder = self.recorder(role).cloned();
        start_key_test(&self.model, &rows, role, recorder, cx);
        cx.notify();
    }

    /// `Off` of the row Long key or Mark key (`keyOff`): no key, and its notice goes.
    fn key_off(&self, role: KeyRole, cx: &mut Context<Self>) {
        if let Some(rows) = &self.rows {
            rows.update(cx, |rows, cx| rows.set_notice(role, None, cx));
        }
        self.model.update(cx, |m, cx| {
            m.update_config(|c| write_key(c, role, KeyChord::default()), cx)
        });
    }

    /// The row of the key of `role` and its info bar.
    fn key_row(&self, role: KeyRole, config: &Config, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(recorder) = self.recorder(role).cloned() else {
            return Vec::new();
        };
        let (testing, notice) = self.rows.as_ref().map_or((false, None), |rows| {
            let rows = rows.read(cx);
            (rows.testing().is_some(), rows.notice(role).cloned())
        });
        let listening = recorder.read(cx).is_listening();
        let status = self.model.read(cx).status(cx).flatten().is_some();
        let key_on = match role {
            KeyRole::Long => config.hotkey.long_vk != 0,
            KeyRole::Bookmark => config.hotkey.bookmark_vk != 0,
            _ => true,
        };
        let (id, name, tip, test_id, test_aria, off_aria) = match role {
            KeyRole::Long => (
                "long-key",
                "Long key",
                TIP_LONG_KEY,
                "long-test",
                Some("Test long key"),
                "Long key off",
            ),
            KeyRole::Bookmark => (
                "mark-key",
                "Mark key",
                TIP_MARK_KEY,
                "mark-test",
                Some("Test mark key"),
                "Mark key off",
            ),
            _ => ("key", "Key", TIP_KEY, "save-test", None, ""),
        };
        let mut control = div().flex().items_center().gap(px(6.0)).child(recorder);
        if !listening {
            // The keycap says `Off` while no key is set, so `Off` shows only while one is set.
            if role != KeyRole::Save && key_on {
                let this = cx.entity();
                // `long-off`, `mark-off`: the prefix of `Test`.
                let off_id = format!("{}-off", test_id.trim_end_matches("-test"));
                control = control.child(
                    Button::new(SharedString::from(off_id), "Off")
                        .aria(off_aria)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.key_off(role, cx));
                        }),
                );
            }
            let this = cx.entity();
            let mut test = Button::new(test_id, "Test")
                .disabled(testing || !status || !key_on)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.test_key(role, window, cx));
                });
            if let Some(aria) = test_aria {
                test = test.aria(aria);
            }
            control = control.child(test);
        }
        let tip = if listening { TIP_LISTENING } else { tip };
        let this = cx.entity();
        let info = key_info(
            role,
            notice.as_ref(),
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
        _app: Entity<AppView>,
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
        let mark = cx.new(|cx| {
            KeyRecorder::new(
                "mark-key-recorder",
                Some("mark key"),
                config.hotkey.bookmark_chord().unwrap_or_default(),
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
            cx.subscribe_in(&save, window, |this, _, event, window, cx| {
                this.recorder_event(KeyRole::Save, event, window, cx)
            }),
            cx.subscribe_in(&long, window, |this, _, event, window, cx| {
                this.recorder_event(KeyRole::Long, event, window, cx)
            }),
            cx.subscribe_in(&mark, window, |this, _, event, window, cx| {
                this.recorder_event(KeyRole::Bookmark, event, window, cx)
            }),
        ];
        let shown_status = save_status(status_of(&model, cx).as_ref());
        Self {
            model,
            orders: Vec::new(),
            shown: false,
            save,
            long,
            mark,
            rows: None,
            clash: None,
            clash_role: None,
            clash_reads: 0,
            output: None,
            asked: None,
            predictions: 0,
            shown_status,
            pending_test: false,
            screen: screen_size(window, cx),
            _subscriptions: subscriptions,
        }
    }

    fn key_rows(&mut self, rows: Entity<KeyRowsState>, cx: &mut Context<Self>) {
        self._subscriptions
            .push(cx.observe(&rows, |_, _, cx| cx.notify()));
        self.rows = Some(rows);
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
            for recorder in self.recorders() {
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
        let mut rows = self.key_row(KeyRole::Save, &config, cx);
        rows.extend(self.key_row(KeyRole::Long, &config, cx));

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
        rows.extend(self.key_row(KeyRole::Bookmark, &config, cx));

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
