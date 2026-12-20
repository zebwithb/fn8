//! The part of the editor for the tab `Subtitles` of the right panel (`SubtitlesPanel.svelte`,
//! `design/v2/spec.md` sections 18.5, 18.8, 18.9 and 22.12): one state at a time. The model
//! (its download), the job (its 2 steps), the start (`Start`), or the workspace: the style with
//! the font list and the color wheel, the current speaker with its name, its color, its `More`
//! menu and its voice, the info bars of the voice split, and the list of the lines with its
//! filter and the typing of a line.
//!
//! The part also follows the subtitles jobs of the clip (`Editor.svelte` lines 1551 to 1582):
//! when a job wrote its lines, it holds the store of the edits, reads the transcript and the
//! stored edits, commits the lines, and ends the hold (spec section 18.12 rule 4).

use std::collections::HashSet;
use std::path::PathBuf;

use fn8_subtitles::ModelState;
use fn8_types::edit::{
    ClipEdits, DEFAULT_SUBTITLE_FONT, SubtitleKind, SubtitleSize, SubtitleStyle, Subtitles,
    VoiceTrack,
};
use fn8_ui::types::{ExportState, JobKind, QueuedExport, SpeakerChange, SubtitlesStart};
use fn8_view::format::{clock, gb};
use fn8_view::speakers::{
    LineFilter, filtered_lines, lane_speakers, next_of_speaker, over_limit, previous_of_speaker,
    speaker_swatches,
};
use fn8_view::subtitles::{
    PALETTE, SUBTITLES_FAILED, download_percent, failed_tip, model_bytes, remove_line, set_words,
    voices_of,
};
use gpui::{
    AnyElement, App, AppContext as _, AsyncApp, ClickEvent, Context, Entity, FocusHandle,
    Focusable as _, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, WeakEntity, Window, div, point, prelude::FluentBuilder as _, px,
};

use super::speakers::{
    self as lines, StyleWrite, current_speaker, label_of, own_name, selected_line, still_open,
    subtitles_of,
};
use super::state::RenamePlace;
use super::{EditorEvent, EditorOrder, EditorPart, EditorState, Selection, Workspace};
use crate::icons::IconName;
use crate::kit::bars::ProgressBar;
use crate::kit::speaker_name::{SpeakerCell, SpeakerName, SpeakerNameEvent};
use crate::kit::wheel::{ColorChange, ColorControl};
use crate::kit::{
    Backspace, Button, ButtonKind, ButtonSize, Delete, FocusNext, FocusPrev, Help, Icon, InfoBar,
    InputLook, KEY_CAPTURE, KindTag, Mark, MarkKind, MenuButton, MenuHandle, MenuItem, ScrollArea,
    Segment, Segmented, Select, StyleExt as _, TextInput, TextInputEvent, data, key, text,
};
use crate::model::{AppModel, ModelKind, PartKind, Snack};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The help of the style.
pub const TIP_STYLE: &str =
    "Line shows 1 or 2 rows of text, and Word pop shows 1 to 3 large words.";
/// The help of the position.
pub const TIP_POSITION: &str =
    "Drag the subtitles on the picture, or use the arrow keys for steps of 1%.";
/// The help of the speaker.
pub const TIP_SPEAKER: &str =
    "fn8 keeps the voice of a speaker with a name on this PC, so the name comes back.";
/// The help of `Download`.
pub const TIP_DOWNLOAD: &str =
    "Download gets the speech model, and then fn8 makes the subtitles of this clip.";
/// The tooltip of the info bar `Game running`.
pub const TIP_GAME_RUNNING: &str =
    "A subtitles job uses the processor and can lower the FPS of the game.";
/// The tooltip of the info bar `No voice track`.
pub const TIP_NO_VOICE: &str =
    "This clip has no Mic track and no Discord track, so fn8 has no voice for subtitles.";
/// The tooltip of the missing font.
pub const TIP_FONT_MISSING: &str = "This font is not on this PC, so fn8 uses Cascadia Mono";
/// The tooltip of the name `Highlight` of the style.
pub const TIP_HIGHLIGHT: &str = "The color of the current word in Word pop";
/// The width of the name cell of a row of the style (`.sub-style`).
pub const STYLE_NAME_WIDTH: f32 = 88.0;

/// The state of the tab `Subtitles` (spec section 18.5, `SubtitlesState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    /// The clip has subtitles: the workspace.
    Done,
    /// A subtitles job of the clip runs.
    Running,
    /// A subtitles job of the clip waits.
    Queued,
    /// The speech model downloads.
    Download,
    /// No speech model (or its download failed).
    Model,
    /// The clip has no voice track.
    NoVoice,
    /// The last job of the clip failed.
    Failed,
    /// The model found no speech.
    NoSpeech,
    /// No subtitles: `Start`.
    Empty,
}

/// The state of the tab (`subState` of `Editor.svelte`).
pub fn tab_state(
    has_subtitles: bool,
    job: Option<&QueuedExport>,
    model: Option<ModelState>,
    voices: &[VoiceTrack],
    transcript_lines: Option<usize>,
) -> TabState {
    let job_state = job.map(|j| &j.state);
    if has_subtitles {
        TabState::Done
    } else if matches!(job_state, Some(ExportState::Running { .. })) {
        TabState::Running
    } else if matches!(job_state, Some(ExportState::Queued)) {
        TabState::Queued
    } else if matches!(model, Some(ModelState::Downloading { .. })) {
        TabState::Download
    } else if matches!(
        model,
        Some(ModelState::None { .. } | ModelState::Failed { .. })
    ) {
        TabState::Model
    } else if voices.is_empty() {
        TabState::NoVoice
    } else if matches!(job_state, Some(ExportState::Failed { .. })) {
        TabState::Failed
    } else if transcript_lines == Some(0) {
        TabState::NoSpeech
    } else {
        TabState::Empty
    }
}

/// A label of the design (`.label`): the word in capitals, the caption type, bold.
pub fn label(id: &str, word: &str, cx: &App) -> impl IntoElement {
    div()
        .flex_none()
        .text_color(theme(cx).colors.text_secondary)
        .type_style(font::CAPTION_STRONG)
        .child(text(SharedString::from(id.to_owned()), word.to_uppercase()))
}

/// The name of a voice track (`trackName`).
fn track_name(track: VoiceTrack) -> &'static str {
    match track {
        VoiceTrack::Mic => "Mic",
        VoiceTrack::Discord => "Discord",
        VoiceTrack::Mix => "Mix",
    }
}

/// The edits with `subtitles` (`withSubtitles`).
fn with_subtitles(edits: &ClipEdits, subtitles: Option<Subtitles>) -> ClipEdits {
    let mut next = edits.clone();
    next.subtitles = subtitles;
    next
}

/// The count of the words before the caret of a typed line (`wordsBefore`).
fn words_before(text: &str, caret: usize) -> usize {
    text.get(..caret).unwrap_or(text).split_whitespace().count()
}

/// The text of the filter (`filterText`).
fn filter_text(filter: LineFilter, subtitles: Option<&Subtitles>, own: &str) -> String {
    match filter {
        LineFilter::All => "All".into(),
        LineFilter::Unsure => "Unsure".into(),
        LineFilter::Speaker(number) => format!("{number} {}", label_of(subtitles, number, own)),
    }
}

/// The typing of a line: its index, the field, and the subscriptions of the field.
struct Typing {
    line: usize,
    input: Entity<TextInput>,
    draft: String,
    _subscriptions: Vec<Subscription>,
}

/// The part of the editor for the tab `Subtitles` of the right panel.
pub struct SubtitlesPart {
    model: Entity<AppModel>,
    _app: Entity<AppView>,
    state: Entity<EditorState>,
    list_focus: FocusHandle,
    scroll: ScrollHandle,
    /// The scroll of the whole tab, when its box is lower than its content.
    tab_scroll: ScrollHandle,
    name: Entity<SpeakerName>,
    highlight: Entity<ColorControl>,
    color: Entity<ColorControl>,
    typing: Option<Typing>,
    /// The font families of Windows, read when the tab first shows.
    fonts: Vec<SharedString>,
    fonts_read: bool,
    /// The subtitles jobs of this clip whose end the part took.
    seen_jobs: HashSet<u64>,
    /// The last subtitles job of the clip that the tab shows: a change of another job draws
    /// nothing.
    shown_job: Option<QueuedExport>,
    /// The info bar `Game running` shows: a status with the same answer draws nothing.
    game: bool,
    /// The values of the config that the tab shows: the name of the owner and `Wait for
    /// game`.
    shown_config: (String, bool),
    /// A click on `Download` of the tab in this open of the clip ([`EditorState::opens`]): its
    /// job starts when the model is ready and the editor still shows the clip (spec section
    /// 18.5 rule 2).
    start_after_download: Option<u64>,
    /// A click on `Download` of the info bar `Voice model` in this open of the clip: the voice
    /// split starts when the model is ready and the editor still shows the clip (spec section
    /// 22.11).
    split_after_download: Option<u64>,
    /// The workspace `Subtitles` shows (the tab of a clip with subtitles): the voices are read
    /// each time it opens.
    in_workspace: bool,
    /// The `More` menu of the current speaker: its open state ([`EditorState::speaker_menu`]
    /// follows it).
    menu: MenuHandle,
    /// The `More` menu of the speaker shows the list `Merge into`.
    merge_open: bool,
    /// The write of the style into the config, 400 ms after the last change.
    style_write: StyleWrite,
    /// The count of the frames that the tab drew (a test reads it).
    draws: u64,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for SubtitlesPart {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| {
            let mut name = SpeakerName::new(1, "You", window, cx);
            name.set_large(true, cx);
            name
        });
        let palette = |swatches: Vec<(&'static str, &'static str)>| {
            swatches
                .into_iter()
                .map(|(name, hex)| (SharedString::from(name), SharedString::from(hex)))
                .collect::<Vec<_>>()
        };
        let highlight = cx.new(|cx| {
            ColorControl::new(
                "highlight",
                "Highlight",
                "Highlight",
                palette(PALETTE.to_vec()),
                fn8_types::edit::DEFAULT_SUBTITLE_HIGHLIGHT,
                window,
                cx,
            )
        });
        let color = cx.new(|cx| {
            ColorControl::new(
                "speaker-color",
                "Color",
                "Color",
                palette(speaker_swatches().collect()),
                fn8_types::edit::SPEAKER_COLORS[0],
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe_in(&state, window, Self::on_state),
            // The tab shows only the last subtitles job of its clip: a percent step of another
            // job draws nothing.
            AppModel::observe_in(&model, PartKind::Jobs, window, cx, |this, _, cx| {
                this.jobs_changed(cx);
                let job = this.job(cx).cloned();
                if job != this.shown_job {
                    this.shown_job = job;
                    cx.notify();
                }
            }),
            AppModel::observe_in(&model, PartKind::Models, window, cx, |this, _, cx| {
                this.models_changed(cx);
                cx.notify();
            }),
            // The tab shows the name of the owner and reads `Wait for game`: a write of another
            // value of the config draws nothing.
            AppModel::observe_in(&model, PartKind::Config, window, cx, |this, window, cx| {
                let shown = this.config_values(cx);
                if shown != this.shown_config {
                    this.shown_config = shown;
                    this.sync(window, cx);
                    cx.notify();
                }
            }),
            // Only the info bar `Game running` reads the status.
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| {
                let game = this.game_records(cx);
                if game != this.game {
                    this.game = game;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&name, window, Self::on_name),
            cx.subscribe(&highlight, |this, _, change: &ColorChange, cx| {
                this.change_style(
                    |style| style.highlight = change.hex.clone(),
                    change.key.clone(),
                    cx,
                );
            }),
            cx.subscribe(&color, |this, _, change: &ColorChange, cx| {
                let Some(speaker) = current_speaker(this.state.read(cx)) else {
                    return;
                };
                let change_of = SpeakerChange::Color {
                    speaker,
                    color: change.hex.clone(),
                };
                lines::change_speakers(&this.model, &this.state, change_of, change.key.clone(), cx)
                    .detach();
            }),
        ];
        let mut part = Self {
            model,
            _app: app,
            state,
            list_focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            tab_scroll: ScrollHandle::new(),
            name,
            highlight,
            color,
            typing: None,
            fonts: Vec::new(),
            fonts_read: false,
            seen_jobs: HashSet::new(),
            shown_job: None,
            game: false,
            shown_config: (String::new(), false),
            start_after_download: None,
            split_after_download: None,
            in_workspace: false,
            menu: MenuHandle::new(cx),
            merge_open: false,
            style_write: StyleWrite::default(),
            draws: 0,
            _subscriptions: subscriptions,
        };
        part.shown_job = part.job(cx).cloned();
        part.game = part.game_records(cx);
        part.shown_config = part.config_values(cx);
        part
    }
}

impl SubtitlesPart {
    /// The count of the frames that the tab drew.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The color control of the current speaker: a picture opens its wheel
    /// ([`ColorControl::open`]).
    pub fn speaker_color(&self) -> &Entity<ColorControl> {
        &self.color
    }

    /// The clip of the state while the editor shows it. The shell keeps this view after the
    /// user leaves the editor: `None` then, and no observer, task or reply acts.
    fn shown_clip(&self, cx: &App) -> Option<PathBuf> {
        let state = self.state.read(cx);
        if !state.shown() {
            return None;
        }
        state.path().cloned()
    }

    /// The values of the config that the tab shows: the name of the owner and `Wait for game`.
    fn config_values(&self, cx: &App) -> (String, bool) {
        let wait = self
            .model
            .read(cx)
            .config(cx)
            .is_some_and(|c| c.ui.wait_for_game);
        (own_name(&self.model, cx), wait)
    }

    /// A change of the shared state. The tab draws again only for a change of what it shows:
    /// a frame of the player, a seek, the lanes, the export and the caret draw nothing here.
    fn on_state(
        &mut self,
        _: &Entity<EditorState>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorEvent::Clip => {
                // Each value starts again; the ended jobs of the queue are older than this clip
                // of the editor, and a download of the clip before starts nothing here. The
                // list and the tab start at the top.
                self.shown_job = self.job(cx).cloned();
                self.typing = None;
                self.merge_open = false;
                self.menu.close(window, cx);
                self.close_wheels(window, cx);
                self.start_after_download = None;
                self.split_after_download = None;
                self.in_workspace = false;
                self.scroll.set_offset(point(px(0.0), px(0.0)));
                self.tab_scroll.set_offset(point(px(0.0), px(0.0)));
                // The card of the open sends `Clip` a second time: the jobs that ended since
                // the open stay not seen, and `Loaded` takes them.
                if self.state.read(cx).clip().is_none() {
                    self.seen_jobs = self
                        .model
                        .read(cx)
                        .jobs(cx)
                        .iter()
                        .filter(|job| {
                            !matches!(job.state, ExportState::Queued | ExportState::Running { .. })
                        })
                        .map(|job| job.id)
                        .collect();
                }
            }
            EditorEvent::Loaded => {
                // A job that ended before the stored edits came is taken now.
                self.shown_job = self.job(cx).cloned();
                self.jobs_changed(cx);
                self.workspace_changed(cx);
            }
            EditorEvent::Edits => {
                self.follow_words(cx);
                self.workspace_changed(cx);
            }
            EditorEvent::Workspace => self.workspace_changed(cx),
            EditorEvent::Editing => self.editing_changed(window, cx),
            EditorEvent::Selection => {
                self.reveal_selected(cx);
                if self.state.read(cx).speaker_menu() && self.merge_open {
                    self.merge_open = false;
                }
            }
            // The menu of the speaker follows the state: `More`, a right click on a lane
            // ([`lines::open_speaker_menu`]) and a close.
            EditorEvent::SpeakerMenu => {
                let state = self.state.read(cx);
                let open = state.speaker_menu();
                let opener = state.workspace() == Workspace::Subtitles
                    && state.in_workspace()
                    && current_speaker(state).is_some();
                if open && opener {
                    self.merge_open = false;
                    self.menu.open(window, cx);
                } else {
                    self.merge_open = false;
                    self.menu.close(window, cx);
                    if open {
                        self.state
                            .update(cx, |state, cx| state.set_speaker_menu(false, cx));
                    }
                }
            }
            EditorEvent::Order(EditorOrder::StartSubtitles) => {
                self.start_order(cx);
                return;
            }
            EditorEvent::Card
            | EditorEvent::Transcript
            | EditorEvent::Speaker
            | EditorEvent::LineFilter
            | EditorEvent::Rename
            | EditorEvent::Voices => {}
            EditorEvent::Moved { .. }
            | EditorEvent::Seek(_)
            | EditorEvent::Playing(_)
            | EditorEvent::Lanes
            | EditorEvent::Target
            | EditorEvent::QuickCut
            | EditorEvent::PreviewFont
            | EditorEvent::Caret
            | EditorEvent::Picture
            | EditorEvent::Versions
            | EditorEvent::Order(_) => return,
            // The user left the editor: the kept view stops each typing, menu, wheel and start
            // that waits, and the last style goes into the config. A late reply changes nothing
            // ([`still_open`]).
            EditorEvent::Left => {
                self.typing = None;
                self.merge_open = false;
                self.menu.close(window, cx);
                self.close_wheels(window, cx);
                // A name that the user types in the panel ends with its text, as at a blur.
                // With no typed name, a rename of the panel ends: the kept view must not find
                // it later and take the focus.
                let typed = {
                    let field = self.name.read(cx);
                    field
                        .typing()
                        .then(|| (field.number(), field.text(cx).to_string()))
                };
                self.name.update(cx, |field, cx| field.cancel(window, cx));
                if let Some((number, text)) = typed
                    && let Ok(number) = u8::try_from(number)
                {
                    lines::end_rename(&self.model, &self.state, number, Some(text), None, cx);
                } else if self
                    .state
                    .read(cx)
                    .rename()
                    .is_some_and(|rename| rename.place == RenamePlace::Panel)
                {
                    self.state
                        .update(cx, |state, cx| state.set_rename(None, cx));
                }
                self.start_after_download = None;
                self.split_after_download = None;
                self.style_write.write_now(&self.model, cx);
                return;
            }
        }
        if matches!(
            event,
            EditorEvent::Selection | EditorEvent::Speaker | EditorEvent::Edits
        ) {
            self.close_lost_menu(window, cx);
        }
        if matches!(
            event,
            EditorEvent::Clip
                | EditorEvent::Loaded
                | EditorEvent::Edits
                | EditorEvent::Selection
                | EditorEvent::Speaker
                | EditorEvent::Rename
                | EditorEvent::Voices
        ) {
            self.sync(window, cx);
        }
        cx.notify();
    }

    /// The speaker block went away (no selected line and no chosen speaker) while its `More`
    /// menu or its wheel was open: both close, so the next selected line opens neither.
    fn close_lost_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if current_speaker(state).is_some() {
            return;
        }
        if state.speaker_menu() || self.menu.is_open(cx) {
            self.merge_open = false;
            self.menu.close(window, cx);
            self.state
                .update(cx, |state, cx| state.set_speaker_menu(false, cx));
        }
        self.color
            .update(cx, |control, cx| control.close(false, window, cx));
    }

    /// The wheels of the highlight and of the speaker close (a clip change, a leave).
    fn close_wheels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for control in [&self.highlight, &self.color] {
            control.update(cx, |control, cx| control.close(false, window, cx));
        }
    }

    /// U on the tab `Export` of a clip with no subtitles (`toggleTab`): `Start`, unless a job of
    /// the clip waits or runs.
    fn start_order(&mut self, cx: &mut Context<Self>) {
        let has = self
            .state
            .read(cx)
            .edits()
            .is_some_and(|edits| edits.subtitles.is_some());
        if !has && !self.job_pending(cx) {
            self.start(cx);
        }
    }

    /// The controls of the speaker and of the style follow the edits and the state. A name
    /// that the user types for another speaker ends with the typed text before the field shows
    /// the new speaker (a press on a bar or on the picture selects the line before the field
    /// hears its blur).
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = own_name(&self.model, cx);
        let state = self.state.read(cx);
        let Some(subtitles) = subtitles_of(state) else {
            return;
        };
        let (highlight, line) = (
            subtitles.style.highlight.clone(),
            subtitles.style.kind == SubtitleKind::Line,
        );
        let speaker = current_speaker(state).and_then(|n| subtitles.speaker(n).cloned());
        let rename = state.rename();
        self.highlight.update(cx, |control, cx| {
            control.set_value(&highlight, window, cx);
            control.set_disabled(line, window, cx);
        });
        let Some(speaker) = speaker else {
            return;
        };
        let voices = self.state.read(cx).voices().to_vec();
        let name = speaker.label(&own);
        let typing =
            rename.is_some_and(|r| r.place == RenamePlace::Panel && r.speaker == speaker.number);
        self.color.update(cx, |control, cx| {
            control.set_value(&speaker.color, window, cx);
            control.set_hex_name(format!("Color of {name}"), cx);
        });
        let typed = {
            let field = self.name.read(cx);
            (field.typing() && field.number() != u32::from(speaker.number))
                .then(|| (field.number(), field.text(cx).to_string()))
        };
        self.name.update(cx, |field, cx| {
            field.set_number(u32::from(speaker.number), window, cx);
            field.set_label(name.clone(), cx);
            field.set_voices(voices, speaker.not_voices.clone(), cx);
            if typing && !field.typing() {
                field.start(window, cx);
            } else if !typing && field.typing() {
                field.cancel(window, cx);
            }
        });
        if let Some((number, text)) = typed
            && let Ok(number) = u8::try_from(number)
        {
            lines::end_rename(&self.model, &self.state, number, Some(text), None, cx);
        }
    }

    /// An event of the name in the panel: it is the name of the speaker of the field, also
    /// when the panel shows another speaker by now.
    fn on_name(
        &mut self,
        _: &Entity<SpeakerName>,
        event: &SpeakerNameEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(number) = u8::try_from(self.name.read(cx).number()) else {
            return;
        };
        match event {
            // A click on the name in the panel selects nothing more (`onselect={() => {}}`).
            SpeakerNameEvent::Select => {}
            SpeakerNameEvent::Start => {
                lines::start_rename(&self.state, RenamePlace::Panel, cx);
            }
            SpeakerNameEvent::End(name) => {
                let name = name.as_ref().map(ToString::to_string);
                lines::end_rename(&self.model, &self.state, number, name, None, cx);
            }
            SpeakerNameEvent::Take(voice) => {
                lines::end_rename(
                    &self.model,
                    &self.state,
                    number,
                    None,
                    Some(voice.clone()),
                    cx,
                );
            }
        }
    }

    /// The tab `Subtitles` opened: the fonts of Windows (the first time). The workspace opened
    /// (the tab of a clip with subtitles, also when the lines arrive while the tab shows): the
    /// voices that fn8 remembers (`Editor.svelte` line 1533).
    fn workspace_changed(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (tab, workspace) = (
            state.workspace() == Workspace::Subtitles,
            state.in_workspace(),
        );
        let opened = workspace && !self.in_workspace;
        self.in_workspace = workspace;
        if tab && !self.fonts_read {
            self.fonts_read = true;
            let task = self.model.read(cx).call(cx, |app| app.font_families());
            cx.spawn(async move |this, cx| match task.await {
                Ok(fonts) => {
                    let names = fonts.into_iter().map(|f| f.name.into()).collect();
                    this.update(cx, |this, cx| {
                        this.fonts = names;
                        cx.notify();
                    })
                    .ok();
                }
                Err(error) => tracing::warn!("cannot read the fonts: {error}"),
            })
            .detach();
        }
        if opened {
            lines::read_voices(&self.model, &self.state, cx);
        }
    }

    /// The typing of the selected line starts (a field with its words) or ends (a line with no
    /// words goes away, spec section 18.9 rule 2).
    fn editing_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let editing = state.editing();
        let line = selected_line(state);
        let words = line
            .and_then(|i| subtitles_of(state)?.lines.get(i))
            .map(|l| l.text());
        match (editing, line, words) {
            (true, Some(line), Some(words)) => {
                if self.typing.as_ref().is_some_and(|t| t.line == line) {
                    return;
                }
                if self.state.read(cx).workspace() != Workspace::Subtitles {
                    self.state.update(cx, |state, cx| {
                        state.set_workspace(Workspace::Subtitles, cx);
                    });
                }
                self.start_typing(line, words, window, cx);
            }
            _ => {
                let Some(typing) = self.typing.take() else {
                    return;
                };
                self.state
                    .update(cx, |state, cx| state.set_caret_word(None, cx));
                if typing.draft.trim().is_empty() {
                    self.state.update(cx, |state, cx| {
                        let next = state
                            .edits()
                            .and_then(|e| fn8_view::subtitles::remove_line(e, typing.line));
                        if state.commit(next, None, cx) {
                            let selection = match state.selection() {
                                Selection::Line(i) if i == typing.line => Selection::None,
                                Selection::Line(i) if i > typing.line => Selection::Line(i - 1),
                                other => other,
                            };
                            state.select(selection, cx);
                        }
                    });
                }
                if typing.input.read(cx).focus_handle(cx).is_focused(window) {
                    window.focus(&self.list_focus, cx);
                }
            }
        }
    }

    /// Show a field with the words of line `line`, with the focus and the caret at the end.
    fn start_typing(
        &mut self,
        line: usize,
        words: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(format!("Words of line {}", line + 1), cx);
            input.set_look(InputLook::Line, cx);
            input.set_text(words.clone(), cx);
            input
        });
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
                TextInputEvent::Changed(text) => this.typed(text.to_string(), cx),
                TextInputEvent::Submitted(_)
                | TextInputEvent::Cancelled
                | TextInputEvent::Blurred(_) => {
                    this.state
                        .update(cx, |state, cx| state.set_editing(false, cx));
                }
            }),
            // The caret moves: the place of `Split` follows (`oncaret`).
            cx.observe(&input, |this, input, cx| {
                let input = input.read(cx);
                let word = words_before(input.text(), input.selection().start);
                this.state
                    .update(cx, |state, cx| state.set_caret_word(Some(word), cx));
            }),
        ];
        let caret = words.split_whitespace().count();
        window.focus(&input.read(cx).focus_handle(cx), cx);
        self.state
            .update(cx, |state, cx| state.set_caret_word(Some(caret), cx));
        self.typing = Some(Typing {
            line,
            input,
            draft: words,
            _subscriptions: subscriptions,
        });
    }

    /// The words of the typed line changed: each change shows on the picture at once.
    fn typed(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.as_mut() else {
            return;
        };
        typing.draft = text.clone();
        let line = typing.line;
        if text.trim().is_empty() {
            return;
        }
        self.state.update(cx, |state, cx| {
            let next = state.edits().and_then(|e| set_words(e, line, &text));
            state.commit(next, Some(&format!("words-{line}")), cx);
        });
    }

    /// The keys of the typing (spec section 18.9): Shift+Enter splits at the caret, Up and Down
    /// go to the next line of the list and keep the typing (spec section 18.9 rule 1; Svelte
    /// ends it there). A typed line with no words goes away on that path. The typed line is a
    /// [`KEY_CAPTURE`] context, as `onTypingKey` stops each key: Ctrl+Enter ends the typing,
    /// Ctrl+S and Ctrl+Shift+S do nothing, and Tab moves the focus (the typing ends at the
    /// blur).
    fn typing_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control && !modifiers.alt && event.keystroke.key == "enter" {
            cx.stop_propagation();
            self.state
                .update(cx, |state, cx| state.set_editing(false, cx));
            return;
        }
        let shift = modifiers.shift;
        match key(event) {
            // The actions of the kit: they also scroll the next control into view.
            Some("tab") => {
                cx.stop_propagation();
                if shift {
                    window.dispatch_action(Box::new(FocusPrev), cx);
                } else {
                    window.dispatch_action(Box::new(FocusNext), cx);
                }
            }
            Some("enter") if shift => {
                cx.stop_propagation();
                let at = self.state.read(cx).caret_word();
                lines::split_selected_line(&self.model, &self.state, at, true, cx);
            }
            Some(arrow @ ("up" | "down")) if !shift => {
                cx.stop_propagation();
                let Some(mut next) = self.step(if arrow == "down" { 1 } else { -1 }, cx) else {
                    return;
                };
                if let Some(typing) = self.typing.take_if(|t| t.draft.trim().is_empty()) {
                    self.state.update(cx, |state, cx| {
                        let gone = state.edits().and_then(|e| remove_line(e, typing.line));
                        if state.commit(gone, None, cx) && next > typing.line {
                            next -= 1;
                        }
                    });
                }
                lines::select_line(&self.state, next, cx);
                self.state
                    .update(cx, |state, cx| state.set_editing(true, cx));
            }
            _ => {}
        }
    }

    /// Backspace at the start of the typed line joins it with the line before of its speaker;
    /// Delete at its end joins the next line (spec section 18.9). The field shows the joined
    /// words ([`Self::follow_words`]). An emptied field joins nothing: its line still has its
    /// old words, which the join would bring back.
    fn edge_key(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some(typing) = self.typing.as_ref() else {
            return false;
        };
        if typing.draft.trim().is_empty() {
            return false;
        }
        let input = typing.input.read(cx);
        let selection = input.selection();
        let len = input.text().len();
        let subtitles = subtitles_of(self.state.read(cx));
        let line = typing.line;
        let target = if forward {
            (selection.start == len && selection.end == len)
                .then(|| next_of_speaker(subtitles, line).map(|_| line))
                .flatten()
        } else {
            (selection.start == 0 && selection.end == 0)
                .then(|| previous_of_speaker(subtitles, line))
                .flatten()
        };
        let Some(target) = target else {
            return false;
        };
        lines::join_line(&self.state, target, cx);
        true
    }

    /// The words of the typed line changed outside the field (a join with Delete or `Join`, an
    /// undo): the field and its draft show the new words, with the caret at the end, as the
    /// `value` of the Svelte field does. A change that the typing made itself changes nothing,
    /// and neither does an empty field (its line keeps its words until the typing ends).
    fn follow_words(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.typing.as_ref().map(|t| t.line) else {
            return;
        };
        let Some(words) = subtitles_of(self.state.read(cx))
            .and_then(|s| s.lines.get(at))
            .map(|l| l.text())
        else {
            return;
        };
        let Some(typing) = self.typing.as_mut() else {
            return;
        };
        let typed = typing
            .draft
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if typed.is_empty() || typed == words {
            return;
        }
        typing.draft = words.clone();
        typing
            .input
            .update(cx, |input, cx| input.set_text(words, cx));
    }

    /// The line before (`-1`) or after (`1`) the selected line in the list of the filter
    /// (`step`); with no selection, the first line of the list.
    fn step(&self, direction: isize, cx: &App) -> Option<usize> {
        let state = self.state.read(cx);
        let shown = filtered_lines(subtitles_of(state), state.line_filter());
        let Some(selected) = selected_line(state) else {
            return shown.first().copied();
        };
        let Some(at) = shown.iter().position(|&i| i == selected) else {
            return shown.first().copied();
        };
        at.checked_add_signed(direction)
            .and_then(|at| shown.get(at).copied())
    }

    /// The list scrolls to the selected line.
    fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(selected) = selected_line(state) else {
            return;
        };
        let shown = filtered_lines(subtitles_of(state), state.line_filter());
        if let Some(at) = shown.iter().position(|&i| i == selected) {
            self.scroll.scroll_to_item(at);
        }
    }

    /// The list is 1 Tab stop: Up and Down select, Enter starts the typing.
    fn list_key(&mut self, event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.read(cx).editing() {
            return;
        }
        match key(event) {
            Some(arrow @ ("up" | "down")) => {
                cx.stop_propagation();
                if let Some(next) = self.step(if arrow == "down" { 1 } else { -1 }, cx) {
                    lines::select_line(&self.state, next, cx);
                }
            }
            Some("enter") if selected_line(self.state.read(cx)).is_some() => {
                cx.stop_propagation();
                self.state
                    .update(cx, |state, cx| state.set_editing(true, cx));
            }
            _ => {}
        }
    }

    /// A change of the style (`changeStyle`): it applies to this clip at once, and it is the
    /// style of the next new subtitles (`ui.subtitle_style`, spec section 18.8 rule 8), which
    /// the config gets 400 ms after the last change.
    fn change_style(
        &mut self,
        patch: impl FnOnce(&mut SubtitleStyle),
        key: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(style) = lines::change_style(&self.state, patch, key.as_deref(), cx) {
            self.style_write.remember(
                &self.model,
                style,
                |this: &mut Self| &mut this.style_write,
                cx,
            );
        }
    }

    /// The last subtitles job of the clip (`subJob`).
    fn job<'a>(&self, cx: &'a App) -> Option<&'a QueuedExport> {
        let path = self.state.read(cx).path()?;
        self.model
            .read(cx)
            .jobs(cx)
            .iter()
            .rev()
            .find(|job| job.kind != JobKind::Export && &job.clip_path == path)
    }

    /// A subtitles job of the clip waits or runs.
    fn job_pending(&self, cx: &App) -> bool {
        self.job(cx).is_some_and(|job| {
            matches!(job.state, ExportState::Queued | ExportState::Running { .. })
        })
    }

    /// The end of a subtitles job of the clip (spec sections 18.5 rule 5 and 22.11): the
    /// transcript, and the lines that the job wrote. The store waits while the part reads them,
    /// so a store of the editor never replaces the lines of the job. A `Split voices` job wrote
    /// new speakers into the lines of the edits: they come back as 1 undo step.
    ///
    /// Only while the editor shows the clip: the kept view of a left editor takes no job end
    /// (the next open reads the clip again), and a job that ends before the stored edits came
    /// waits for them ([`EditorEvent::Loaded`]).
    fn jobs_changed(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown_clip(cx) else {
            return;
        };
        if self.state.read(cx).edits().is_none() {
            return;
        }
        let Some(job) = self.job(cx).cloned() else {
            return;
        };
        if matches!(job.state, ExportState::Queued | ExportState::Running { .. })
            || !self.seen_jobs.insert(job.id)
        {
            return;
        }
        let ExportState::Transcribed { written, .. } = job.state else {
            return;
        };
        let split = job.kind == JobKind::SplitVoices;
        if written {
            self.state.update(cx, |state, _| state.hold_store(true));
        }
        let read = shown.clone();
        let open = self.state.read(cx).opens();
        let task = self.model.read(cx).call(cx, move |app| {
            let transcript = app.clip_transcript(&read);
            let stored = written.then(|| app.get_clip_edits(&read));
            (transcript, stored)
        });
        cx.spawn(async move |this, cx| {
            let (transcript, stored) = task.await;
            this.update(cx, |this, cx| {
                // A late reply (another open, or the user left) changes nothing. The hold of a
                // left clip stays until the next open, which drops the change that waits, so
                // older edits never replace the lines of the job. `Keep` changes the path and
                // not the open: its reply still ends the hold.
                if this.shown_clip(cx).is_none() || this.state.read(cx).opens() != open {
                    return;
                }
                this.state.update(cx, |state, cx| {
                    match transcript {
                        Ok(transcript) => state.set_transcript(transcript, cx),
                        Err(error) => tracing::warn!("cannot read the transcript: {error}"),
                    }
                    let subtitles = match stored {
                        Some(Ok(stored)) => stored.and_then(|edits| edits.subtitles),
                        Some(Err(error)) => {
                            tracing::warn!("cannot read the stored edits: {error}");
                            None
                        }
                        None => None,
                    };
                    if let (Some(subtitles), Some(edits)) = (subtitles, state.edits().cloned())
                        && (split || edits.subtitles.is_none())
                    {
                        state.commit(Some(with_subtitles(&edits, Some(subtitles))), None, cx);
                        state.select(Selection::None, cx);
                        state.choose_speaker(None, cx);
                    }
                    state.hold_store(false);
                });
            })
            .ok();
        })
        .detach();
    }

    /// A download that the user started here ended: the job of the clip or the voice split
    /// starts with no second click, if the editor still shows that clip (spec section 18.5
    /// rule 2).
    fn models_changed(&mut self, cx: &mut Context<Self>) {
        let models = self.model.read(cx).models(cx);
        let shown = self.shown_clip(cx).is_some();
        let open = Some(self.state.read(cx).opens());
        if self.start_after_download.is_some()
            && !matches!(models.speech, Some(ModelState::Downloading { .. }))
        {
            let clicked = self.start_after_download.take();
            let has = self
                .state
                .read(cx)
                .edits()
                .is_some_and(|e| e.subtitles.is_some());
            if matches!(models.speech, Some(ModelState::Ready { .. }))
                && !has
                && shown
                && clicked == open
            {
                self.start(cx);
            }
        }
        if self.split_after_download.is_some()
            && !matches!(models.voice, Some(ModelState::Downloading { .. }))
        {
            let clicked = self.split_after_download.take();
            if matches!(models.voice, Some(ModelState::Ready { .. })) && shown && clicked == open {
                self.split_voices(cx);
            }
        }
    }

    /// The voice tracks of the clip.
    fn voices(&self, cx: &App) -> Vec<VoiceTrack> {
        self.state
            .read(cx)
            .clip()
            .map(voices_of)
            .unwrap_or_default()
    }

    /// `Start` (U, spec section 18.4): the lines of the stored transcript at once, or a job of
    /// the queue. The edits go to the disk first, so the job keeps them. A reply that comes
    /// after the user left the clip changes nothing and shows nothing.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let ready = matches!(
            self.model.read(cx).models(cx).speech,
            Some(ModelState::Ready { .. })
        );
        let Some(path) = self.state.read(cx).path().cloned() else {
            return;
        };
        if !ready || self.voices(cx).is_empty() {
            return;
        }
        let flush = self.state.update(cx, |state, cx| state.flush(cx));
        let open = self.state.read(cx).opens();
        let model = self.model.clone();
        cx.spawn(async move |this, cx| {
            let answer = match flush.await {
                Ok(()) => {
                    let request = fn8_ui::types::SubtitlesRequest {
                        clip_path: path.clone(),
                    };
                    model
                        .read_with(cx, |model, cx| {
                            model.call(cx, move |app| app.start_subtitles(request))
                        })
                        .await
                }
                Err(error) => Err(error),
            };
            match answer {
                Ok(SubtitlesStart::Transcript { edits: stored }) => {
                    this.update(cx, |this, cx| {
                        if !still_open(this.state.read(cx), open) {
                            return;
                        }
                        this.state.update(cx, |state, cx| {
                            if let (Some(subtitles), Some(edits)) =
                                (stored.subtitles, state.edits().cloned())
                                && edits.subtitles.is_none()
                            {
                                state.commit(
                                    Some(with_subtitles(&edits, Some(subtitles))),
                                    None,
                                    cx,
                                );
                            }
                        });
                    })
                    .ok();
                }
                Ok(SubtitlesStart::Queued { .. }) => {}
                Err(error) => {
                    tracing::warn!("cannot start the subtitles: {error}");
                    fail_snack(&this, &model, open, cx);
                }
            }
        })
        .detach();
    }

    /// `Download` of the tab: the model, then the job of this clip with no second click. The
    /// model takes the state of the reply unless a newer event of the model came
    /// ([`AppModel::model_action`]).
    fn download(&mut self, cx: &mut Context<Self>) {
        self.download_model(ModelKind::Speech, cx);
    }

    /// `Download` of the info bar `Voice model`: the model, then the voice split.
    fn download_voice(&mut self, cx: &mut Context<Self>) {
        self.download_model(ModelKind::Voice, cx);
    }

    /// The download of model `which` for the clip of the state; the start after it waits for
    /// the end of the download ([`Self::models_changed`]).
    fn download_model(&mut self, which: ModelKind, cx: &mut Context<Self>) {
        if self.state.read(cx).path().is_none() {
            return;
        }
        let open = self.state.read(cx).opens();
        let task = self.model.update(cx, |model, cx| match which {
            ModelKind::Speech => {
                model.model_action(which, cx, |app| Ok(app.download_subtitle_model()))
            }
            ModelKind::Voice => model.model_action(which, cx, |app| Ok(app.download_voice_model())),
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                tracing::warn!("cannot download the model: {error}");
                return;
            }
            this.update(cx, |this, cx| {
                // Another clip opened or the user left while the call ran: nothing starts.
                if !still_open(this.state.read(cx), open) {
                    return;
                }
                match which {
                    ModelKind::Speech => this.start_after_download = Some(open),
                    ModelKind::Voice => this.split_after_download = Some(open),
                }
                this.models_changed(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `Split voices` can start: the clip has a `Discord` or `Mix` track, no job of the clip
    /// waits or runs, the voice model is ready, and the transcript has lines.
    fn can_split_voices(&self, cx: &App) -> bool {
        let voices = self.voices(cx);
        let track = voices.contains(&VoiceTrack::Discord) || voices.contains(&VoiceTrack::Mix);
        track
            && !self.job_pending(cx)
            && matches!(
                self.model.read(cx).models(cx).voice,
                Some(ModelState::Ready { .. })
            )
            && self
                .state
                .read(cx)
                .transcript()
                .is_some_and(|t| !t.lines.is_empty())
    }

    /// `Split voices` (spec section 22.11 rule 3): the voice split of this clip again, as a job
    /// of the queue. The edits go to the disk first. A failure after the user left the clip
    /// shows nothing.
    pub fn split_voices(&mut self, cx: &mut Context<Self>) {
        if !self.can_split_voices(cx) {
            return;
        }
        let Some(path) = self.state.read(cx).path().cloned() else {
            return;
        };
        let flush = self.state.update(cx, |state, cx| state.flush(cx));
        let open = self.state.read(cx).opens();
        let model = self.model.clone();
        cx.spawn(async move |this, cx| {
            let result = match flush.await {
                Ok(()) => {
                    let request = fn8_ui::types::SubtitlesRequest { clip_path: path };
                    model
                        .read_with(cx, |model, cx| {
                            model.call(cx, move |app| app.split_voices(request))
                        })
                        .await
                }
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                tracing::warn!("cannot split the voices: {error}");
                fail_snack(&this, &model, open, cx);
            }
        })
        .detach();
    }

    /// `Cancel` of the job of the clip.
    fn cancel_job(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.job(cx).map(|job| job.id) {
            self.model
                .read(cx)
                .call(cx, move |app| app.cancel_export_job(id))
                .detach();
        }
    }
}

/// The snackbar `Subtitles failed` of a failed call of the open `open`, while the editor still
/// shows that open (a failure after the user left shows nothing on another screen).
fn fail_snack(
    this: &WeakEntity<SubtitlesPart>,
    model: &Entity<AppModel>,
    open: u64,
    cx: &mut AsyncApp,
) {
    let shows = this
        .read_with(cx, |this, cx| still_open(this.state.read(cx), open))
        .unwrap_or(false);
    if shows {
        model.update(cx, |model, cx| {
            model.show_snack(Snack::new(Some(IconName::Cross), "Subtitles failed"), cx);
        });
    }
}

// The drawing of each state.
impl SubtitlesPart {
    /// The box of a job or a download (`jobBox`): the name, the percent, the bar and the data.
    fn job_box(
        &self,
        name: &str,
        percent: u64,
        detail: String,
        aria: &str,
        estimate: bool,
        cx: &App,
    ) -> AnyElement {
        let c = theme(cx).colors;
        let figure = format!("{}{percent}%", if estimate { "~" } else { "" });
        let mut bar = ProgressBar::new(
            "sub-progress",
            SharedString::from(aria.to_owned()),
            percent as f64,
        );
        bar = bar.my(px(size::SPACE_1));
        div()
            .id("sub-job")
            .role(Role::Status)
            .flex()
            .flex_col()
            .gap(px(size::SPACE_1))
            .child(label("sub-job-name", name, cx))
            .child(
                div()
                    .id("sub-figure")
                    .type_style(font::DISPLAY)
                    .when(estimate, |el| {
                        el.tooltip(|_, cx| {
                            crate::kit::tip_view(
                                "An estimate: the voice split gives no exact progress".into(),
                                cx,
                            )
                        })
                    })
                    .child(data("sub-percent", figure)),
            )
            .child(bar)
            .child(
                div()
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(data("sub-data", detail)),
            )
            .into_any_element()
    }

    /// The actions at the bottom of the panel: 1 large button with its help.
    fn actions(&self, button: Button, help: Option<Help>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(size::SPACE_2))
            .mt_auto()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(div().flex_1().child(button.size(ButtonSize::Large).block()))
                    .children(help),
            )
            .into_any_element()
    }

    fn cancel_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
        run: fn(&mut Self, &mut Context<Self>),
    ) -> Button {
        Button::new(id, "Cancel").on_click(cx.listener(move |this, _, _, cx| run(this, cx)))
    }

    /// The states with no subtitles (spec section 18.5).
    fn draw_empty(&mut self, tab: TabState, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme(cx).colors;
        let models = self.model.read(cx).models(cx);
        let old_clip = self.old_clip(cx);
        let mut out = Vec::new();
        match tab {
            TabState::Model => {
                let speech = models.speech;
                let (_, total) = speech.as_ref().map(model_bytes).unwrap_or((0, 0));
                let size = gb(total);
                out.push(
                    div()
                        .id("sub-model")
                        .role(Role::Status)
                        .flex()
                        .flex_col()
                        .gap(px(size::SPACE_1))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(size::SPACE_2))
                                .child(label("sub-model-label", "Model", cx))
                                .child(
                                    Help::new(
                                        "sub-model-help",
                                        "Model",
                                        format!(
                                            "The speech model is a file of {size} GB that fn8 downloads once and then uses with no network."
                                        ),
                                    )
                                    .end(),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(px(size::SPACE_2))
                                .child(div().type_style(font::DISPLAY).child(data("sub-model-size", size)))
                                .child(
                                    div()
                                        .pb(px(6.0))
                                        .text_color(c.text_secondary)
                                        .type_style(font::SUBTITLE)
                                        .font_weight(FontWeight::NORMAL)
                                        .child(data("sub-model-unit", "GB")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(size::SPACE_2))
                                .h(px(20.0))
                                .text_color(c.text_secondary)
                                .child(Mark::new("sub-model-mark", MarkKind::Info))
                                .child(text("sub-model-state", "Not downloaded")),
                        )
                        .into_any_element(),
                );
                if let Some(ModelState::Failed {
                    reason, disk_bytes, ..
                }) = speech
                {
                    let tip = if reason == fn8_subtitles::DownloadFailure::DiskFull {
                        format!(
                            "The disk has less than {} GB free, so make room and try again.",
                            gb(disk_bytes)
                        )
                    } else {
                        failed_tip(reason).to_owned()
                    };
                    out.push(
                        InfoBar::new("sub-download-failed", MarkKind::Error, "Download failed")
                            .tip(tip)
                            .action(
                                Button::new("sub-retry-download", "Retry")
                                    .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                            )
                            .into_any_element(),
                    );
                }
                out.push(
                    self.actions(
                        Button::new("sub-download", "Download")
                            .kind(ButtonKind::Primary)
                            .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                        Some(
                            Help::new("sub-download-help", "Download", TIP_DOWNLOAD)
                                .end()
                                .up(),
                        ),
                    ),
                );
            }
            TabState::Download => {
                let speech = models.speech.unwrap_or(ModelState::None {
                    download_bytes: 0,
                    disk_bytes: 0,
                });
                let (done, total) = model_bytes(&speech);
                let detail = format!(
                    "{}/{} MB",
                    (done as f64 / 1e6).round(),
                    (total as f64 / 1e6).round()
                );
                out.push(self.job_box(
                    "Downloading",
                    download_percent(&speech),
                    detail,
                    "Download progress",
                    false,
                    cx,
                ));
                let cancel = Button::new("sub-cancel-download", "Cancel").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.model
                            .read(cx)
                            .call(cx, |app| app.cancel_subtitle_model_download())
                            .detach();
                    },
                ));
                out.push(self.actions(cancel, None));
            }
            TabState::Running => {
                let voice_text = self
                    .voices(cx)
                    .into_iter()
                    .map(track_name)
                    .collect::<Vec<_>>()
                    .join(" · ");
                if let Some(ExportState::Running {
                    done_ms,
                    total_ms,
                    step,
                }) = self.job(cx).map(|j| j.state.clone())
                {
                    let percent = if total_ms > 0 {
                        (f64::from(done_ms) / f64::from(total_ms) * 100.0).round() as u64
                    } else {
                        0
                    };
                    let tenth = |ms: u32| format!("{:.1}", f64::from(ms) / 1000.0);
                    let element = match step {
                        Some(part) if part.step == fn8_subtitles::JobStep::Splitting => self
                            .job_box(
                                "Splitting voices",
                                percent,
                                format!(
                                    "~{}/{} s · {}",
                                    tenth(part.done_ms),
                                    tenth(part.total_ms),
                                    track_name(part.track)
                                ),
                                "Subtitles progress",
                                true,
                                cx,
                            ),
                        Some(part) => self.job_box(
                            "Transcribing",
                            percent,
                            format!(
                                "{}/{} s · {}",
                                tenth(part.done_ms),
                                tenth(part.total_ms),
                                track_name(part.track)
                            ),
                            "Subtitles progress",
                            false,
                            cx,
                        ),
                        None => self.job_box(
                            "Transcribing",
                            percent,
                            format!("{}/{} s · {voice_text}", tenth(done_ms), tenth(total_ms)),
                            "Subtitles progress",
                            false,
                            cx,
                        ),
                    };
                    out.push(element);
                }
                if self.game_records(cx) {
                    out.push(
                        InfoBar::new("sub-game", MarkKind::Warning, "Game running")
                            .tip(TIP_GAME_RUNNING)
                            .into_any_element(),
                    );
                }
                out.push(self.actions(
                    self.cancel_button("sub-cancel-job", cx, Self::cancel_job),
                    None,
                ));
            }
            TabState::Queued => {
                out.push(
                    div()
                        .id("sub-queued")
                        .role(Role::Status)
                        .flex()
                        .flex_col()
                        .gap(px(size::SPACE_1))
                        .child(label("sub-queued-label", "Subtitles", cx))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(size::SPACE_2))
                                .h(px(20.0))
                                .text_color(c.text_secondary)
                                .child(Mark::new("sub-queued-mark", MarkKind::Wait))
                                .child(text("sub-queued-state", "Queued")),
                        )
                        .into_any_element(),
                );
                out.push(self.actions(
                    self.cancel_button("sub-cancel-job", cx, Self::cancel_job),
                    None,
                ));
            }
            _ => {
                let bar = match tab {
                    TabState::NoVoice => {
                        InfoBar::new("sub-info", MarkKind::Info, "No voice track").tip(TIP_NO_VOICE)
                    }
                    TabState::Failed => {
                        InfoBar::new("sub-info", MarkKind::Error, "Subtitles failed")
                            .tip(SUBTITLES_FAILED)
                            .action(
                                Button::new("sub-retry", "Retry")
                                    .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
                            )
                    }
                    TabState::NoSpeech => InfoBar::new("sub-info", MarkKind::Info, "No speech")
                        .tip(if old_clip {
                            "fn8 found no speech in the mixed sound of this clip."
                        } else {
                            "fn8 found no speech in the Mic and Discord tracks of this clip."
                        }),
                    _ => InfoBar::new("sub-info", MarkKind::Info, "No subtitles"),
                };
                out.push(bar.into_any_element());
                let tip = if old_clip {
                    "Start makes subtitles from the mixed sound of this clip on this PC, and no sound leaves it."
                } else {
                    "Start makes subtitles from the Mic and Discord tracks on this PC, and no sound leaves it."
                };
                out.push(
                    self.actions(
                        Button::new("sub-start", "Start")
                            .kind(ButtonKind::Primary)
                            .hint("U")
                            .disabled(tab == TabState::NoVoice)
                            .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
                        Some(Help::new("sub-start-help", "Start", tip).end().up()),
                    ),
                );
            }
        }
        out
    }

    /// An old clip: no tracks file, the lines come from the mixed sound (`oldClip`).
    fn old_clip(&self, cx: &App) -> bool {
        self.state
            .read(cx)
            .clip()
            .is_some_and(|clip| clip.tracks.is_empty())
    }

    /// A game records and a job of the editor runs: the info bar `Game running`.
    fn game_records(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        let wait = model.config(cx).is_some_and(|c| c.ui.wait_for_game);
        model.status(cx).flatten().is_some_and(|status| {
            matches!(
                status.state,
                fn8_types::events::RecorderState::Buffering
                    | fn8_types::events::RecorderState::Saving
            ) && status.game.is_some()
        }) && !wait
    }

    /// The workspace: the style, the speaker, the info bars and the list of the lines. The
    /// subtitles are read from the state in place: a draw copies no line.
    fn draw_done(&self, this: &Entity<Self>, window: &Window, cx: &App) -> Vec<AnyElement> {
        let own = own_name(&self.model, cx);
        let state = self.state.read(cx);
        let Some(subtitles) = subtitles_of(state) else {
            return Vec::new();
        };
        let mut out = vec![self.draw_style(this, subtitles, cx)];
        if let Some(number) = current_speaker(state)
            && let Some(block) = self.draw_speaker(this, subtitles, number, &own, cx)
        {
            out.push(block);
        }
        out.extend(self.draw_split_bars(this, subtitles, cx));
        out.push(self.draw_head(this, subtitles, &own, cx));
        out.push(self.draw_list(this, subtitles, &own, window, cx));
        out
    }

    /// The style (`.sub-style`): Style, Size, Font, Highlight and Position.
    fn draw_style(&self, this: &Entity<Self>, subtitles: &Subtitles, cx: &App) -> AnyElement {
        let style = &subtitles.style;
        let position = style.block_position();
        let font = SharedString::from(style.font.clone());
        let listed = self.fonts.contains(&font);
        let missing = !self.fonts.is_empty() && !listed;
        // The fonts of Windows, with the font of the style and the default font before them
        // when Windows has none of that name (`fontOptions`). The names are shared, not copied.
        let has_default = style.font == DEFAULT_SUBTITLE_FONT
            || self
                .fonts
                .iter()
                .any(|f| f.as_ref() == DEFAULT_SUBTITLE_FONT);
        let mut options: Vec<(SharedString, SharedString)> =
            Vec::with_capacity(self.fonts.len() + 2);
        if !has_default {
            let default = SharedString::new_static(DEFAULT_SUBTITLE_FONT);
            options.push((default.clone(), default));
        }
        if !listed {
            options.push((font.clone(), font.clone()));
        }
        options.extend(self.fonts.iter().map(|name| (name.clone(), name.clone())));
        let kind = Segmented::new(
            "sub-kind",
            "Style",
            vec![
                Segment::new(SubtitleKind::Line, "Line"),
                Segment::new(SubtitleKind::Pop, "Word pop"),
            ],
            Some(style.kind),
        )
        .on_change({
            let this = this.clone();
            move |kind, _, cx| {
                let kind = *kind;
                this.update(cx, |this, cx| {
                    this.change_style(|s| s.kind = kind, None, cx)
                });
            }
        });
        let size_control = Segmented::new(
            "sub-size",
            "Size",
            vec![
                Segment::new(SubtitleSize::S, "S"),
                Segment::new(SubtitleSize::M, "M"),
                Segment::new(SubtitleSize::L, "L"),
            ],
            Some(style.size),
        )
        .on_change({
            let this = this.clone();
            move |size, _, cx| {
                let size = *size;
                this.update(cx, |this, cx| {
                    this.change_style(|s| s.size = size, None, cx)
                });
            }
        });
        let state = self.state.clone();
        let fonts = Select::new("sub-font", "Font", options, font)
            .end()
            .list()
            .on_preview(move |font: &Option<SharedString>, _, cx| {
                let font = font.as_ref().map(ToString::to_string);
                state.update(cx, |state, cx| state.set_preview_font(font, cx));
            })
            .on_change({
                let this = this.clone();
                move |font: &SharedString, _, cx| {
                    let font = font.to_string();
                    this.update(cx, |this, cx| {
                        this.change_style(|s| s.font = font, None, cx)
                    });
                }
            });
        // The mark `Missing` of the kit stands before the select (`.sub-control`).
        let missing_mark = missing.then(|| {
            div()
                .id("sub-font-missing")
                .flex_none()
                .tooltip(|_, cx| crate::kit::tip_view(TIP_FONT_MISSING.into(), cx))
                .child(Mark::new("sub-font-missing-mark", MarkKind::Warning).label("Missing"))
        });
        // `.sub-style` is a grid of 2 columns: each row is 1 setting, its name cell 88 px wide
        // and its control at the end, both on the middle line of the row.
        let name_cell = |id: &str, word: &str, help: Option<Help>, tip: Option<&'static str>| {
            div()
                .id(SharedString::from(format!("{id}-cell")))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_2))
                .w(px(STYLE_NAME_WIDTH))
                .when_some(tip, |el, tip| {
                    el.tooltip(move |_, cx| crate::kit::tip_view(tip.into(), cx))
                })
                .child(label(id, word, cx))
                .children(help)
        };
        let control = |children: Vec<AnyElement>| {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_end()
                .gap(px(size::SPACE_2))
                .min_w_0()
                .whitespace_nowrap()
                .children(children)
        };
        let rows = vec![
            (
                name_cell(
                    "sub-style-name",
                    "Style",
                    Some(Help::new("sub-style-help", "Style", TIP_STYLE).end()),
                    None,
                ),
                control(vec![kind.into_any_element()]),
            ),
            (
                name_cell("sub-size-name", "Size", None, None),
                control(vec![size_control.into_any_element()]),
            ),
            (
                name_cell("sub-font-name", "Font", None, None),
                control(
                    missing_mark
                        .map(IntoElement::into_any_element)
                        .into_iter()
                        .chain([fonts.into_any_element()])
                        .collect(),
                ),
            ),
            (
                name_cell("sub-highlight-name", "Highlight", None, Some(TIP_HIGHLIGHT)),
                control(vec![self.highlight.clone().into_any_element()]),
            ),
            (
                name_cell(
                    "sub-position-name",
                    "Position",
                    Some(Help::new("sub-position-help", "Position", TIP_POSITION).end()),
                    None,
                ),
                control(vec![
                    data(
                        "sub-position",
                        format!(
                            "{}% · {}%",
                            (position.x * 100.0).round(),
                            (position.y * 100.0).round()
                        ),
                    )
                    .into_any_element(),
                ]),
            ),
        ];
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(index, (name, control))| {
                div()
                    .id(("sub-style-row", index))
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .min_h(px(size::CONTROL_HEIGHT))
                    .child(name.debug_selector(move || format!("sub-style-name-{index}")))
                    .child(control.debug_selector(move || format!("sub-style-control-{index}")))
            });
        div()
            .id("sub-style")
            .debug_selector(|| "sub-style".to_owned())
            .role(Role::Group)
            .aria_label("Style")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(size::SPACE_2))
            .children(rows)
            .into_any_element()
    }

    /// The speaker of the selection (`.spk-block`): the name, `More`, the color, the voice.
    fn draw_speaker(
        &self,
        this: &Entity<Self>,
        subtitles: &Subtitles,
        number: u8,
        own: &str,
        cx: &App,
    ) -> Option<AnyElement> {
        let speaker = subtitles.speaker(number)?;
        let c = theme(cx).colors;
        let name = speaker.label(own);
        let others: Vec<u8> = lane_speakers(Some(subtitles))
            .into_iter()
            .map(|s| s.number)
            .filter(|&n| n != number)
            .collect();
        let state = self.state.clone();
        let model = self.model.clone();
        let items: Vec<Option<MenuItem>> = if self.merge_open {
            others
                .iter()
                .map(|&into| {
                    let (model, state) = (model.clone(), state.clone());
                    let into_name = label_of(Some(subtitles), into, own);
                    Some(
                        MenuItem::new(format!("{into} {into_name}"), move |_, cx| {
                            lines::merge_speakers(&model, &state, number, into, cx);
                        })
                        .detail(into.to_string())
                        .title(format!("Give each line of {name} to {into_name}")),
                    )
                })
                .collect()
        } else {
            let rename_state = state.clone();
            let hide = (model.clone(), state.clone());
            let only = (model.clone(), state.clone());
            vec![
                Some(
                    MenuItem::new("Rename", move |_, cx| {
                        lines::start_rename(&rename_state, RenamePlace::Panel, cx);
                    })
                    .hint("Enter"),
                ),
                Some(
                    MenuItem::new(
                        if speaker.hidden { "Show" } else { "Hide" },
                        move |_, cx| {
                            lines::hide_speaker(&hide.0, &hide.1, false, Some(number), cx);
                        },
                    )
                    .hint("H"),
                ),
                Some(
                    MenuItem::new("Show only", move |_, cx| {
                        lines::hide_speaker(&only.0, &only.1, true, Some(number), cx);
                    })
                    .hint("Shift+H"),
                ),
                None,
                // The list `Merge into` opens in the place of the menu, with the focus on its
                // first speaker.
                Some(
                    MenuItem::new("Merge into", {
                        let (this, menu) = (this.clone(), self.menu.clone());
                        move |window, cx| {
                            this.update(cx, |this, cx| {
                                this.merge_open = true;
                                cx.notify();
                            });
                            menu.open(window, cx);
                        }
                    })
                    .disabled(others.is_empty() || speaker.is_owner()),
                ),
            ]
        };
        let menu_name = if self.merge_open {
            "Merge into".to_owned()
        } else {
            format!("Speaker {number}: {name}")
        };
        let more = MenuButton::new("speaker-more", "More", items)
            .menu_name(menu_name)
            .title("More")
            .end()
            .track(&self.menu)
            // The state holds the open menu (a right click on a lane opens it too).
            .open_with({
                let state = state.clone();
                move |_, cx| {
                    state.update(cx, |state, cx| {
                        state.set_speaker_menu(false, cx);
                        state.set_speaker_menu(true, cx);
                    });
                }
            })
            .on_close({
                let (this, state) = (this.clone(), state.clone());
                move |_, _, cx| {
                    this.update(cx, |this, _| this.merge_open = false);
                    state.update(cx, |state, cx| state.set_speaker_menu(false, cx));
                }
            });
        // In the open list of `Merge into`, the number of a speaker takes it, as in the tools
        // row (`SubtitlesPanel.svelte` line 418).
        let merge_keys = {
            let (model, state, this, menu) = (
                model.clone(),
                state.clone(),
                this.clone(),
                self.menu.clone(),
            );
            let others = others.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if !this.read(cx).merge_open || !menu.is_open(cx) {
                    return;
                }
                let Some(into) = key(event)
                    .and_then(|k| k.parse::<u8>().ok())
                    .filter(|n| others.contains(n))
                else {
                    return;
                };
                cx.stop_propagation();
                menu.close(window, cx);
                this.update(cx, |this, _| this.merge_open = false);
                state.update(cx, |state, cx| state.set_speaker_menu(false, cx));
                lines::merge_speakers(&model, &state, number, into, cx);
            }
        };
        let not_voice = {
            let (model, state) = (model.clone(), state.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                lines::change_speakers(
                    &model,
                    &state,
                    SpeakerChange::NotVoice { speaker: number },
                    None,
                    cx,
                )
                .detach();
            }
        };
        let color_title: SharedString = format!("The color of the lines of {name}").into();
        let recognized_title: SharedString = format!("fn8 recognized the voice of {name}").into();
        Some(
            div()
                .id("spk-block")
                .debug_selector(|| "spk-block".to_owned())
                .role(Role::Group)
                .aria_label("Speaker")
                .flex()
                .flex_none()
                .flex_col()
                .gap(px(size::SPACE_2))
                .pt(px(size::SPACE_3))
                .border_t(px(size::LINE))
                .border_color(c.stroke)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(size::SPACE_2))
                        .child(label("spk-label", "Speaker", cx))
                        .child(Help::new("spk-help", "Speaker", TIP_SPEAKER).end())
                        .child(div().flex_1().min_w_0().child(self.name.clone()))
                        .child(
                            div()
                                .id("spk-block-end")
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(size::SPACE_2))
                                .capture_key_down(merge_keys)
                                .child(more),
                        ),
                )
                .child(
                    div()
                        .id("spk-color")
                        .flex()
                        .items_start()
                        .gap(px(size::SPACE_2))
                        .tooltip(move |_, cx| crate::kit::tip_view(color_title.clone(), cx))
                        .child(div().h(px(20.0)).flex().items_center().child(label(
                            "spk-color-label",
                            "Color",
                            cx,
                        )))
                        .child(div().ml_auto().child(self.color.clone())),
                )
                .when(speaker.recognized, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(size::SPACE_2))
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(
                                div()
                                    .id("spk-voice-mark")
                                    .role(Role::Image)
                                    .aria_label("Recognized")
                                    .tooltip(move |_, cx| {
                                        crate::kit::tip_view(recognized_title.clone(), cx)
                                    })
                                    .child(Icon::new(IconName::Voice, c.text_secondary)),
                            )
                            .child(text("spk-recognized", "Recognized"))
                            .child(
                                div().ml_auto().child(
                                    Button::new("spk-not", format!("Not {name}"))
                                        .title(format!("This voice is not {name}"))
                                        .on_click(not_voice),
                                ),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// The info bars of the voice split (spec section 22.11).
    fn draw_split_bars(
        &self,
        this: &Entity<Self>,
        subtitles: &Subtitles,
        cx: &App,
    ) -> Option<AnyElement> {
        let state = self.state.read(cx);
        let transcript = state.transcript();
        let voices = self.voices(cx);
        let old_clip = self.old_clip(cx);
        let split_track =
            voices.contains(&VoiceTrack::Discord) || voices.contains(&VoiceTrack::Mix);
        let not_split = split_track
            && transcript.is_none_or(|t| t.split.is_none())
            && subtitles.lines.iter().any(|l| l.track != VoiceTrack::Mic);
        let found = transcript
            .and_then(|t| t.split.as_ref())
            .map_or(0, |s| s.voices_found);
        let voice = self.model.read(cx).models(cx).voice;
        let tenth = |bytes: u64| format!("{:.1}", bytes as f64 / 1e6);
        if over_limit(Some(subtitles)) {
            let dropped = found.saturating_sub(if old_clip { 7 } else { 6 }).max(1);
            let shortest = if dropped == 1 {
                "shortest voice".to_owned()
            } else {
                format!("{dropped} shortest voices")
            };
            return Some(
                InfoBar::new("sub-limit", MarkKind::Warning, "Speaker limit")
                    .detail(format!("{found} voices"))
                    .tip(format!(
                        "fn8 found {found} voices, so the lines of the {shortest} went to the nearest voice."
                    ))
                    .into_any_element(),
            );
        }
        if !not_split {
            return None;
        }
        let can_split = self.can_split_voices(cx);
        match voice? {
            ModelState::Ready { .. } => Some(
                InfoBar::new("sub-not-split", MarkKind::Info, "Not split")
                    .tip(format!(
                        "All {} lines have one speaker, because fn8 did not split the voices of this clip yet.",
                        if old_clip { "Mix" } else { "Discord" }
                    ))
                    .action(
                        Button::new("sub-split-voices", "Split voices")
                            .disabled(!can_split)
                            .on_click(click(this, Self::split_voices)),
                    )
                    .into_any_element(),
            ),
            ModelState::Downloading {
                done_bytes,
                total_bytes,
            } => Some(
                InfoBar::new("sub-voice-model", MarkKind::Info, "Voice model")
                    .detail(format!("{}/{} MB", tenth(done_bytes), tenth(total_bytes)))
                    .action(
                        Button::new("sub-cancel-voice", "Cancel")
                            .on_click(click(this, Self::cancel_voice_download)),
                    )
                    .into_any_element(),
            ),
            ModelState::None { download_bytes, .. } => Some(
                InfoBar::new("sub-voice-model", MarkKind::Info, "Voice model")
                    .tip(format!(
                        "The voice model is a file of {} MB that finds who speaks, and fn8 downloads it after a click.",
                        tenth(download_bytes)
                    ))
                    .action(
                        Button::new("sub-download-voice", "Download")
                            .on_click(click(this, Self::download_voice)),
                    )
                    .into_any_element(),
            ),
            ModelState::Failed { reason, .. } => Some(
                InfoBar::new("sub-voice-model", MarkKind::Error, "Download failed")
                    .tip(failed_tip(reason))
                    .action(
                        Button::new("sub-download-voice", "Retry")
                            .on_click(click(this, Self::download_voice)),
                    )
                    .into_any_element(),
            ),
        }
    }

    /// `Cancel` of the download of the voice model.
    fn cancel_voice_download(&mut self, cx: &mut Context<Self>) {
        self.model
            .read(cx)
            .call(cx, |app| app.cancel_voice_model_download())
            .detach();
    }

    /// The head of the list (`.sub-head`): the label, the count, `Mix`, the help, the filter
    /// and `More`.
    fn draw_head(
        &self,
        this: &Entity<Self>,
        subtitles: &Subtitles,
        own: &str,
        cx: &App,
    ) -> AnyElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let filter = state.line_filter();
        let total = subtitles.lines.len();
        let shown = filtered_lines(Some(subtitles), filter).len();
        let count = if filter == LineFilter::All {
            total.to_string()
        } else {
            format!("{shown}/{total}")
        };
        let old_clip = self.old_clip(cx);
        let lanes = lane_speakers(Some(subtitles));
        let has_unsure = subtitles.lines.iter().any(|l| l.unsure.is_some());
        let filter_menu = (lanes.len() > 1).then(|| {
            let set = |value: LineFilter| {
                let state = self.state.clone();
                move |_: &mut Window, cx: &mut App| {
                    state.update(cx, |state, cx| {
                        state.set_line_filter(value, cx);
                        let subtitles = subtitles_of(state);
                        if let Some(index) = selected_line(state)
                            && !filtered_lines(subtitles, value).contains(&index)
                        {
                            state.select(Selection::None, cx);
                        }
                    });
                }
            };
            let mut items = vec![Some(
                MenuItem::new("All", set(LineFilter::All))
                    .detail(total.to_string())
                    .title("Each line")
                    .checked(filter == LineFilter::All),
            )];
            if has_unsure {
                let unsure = filtered_lines(Some(subtitles), LineFilter::Unsure).len();
                items.push(Some(
                    MenuItem::new("Unsure", set(LineFilter::Unsure))
                        .detail(unsure.to_string())
                        .title("fn8 is not sure of the speaker")
                        .checked(filter == LineFilter::Unsure),
                ));
            }
            items.push(None);
            for speaker in &lanes {
                let value = LineFilter::Speaker(speaker.number);
                let count = filtered_lines(Some(subtitles), value).len();
                let name = speaker.label(own);
                items.push(Some(
                    MenuItem::new(format!("{} {name}", speaker.number), set(value))
                        .detail(count.to_string())
                        .title(format!("The lines of {name}"))
                        .checked(filter == value),
                ));
            }
            // CCR 3: `MenuButton::select_title(..)` (the tooltip of a select opener) replaces
            // this box; `MenuButton::select_cell(number, name)` shows the cell of the speaker.
            div()
                .id("sub-filter-tip")
                .tooltip(|_, cx| crate::kit::tip_view("Show the lines of one speaker".into(), cx))
                .child(
                    MenuButton::new("sub-filter", "Lines of", items)
                        .end()
                        .select(filter_text(filter, Some(subtitles), own)),
                )
        });
        let can_split = self.can_split_voices(cx);
        let more = MenuButton::new(
            "sub-more",
            "More",
            vec![
                Some(
                    MenuItem::new("Split voices", {
                        let this = this.clone();
                        move |_, cx| this.update(cx, |this, cx| this.split_voices(cx))
                    })
                    .disabled(!can_split),
                ),
                Some(MenuItem::new("Reset style", {
                    let this = this.clone();
                    move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.change_style(|s| *s = SubtitleStyle::default(), None, cx);
                        });
                    }
                })),
                None,
                Some(MenuItem::new("Remove subtitles", {
                    let state = self.state.clone();
                    move |_, cx| {
                        state.update(cx, |state, cx| {
                            let next = state.edits().map(|e| with_subtitles(e, None));
                            state.commit(next, None, cx);
                            state.select(Selection::None, cx);
                            state.choose_speaker(None, cx);
                        });
                    }
                })),
            ],
        )
        .menu_name("Subtitles")
        .title("More")
        .end();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .whitespace_nowrap()
            .child(label("sub-lines-label", "Lines", cx))
            .child(
                div()
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(data("sub-count", count)),
            )
            .when(old_clip, |el| {
                el.child(
                    div()
                        .id("sub-mix-tip")
                        .tooltip(|_, cx| crate::kit::tip_view("From the mixed sound".into(), cx))
                        .child(KindTag::new("sub-mix", "Mix")),
                )
            })
            .child(
                Help::new(
                    "sub-lines-help",
                    "Lines",
                    if old_clip {
                        "These lines come from the mixed sound, so game sound can give wrong words."
                    } else {
                        "Each line shows while its words sound, and a click on a line moves the playhead to it."
                    },
                )
                .end(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .ml_auto()
                    .children(filter_menu)
                    .child(more),
            )
            .into_any_element()
    }

    /// The list of the lines (`.sub-list--speakers`).
    fn draw_list(
        &self,
        this: &Entity<Self>,
        subtitles: &Subtitles,
        own: &str,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let filter = state.line_filter();
        let selected = selected_line(state);
        let editing = state.editing();
        let edits = state.edits();
        let shown = filtered_lines(Some(subtitles), filter);
        let focused = self.list_focus.is_focused(window);
        let typing = self.typing.as_ref().map(|t| (t.line, t.input.clone()));
        let rows: Vec<AnyElement> = shown
            .iter()
            .filter_map(|&index| subtitles.lines.get(index).map(|line| (index, line)))
            .map(|(index, line)| {
                let number = line.speaker;
                let hidden = subtitles.is_hidden(number);
                let muted = edits.is_some_and(|e| e.track_muted(line.track));
                let off = hidden || muted;
                let doubt = line.unsure.is_some() && !off;
                let is_selected = selected == Some(index);
                let note = if hidden {
                    ". This speaker is hidden."
                } else if doubt {
                    ". fn8 is not sure of the speaker."
                } else {
                    ""
                };
                let title: SharedString = format!(
                    "{} to {} · {}{note}",
                    clock(line.start_ms),
                    clock(line.end_ms),
                    label_of(Some(subtitles), number, own)
                )
                .into();
                let words: AnyElement = match &typing {
                    Some((at, input)) if editing && is_selected && *at == index => {
                        let (keys, back, delete) = (this.clone(), this.clone(), this.clone());
                        div()
                            .id("sub-typing")
                            // The typed line keeps each key (`onTypingKey` stops them): no key
                            // of the editor or of the shell acts in it.
                            .key_context(KEY_CAPTURE)
                            .flex_1()
                            .min_w_0()
                            .on_key_down(move |event, window, cx| {
                                keys.update(cx, |this, cx| this.typing_key(event, window, cx));
                            })
                            .capture_action(move |_: &Backspace, _, cx| {
                                if back.update(cx, |this, cx| this.edge_key(false, cx)) {
                                    cx.stop_propagation();
                                }
                            })
                            .capture_action(move |_: &Delete, _, cx| {
                                if delete.update(cx, |this, cx| this.edge_key(true, cx)) {
                                    cx.stop_propagation();
                                }
                            })
                            .child(input.clone())
                            .into_any_element()
                    }
                    _ => div()
                        .flex_1()
                        .min_w_0()
                        .when(off, |el| el.text_color(c.text_tertiary).line_through())
                        .child(data(
                            SharedString::from(format!("sub-text-{index}")),
                            line.text(),
                        ))
                        .into_any_element(),
                };
                let state = self.state.clone();
                div()
                    .id(SharedString::from(format!("sub-row-{index}")))
                    .debug_selector(move || format!("sub-row-{index}"))
                    .role(Role::ListBoxOption)
                    .aria_label(SharedString::from(line.text()))
                    .aria_selected(is_selected)
                    .flex()
                    .items_start()
                    .gap(px(size::SPACE_2))
                    .min_h(px(24.0))
                    .py(px(2.0))
                    .pl(px(6.0))
                    .pr(px(size::SPACE_2))
                    .border_l(px(size::LINE_STRONG))
                    .type_style(font::CAPTION)
                    .line_height(px(20.0))
                    .cursor_pointer()
                    .map(|el| {
                        if is_selected {
                            el.border_color(c.text)
                                .bg(c.selected)
                                .text_color(c.text)
                                .font_weight(FontWeight::BOLD)
                        } else {
                            el.border_color(crate::kit::transparent())
                                .text_color(c.text_secondary)
                                .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                        }
                    })
                    .tooltip(move |_, cx| crate::kit::tip_view(title.clone(), cx))
                    .on_click(move |event, _, cx| {
                        lines::select_line(&state, index, cx);
                        if event.click_count() >= 2 {
                            state.update(cx, |state, cx| state.set_editing(true, cx));
                        }
                    })
                    .child(
                        div()
                            .w(px(44.0))
                            .flex_none()
                            .text_color(c.text_tertiary)
                            .font_weight(FontWeight::NORMAL)
                            .child(data(
                                SharedString::from(format!("sub-time-{index}")),
                                clock(line.start_ms),
                            )),
                    )
                    .child(
                        div().mt(px(2.0)).child(
                            SpeakerCell::new(
                                SharedString::from(format!("sub-cell-{index}")),
                                u32::from(number),
                            )
                            .unsure(doubt)
                            .hidden(off),
                        ),
                    )
                    .child(words)
                    .into_any_element()
            })
            .collect();
        let ring = focused && window.last_input_was_keyboard();
        let keys = this.clone();
        div()
            .id("sub-list")
            .debug_selector(|| "sub-list".to_owned())
            .role(Role::ListBox)
            .aria_label("Lines")
            // The list keeps Space, Enter, Up and Down (`Editor.svelte` lines 1329 and 1352 to
            // 1360): Left, Right, Page Up and Page Down stay keys of the editor.
            .key_context(crate::kit::PRESS)
            .track_focus(&self.list_focus)
            .relative()
            .flex_1()
            .min_h(px(48.0))
            .border(px(size::LINE))
            .border_color(if ring { c.focus } else { c.stroke })
            .on_key_down(move |event, window, cx| {
                keys.update(cx, |this, cx| this.list_key(event, window, cx));
            })
            .child(
                ScrollArea::new("sub-scroll")
                    .track(&self.scroll)
                    .children(rows),
            )
            .into_any_element()
    }
}

/// A click that runs `run` on the part.
fn click(
    this: &Entity<SubtitlesPart>,
    run: fn(&mut SubtitlesPart, &mut Context<SubtitlesPart>),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| this.update(cx, run)
}

impl Render for SubtitlesPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let this = cx.entity();
        let state = self.state.read(cx);
        let transcript_lines = state.transcript().map(|t| t.lines.len());
        let has = state.edits().is_some_and(|e| e.subtitles.is_some());
        let models = self.model.read(cx).models(cx);
        let voices = self.voices(cx);
        let tab = tab_state(has, self.job(cx), models.speech, &voices, transcript_lines);
        let children = if tab == TabState::Done {
            self.draw_done(&this, window, cx)
        } else {
            self.draw_empty(tab, cx)
        };
        // The root fills the box of the panel, which pads it (`.panel`: 12 px above and below,
        // 16 px at each side, a gap of 12 px). A box lower than the content scrolls the tab
        // with a bar, as the tab `Export` does; a higher box gives the list of the lines the
        // room that is left.
        div()
            .id("subtitles-tab")
            .debug_selector(|| "subtitles-tab".to_owned())
            .size_full()
            .child(
                ScrollArea::new("subtitles-scroll")
                    .track(&self.tab_scroll)
                    .bar_when_scrolls("Subtitles")
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_h_full()
                            .gap(px(size::SPACE_3))
                            .children(children),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_counts_the_words_before_it() {
        assert_eq!(words_before("nice shot he", 0), 0);
        assert_eq!(words_before("nice shot he", 5), 1);
        assert_eq!(words_before("nice shot he", 12), 3);
    }

    #[test]
    fn the_tab_shows_the_state_of_the_svelte_app() {
        let mic = [VoiceTrack::Mic];
        let ready = Some(ModelState::Ready { disk_bytes: 1 });
        assert_eq!(tab_state(true, None, None, &[], None), TabState::Done);
        assert_eq!(tab_state(false, None, ready, &[], None), TabState::NoVoice);
        assert_eq!(
            tab_state(false, None, ready, &mic, Some(0)),
            TabState::NoSpeech
        );
        assert_eq!(tab_state(false, None, ready, &mic, None), TabState::Empty);
        let none = Some(ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        });
        assert_eq!(tab_state(false, None, none, &mic, None), TabState::Model);
    }
}
