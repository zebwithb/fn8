//! The part of the editor for the tools row `Line` of the workspace `Subtitles`
//! (`Editor.svelte` lines 1895 to 1948, `design/v2/spec.md` section 22.7): `Split`, `Join`,
//! `Remove`, the cells 1 to 7 of the speakers with `New`, the time of the selected line and
//! `Undo`.
//!
//! The file also has the actions of the lines and the speakers that the tab `Subtitles`
//! ([`super::subtitles`]), the subtitles over the video ([`super::video_subs`]) and the orders
//! of the keys share (`Editor.svelte` lines 638 to 800): a selected line, a move to a
//! speaker, `New`, a split, a join, a remove, `Hide`, `Show only`, `Merge into` and the end of
//! a typed name. A change of the speakers is the backend command `edit_speakers`; each change
//! is 1 commit, so 1 undo step. This part runs the orders of the keys `SplitLine` (Shift+Enter),
//! `JoinLine` (J), `HideSpeaker` (H, Shift+H) and `MoveLine` (1 to 7).

use std::rc::Rc;

use fn8_types::edit::{ClipEdits, SubtitleLine, SubtitleStyle, Subtitles};
use fn8_ui::types::{SpeakerChange, SpeakerEdit};
use fn8_view::format::{clock, seconds};
use fn8_view::speakers::{LineFilter, filtered_lines, next_of_speaker};
use fn8_view::subtitles::{can_split_at, join_lines, remove_line, split_word_at};
use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, div, prelude::FluentBuilder as _, px,
};

use super::state::{RenamePlace, SAVE_DELAY};
use super::{EditorEvent, EditorOrder, EditorPart, EditorState, Selection, SpeakerRename};
use crate::icons::IconName;
use crate::kit::{Button, Help, Look, Segment, Segmented, StyleExt as _, data};
use crate::model::{AppModel, PartKind, Snack, SnackAction};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The help of the cells of the speakers.
pub const TIP_SPEAKER_KEYS: &str =
    "A key from 1 to 7 moves the selected line to that speaker, and New adds a speaker.";

/// `subtitles.own_name`: the name of speaker 1 of the `Mic` track.
pub(super) fn own_name(model: &Entity<AppModel>, cx: &App) -> String {
    model
        .read(cx)
        .config(cx)
        .map_or_else(|| "You".to_owned(), |c| c.subtitles.own_name.clone())
}

/// The editor shows the clip of the same open as at the call: `open` is
/// [`EditorState::opens`] at the call. The shell keeps the parts of the editor after the user
/// leaves it, so a reply of a call acts only while this is true.
pub(super) fn still_open(state: &EditorState, open: u64) -> bool {
    state.shown() && state.opens() == open
}

/// The subtitles of the edits.
pub fn subtitles_of(state: &EditorState) -> Option<&Subtitles> {
    state.edits().and_then(|edits| edits.subtitles.as_ref())
}

/// The index of the selected line.
pub fn selected_line(state: &EditorState) -> Option<usize> {
    match state.selection() {
        Selection::Line(index) => Some(index),
        _ => None,
    }
}

/// The selected line.
pub fn selected(state: &EditorState) -> Option<&SubtitleLine> {
    let index = selected_line(state)?;
    subtitles_of(state)?.lines.get(index)
}

/// The speaker that the panel shows: the speaker of the selected line, or the speaker that the
/// user chose by its name (`currentSpeaker` of `Editor.svelte`).
pub fn current_speaker(state: &EditorState) -> Option<u8> {
    if let Some(line) = selected(state) {
        return Some(line.speaker);
    }
    let chosen = state.chosen_speaker()?;
    subtitles_of(state)?.speaker(chosen).map(|s| s.number)
}

/// The name of speaker `number` (`Speaker 4` for a speaker that the clip does not have).
pub fn label_of(subtitles: Option<&Subtitles>, number: u8, own_name: &str) -> String {
    subtitles
        .and_then(|s| s.speaker(number))
        .map_or_else(|| format!("Speaker {number}"), |s| s.label(own_name))
}

/// Select subtitle line `index` (`selectLine`, spec section 18.9): the playhead moves to its
/// start when it is outside the line, and a line that the filter does not show sets the
/// filter to `All` (spec section 22.12 rule 5). The chosen speaker ends, and so do the typing
/// of a text item and of another line (the tab `Subtitles` removes a typed line with no words).
pub(super) fn select_line(state: &Entity<EditorState>, index: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Some(line) = subtitles_of(state)
            .and_then(|s| s.lines.get(index))
            .cloned()
        else {
            return;
        };
        state.select(Selection::Line(index), cx);
        state.choose_speaker(None, cx);
        if !filtered_lines(subtitles_of(state), state.line_filter()).contains(&index) {
            state.set_line_filter(LineFilter::All, cx);
        }
        let at = state.playhead_ms(cx);
        if at < f64::from(line.start_ms) || at >= f64::from(line.end_ms) {
            state.seek(f64::from(line.start_ms), cx);
        }
    });
}

/// A click on the name of a speaker (spec section 22.6): the speaker is the current speaker,
/// and no line is selected (`chooseSpeaker`); the typing of a line ends.
pub(super) fn choose_speaker(state: &Entity<EditorState>, number: u8, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.select(Selection::None, cx);
        state.choose_speaker(Some(number), cx);
    });
}

/// One change of the speakers (`changeSpeakers`, the command `edit_speakers`): the engine gives
/// the new edits and the line to select, and the state commits them as 1 undo step (`key`:
/// changes with the same key in a short time make 1 step). An answer for edits that changed in
/// the meantime (another edit, another clip), or that comes after the user left the editor, is
/// dropped (`None`).
pub(super) fn change_speakers(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    change: SpeakerChange,
    key: Option<String>,
    cx: &mut App,
) -> Task<Option<SpeakerEdit>> {
    let (Some(path), Some(before)) = (
        state.read(cx).path().cloned(),
        state
            .read(cx)
            .edits()
            .filter(|e| e.subtitles.is_some())
            .cloned(),
    ) else {
        return Task::ready(None);
    };
    let open = state.read(cx).opens();
    let sent = before.clone();
    let task = model
        .read(cx)
        .call(cx, move |app| app.edit_speakers(&path, sent, change));
    let state = state.clone();
    cx.spawn(async move |cx| match task.await {
        Ok(edit) => state.update(cx, |state, cx| {
            // The change is an action of the user, so it lands also after a leave (a rename
            // that the leave ends with its text): it must be the same open, on the edits of
            // the call. The store of the edits writes it ([`EditorState::commit`]).
            if state.opens() != open || state.edits() != Some(&before) {
                return None;
            }
            state.commit(Some(edit.edits.clone()), key.as_deref(), cx);
            Some(edit)
        }),
        Err(error) => {
            tracing::warn!("cannot change the speakers: {error}");
            None
        }
    })
}

/// The line after line `index` in `listed` (the lines of the filter): the first line of the
/// list when `index` is not in it (`listed[listed.indexOf(index) + 1]` of `moveLineTo`).
fn next_listed(listed: &[usize], index: usize) -> Option<usize> {
    let at = listed
        .iter()
        .position(|&i| i == index)
        .map_or(0, |at| at + 1);
    listed.get(at).copied()
}

/// The key or the cell of a speaker, or the drop of a bar in a speaker lane (`moveLineTo`, spec
/// section 22.7): line `index` (`None`: the selected line) goes to speaker `number`. The first
/// free number makes a new speaker; the number of its own speaker makes the line sure; another
/// number does nothing. The moved line is selected; with a filter of another speaker, the next
/// line of the list is selected (the first line of the list for a line that it does not list).
pub(super) fn move_line_to(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    index: Option<usize>,
    number: u8,
    cx: &mut App,
) {
    let (index, filter, next) = {
        let state = state.read(cx);
        let Some(index) = index.or_else(|| selected_line(state)) else {
            return;
        };
        let Some(subtitles) = subtitles_of(state) else {
            return;
        };
        let Some(line) = subtitles.lines.get(index) else {
            return;
        };
        let free = fn8_subtitles::speakers::first_free(subtitles);
        if subtitles.speaker(number).is_none() && Some(number) != free {
            return;
        }
        if line.speaker == number && line.unsure.is_none() {
            return;
        }
        let filter = state.line_filter();
        let listed = filtered_lines(Some(subtitles), filter);
        let next = next_listed(&listed, index)
            .and_then(|i| subtitles.lines.get(i))
            .map(|l| (l.start_ms, l.speaker, l.text()));
        (index, filter, next)
    };
    let task = change_speakers(
        model,
        state,
        SpeakerChange::MoveLines {
            lines: vec![index],
            speaker: number,
        },
        None,
        cx,
    );
    let state = state.clone();
    cx.spawn(async move |cx| {
        let Some(SpeakerEdit {
            edits,
            line: Some(line),
        }) = task.await
        else {
            return;
        };
        state.update(cx, |state, cx| {
            let selection = match filter {
                LineFilter::Speaker(only) if only != number => {
                    // The line left the list of the filter: the next line of the list.
                    next.and_then(|(start, speaker, words)| {
                        edits.subtitles.as_ref()?.lines.iter().position(|l| {
                            l.start_ms == start && l.speaker == speaker && l.text() == words
                        })
                    })
                }
                _ => Some(line),
            };
            state.select(selection.map_or(Selection::None, Selection::Line), cx);
        });
    })
    .detach();
}

/// `New` (spec section 22.6): the selected line goes to a new speaker with the first free
/// number.
pub fn new_speaker(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) {
    let Some(index) = selected_line(state.read(cx)) else {
        return;
    };
    if subtitles_of(state.read(cx))
        .and_then(fn8_subtitles::speakers::first_free)
        .is_none()
    {
        return;
    }
    let task = change_speakers(
        model,
        state,
        SpeakerChange::NewSpeaker { lines: vec![index] },
        None,
        cx,
    );
    let state = state.clone();
    cx.spawn(async move |cx| {
        if let Some(SpeakerEdit {
            line: Some(line), ..
        }) = task.await
        {
            state.update(cx, |state, cx| state.select(Selection::Line(line), cx));
        }
    })
    .detach();
}

/// Split the selected line before word `at`, or at the playhead (Shift+Enter, the tool
/// `Split`): both lines keep the speaker, and the second line is selected (spec section 22.7
/// rule 6). `typing`: the typing goes on in the new line.
pub fn split_selected_line(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    at: Option<usize>,
    typing: bool,
    cx: &mut App,
) {
    let (index, word) = {
        let state = state.read(cx);
        let Some(index) = selected_line(state) else {
            return;
        };
        let Some(line) = selected(state) else {
            return;
        };
        let word = at.or_else(|| split_word_at(line, state.playhead_ms(cx)));
        if !can_split_at(line, word) {
            return;
        }
        (index, word.unwrap_or_default())
    };
    let task = change_speakers(
        model,
        state,
        SpeakerChange::SplitLine { line: index, word },
        None,
        cx,
    );
    let state = state.clone();
    cx.spawn(async move |cx| {
        if let Some(SpeakerEdit {
            line: Some(line), ..
        }) = task.await
        {
            state.update(cx, |state, cx| {
                state.select(Selection::Line(line), cx);
                if typing {
                    state.set_editing(true, cx);
                }
            });
        }
    })
    .detach();
}

/// Join line `index` with the next line of its speaker (J; Backspace or Delete at an edge
/// while the user types): 1 commit, and the joined line is selected.
pub fn join_line(state: &Entity<EditorState>, index: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Some(next) = state.edits().and_then(|edits| join_lines(edits, index)) else {
            return;
        };
        let editing = state.editing();
        state.commit(Some(next), None, cx);
        state.select(Selection::Line(index), cx);
        if editing {
            state.set_editing(true, cx);
        }
    });
}

/// Remove the selected line (the tool `Remove`, X; a typed line with no words).
pub fn remove_selected_line(state: &Entity<EditorState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Some(index) = selected_line(state) else {
            return;
        };
        let next = state.edits().and_then(|edits| remove_line(edits, index));
        state.commit(next, None, cx);
        state.select(Selection::None, cx);
    });
}

/// H: hide or show speaker `number` (the current speaker) on the video; Shift+H (`only`):
/// `Show only` (spec section 22.14).
pub fn hide_speaker(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    only: bool,
    number: Option<u8>,
    cx: &mut App,
) {
    let Some(speaker) = number
        .and_then(|n| subtitles_of(state.read(cx))?.speaker(n))
        .cloned()
    else {
        return;
    };
    let change = if only {
        SpeakerChange::ShowOnly {
            speaker: speaker.number,
        }
    } else {
        SpeakerChange::Hide {
            speaker: speaker.number,
            hidden: !speaker.hidden,
        }
    };
    change_speakers(model, state, change, None, cx).detach();
}

/// `Merge into` (spec section 22.13): the lines of `from` go to `into`, then the snackbar
/// `Merged` with both names and `Undo` for 8 s.
pub fn merge_speakers(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    from: u8,
    into: u8,
    cx: &mut App,
) {
    let own = own_name(model, cx);
    let names = {
        let subtitles = subtitles_of(state.read(cx));
        format!(
            "{} · {}",
            label_of(subtitles, from, &own),
            label_of(subtitles, into, &own)
        )
    };
    let task = change_speakers(model, state, SpeakerChange::Merge { from, into }, None, cx);
    let (model, state) = (model.clone(), state.clone());
    cx.spawn(async move |cx| {
        if task.await.is_none() {
            return;
        }
        state.update(cx, |state, cx| {
            if state.chosen_speaker() == Some(from) {
                state.choose_speaker(Some(into), cx);
            }
            if state.line_filter() == LineFilter::Speaker(from) {
                state.set_line_filter(LineFilter::Speaker(into), cx);
            }
        });
        let undo_state = state.clone();
        let mut snack = Snack::new(Some(IconName::Check), "Merged");
        snack.detail = Some(names.into());
        snack.undo = true;
        let mut action = SnackAction::new(
            "Undo",
            Rc::new(move |_, cx| {
                undo_state.update(cx, |state, cx| state.undo(cx));
            }),
        );
        action.hint = Some("Ctrl+Z".into());
        snack.action = Some(action);
        model.update(cx, |model, cx| model.show_snack(snack, cx));
    })
    .detach();
}

/// The end of the typing of the name of speaker `number` (`endRename`, spec section 22.6): a
/// voice of the list (`voice`), a typed name, or Esc (both `None`), in the panel or in a lane.
/// The owner's name is `subtitles.own_name`: the engine writes the config, so the model reads
/// it again. The voices are read again after a change.
pub(super) fn end_rename(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    number: u8,
    name: Option<String>,
    voice: Option<String>,
    cx: &mut App,
) {
    state.update(cx, |state, cx| state.set_rename(None, cx));
    let own = own_name(model, cx);
    let (change, owner) = match (voice, name) {
        (Some(voice), _) => (
            SpeakerChange::TakeVoice {
                speaker: number,
                voice,
            },
            false,
        ),
        (None, Some(name)) => {
            let Some(speaker) = subtitles_of(state.read(cx)).and_then(|s| s.speaker(number)) else {
                return;
            };
            if name.trim() == speaker.label(&own) {
                return;
            }
            let owner = speaker.is_owner();
            (
                SpeakerChange::Rename {
                    speaker: number,
                    name,
                },
                owner,
            )
        }
        (None, None) => return,
    };
    let task = change_speakers(model, state, change, None, cx);
    let (model, state) = (model.clone(), state.clone());
    cx.spawn(async move |cx| {
        let changed = task.await.is_some();
        if changed && owner {
            model.update(cx, |model, cx| model.reload_config(cx));
        }
        let voices = model.read_with(cx, |model, cx| model.call(cx, |app| app.list_voices()));
        let voices = voices.await;
        state.update(cx, |state, cx| state.set_voices(voices, cx));
    })
    .detach();
}

/// Read the voices that fn8 remembers into the state (the workspace opens; a name changed).
pub(super) fn read_voices(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) {
    let task = model.read(cx).call(cx, |app| app.list_voices());
    let state = state.clone();
    cx.spawn(async move |cx| {
        let voices = task.await;
        state.update(cx, |state, cx| state.set_voices(voices, cx));
    })
    .detach();
}

/// Start the typing of the name of the current speaker in place `place`.
pub fn start_rename(state: &Entity<EditorState>, place: RenamePlace, cx: &mut App) {
    state.update(cx, |state, cx| {
        if let Some(speaker) = current_speaker(state) {
            state.set_rename(Some(SpeakerRename { speaker, place }), cx);
        }
    });
}

/// A right click on the lane of speaker `number` (`SubtitlesPanel.svelte` line 471): the speaker
/// is the current speaker, and its `More` menu opens, also when it is open already (for this
/// or another speaker). The tab `Subtitles` opens the menu at its next frame
/// ([`super::subtitles::SubtitlesPart`] follows [`EditorEvent::SpeakerMenu`]).
pub fn open_speaker_menu(state: &Entity<EditorState>, number: u8, cx: &mut App) {
    choose_speaker(state, number, cx);
    state.update(cx, |state, cx| {
        state.set_speaker_menu(false, cx);
        state.set_speaker_menu(true, cx);
    });
}

/// A change of the style (`changeStyle`): it applies to this clip at once as 1 undo step
/// (`key`: changes with the same key in a short time make 1 step). Returns the new style: it is
/// the style of the next new subtitles, which the part writes with a [`StyleWrite`].
pub fn change_style(
    state: &Entity<EditorState>,
    patch: impl FnOnce(&mut SubtitleStyle),
    key: Option<&str>,
    cx: &mut App,
) -> Option<SubtitleStyle> {
    state.update(cx, |state, cx| {
        let edits = state.edits()?;
        let mut style = edits.subtitles.as_ref()?.style.clone();
        patch(&mut style);
        let next = fn8_view::subtitles::set_style(edits, &style);
        state.commit(next, key, cx).then_some(style)
    })
}

/// The write of the last style into the config (`ui.subtitle_style`, spec section 18.8 rule 8):
/// 400 ms after the last change of the style (`rememberStyle` of `Editor.svelte`), so a drag of
/// the position or a run of arrow keys writes the config once. The end of a drag and a leave of
/// the editor write it at once ([`Self::write_now`]), so no style is lost.
#[derive(Default)]
pub struct StyleWrite {
    pending: Option<SubtitleStyle>,
    timer: Option<Task<()>>,
}

impl StyleWrite {
    /// Remember `style`: the write waits [`SAVE_DELAY`] for a next change. `field` gives this
    /// value of the view `V`.
    pub fn remember<V: 'static>(
        &mut self,
        model: &Entity<AppModel>,
        style: SubtitleStyle,
        field: fn(&mut V) -> &mut StyleWrite,
        cx: &mut Context<V>,
    ) {
        self.pending = Some(style);
        let model = model.clone();
        self.timer = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            view.update(cx, |view, cx| field(view).write(&model, cx))
                .ok();
        }));
    }

    /// Write the remembered style now (the end of a drag, a leave of the editor).
    pub fn write_now(&mut self, model: &Entity<AppModel>, cx: &mut App) {
        self.timer = None;
        self.write(model, cx);
    }

    fn write(&mut self, model: &Entity<AppModel>, cx: &mut App) {
        if let Some(style) = self.pending.take() {
            model.update(cx, |model, cx| {
                model.update_config(|c| c.ui.subtitle_style = Some(style), cx);
            });
        }
    }
}

/// The first free number of the edits: the key and the cell `New` of a new speaker.
fn free_number(edits: Option<&ClipEdits>) -> Option<u8> {
    edits
        .and_then(|e| e.subtitles.as_ref())
        .and_then(fn8_subtitles::speakers::first_free)
}

/// `Split` can split the selected line: before the word of the caret while the user types,
/// else at the playhead (`canSplit` of `Editor.svelte`).
fn split_ready(state: &EditorState, cx: &App) -> bool {
    selected(state).is_some_and(|line| {
        let word = if state.editing() {
            state.caret_word()
        } else {
            split_word_at(line, state.playhead_ms(cx))
        };
        can_split_at(line, word)
    })
}

/// `Split` and Shift+Enter: the selected line splits before the word of the caret while the
/// user types (the typing goes on in the new line), else at the playhead. Each value is read
/// at the press.
fn split_now(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) {
    let typing = state.read(cx).editing();
    let at = if typing {
        state.read(cx).caret_word()
    } else {
        None
    };
    split_selected_line(model, state, at, typing, cx);
}

/// The part of the editor for the tools row `Line`.
pub struct SpeakersPart {
    model: Entity<AppModel>,
    _app: Entity<AppView>,
    state: Entity<EditorState>,
    /// `Split` is on: the playhead moves it, so the row draws again only when it changes.
    can_split: bool,
    /// The name of the owner that the cells show (`subtitles.own_name`): a write of another
    /// value of the config draws nothing.
    own: String,
    /// The button of `Split` or `Join` that the left button presses now: it shows its pressed
    /// look, because the press takes no focus (`render`).
    pressed: Option<&'static str>,
    /// The count of the frames that the row drew (a test reads it).
    draws: u64,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for SpeakersPart {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            // The row draws again for a change of what it shows.
            cx.subscribe(&state, |this, _, event, cx| match event {
                EditorEvent::Order(order) => this.order(*order, cx),
                EditorEvent::Edits
                | EditorEvent::Loaded
                | EditorEvent::Selection
                | EditorEvent::Editing
                | EditorEvent::Caret
                | EditorEvent::Workspace
                | EditorEvent::Clip => cx.notify(),
                EditorEvent::Left => this.pressed = None,
                _ => {}
            }),
            // A frame of the player moves the place of `Split`: the row draws again only when
            // `Split` turns on or off.
            cx.observe(&playhead, |this, _, cx| {
                let state = this.state.read(cx);
                if !state.in_workspace() {
                    return;
                }
                let ready = split_ready(state, cx);
                if ready != this.can_split {
                    this.can_split = ready;
                    cx.notify();
                }
            }),
            // The cells name the owner.
            AppModel::observe(&model, PartKind::Config, cx, |this, cx| {
                let own = own_name(&this.model, cx);
                if own != this.own {
                    this.own = own;
                    cx.notify();
                }
            }),
        ];
        let own = own_name(&model, cx);
        Self {
            model,
            _app: app,
            state,
            can_split: false,
            own,
            pressed: None,
            draws: 0,
            _subscriptions: subscriptions,
        }
    }
}

impl SpeakersPart {
    /// The count of the frames that the row drew.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The button of `Split` or `Join` that the left button presses now (a test reads it).
    pub fn pressed(&self) -> Option<&'static str> {
        self.pressed
    }

    /// The left button pressed `Split` or `Join` (`Some`), or went up (`None`).
    fn press(&mut self, button: Option<&'static str>, cx: &mut Context<Self>) {
        if self.pressed != button {
            self.pressed = button;
            cx.notify();
        }
    }

    /// An order of a key of the editor (`onWindowKey` of `Editor.svelte`).
    fn order(&mut self, order: EditorOrder, cx: &mut Context<Self>) {
        let (model, state) = (self.model.clone(), self.state.clone());
        match order {
            EditorOrder::SplitLine => split_now(&model, &state, cx),
            EditorOrder::JoinLine => {
                if let Some(index) = selected_line(state.read(cx)) {
                    join_line(&state, index, cx);
                }
            }
            EditorOrder::HideSpeaker { only } if state.read(cx).in_workspace() => {
                let number = current_speaker(state.read(cx));
                hide_speaker(&model, &state, only, number, cx);
            }
            // In the tab Subtitles the keys 1 to 7 are the speakers, also with no subtitles:
            // then they do nothing (spec section 22.14 rule 1).
            EditorOrder::MoveLine(number) if state.read(cx).in_workspace() => {
                move_line_to(&model, &state, None, number, cx);
            }
            // The orders of the tab `Export` (WP-GP7) and `StartSubtitles`, which the tab
            // `Subtitles` runs.
            EditorOrder::Save
            | EditorOrder::SaveAsNew
            | EditorOrder::Copy
            | EditorOrder::Keep
            | EditorOrder::Target(_)
            | EditorOrder::StartSubtitles
            | EditorOrder::HideSpeaker { .. }
            | EditorOrder::MoveLine(_) => {}
        }
    }
}

impl Render for SpeakersPart {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let c = theme(cx).colors;
        let can_split = split_ready(self.state.read(cx), cx);
        self.can_split = can_split;
        // `Split` and `Join` take no focus at a press (`onpointerdown={preventDefault}`,
        // `Editor.svelte` lines 1905 and 1913): a typed line keeps its typing (spec section
        // 18.9 rule 2), so `Split` splits at the caret. A press with no focus shows no active
        // look in GPUI, so the part shows the pressed look itself until the button goes up.
        let pressing = |id: &'static str, cx: &mut Context<Self>| {
            div()
                .capture_any_mouse_down(cx.listener(
                    move |this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        if event.button == MouseButton::Left {
                            this.press(Some(id), cx);
                        }
                    },
                ))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.press(None, cx)),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.press(None, cx)),
                )
        };
        let (split_box, join_box) = (pressing("line-split", cx), pressing("line-join", cx));
        // CCR 1: `Button::no_focus_press()` (the press takes no focus and keeps the active look)
        // replaces `pressing`, `press` and this look of a press.
        let look = |id: &str| {
            if self.pressed == Some(id) {
                Look::Press
            } else {
                Look::Rest
            }
        };
        let (split_look, join_look) = (look("line-split"), look("line-join"));
        let own = self.own.clone();
        let state = self.state.read(cx);
        // The root fills the box of its cache: the whole width, 1 row of controls.
        let row = div()
            .id("tools-line")
            .role(Role::Toolbar)
            .aria_label("Line")
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .w_full()
            .h(px(size::CONTROL_HEIGHT))
            .whitespace_nowrap();
        if !state.in_workspace() {
            return row;
        }
        let subtitles = subtitles_of(state);
        let line = selected(state).cloned();
        let index = selected_line(state);
        let can_join = index.is_some_and(|i| next_of_speaker(subtitles, i).is_some());
        let free = free_number(state.edits());
        let can_undo = state.can_undo();
        let cells: Vec<Segment<u8>> = subtitles
            .map(|s| s.speakers.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|speaker| {
                let name = speaker.label(&own);
                Segment::new(speaker.number, speaker.number.to_string())
                    .title(format!("Move the line to {name} ({})", speaker.number))
            })
            .collect();
        let checked = line.as_ref().map(|l| l.speaker);
        let range = line.as_ref().map(|l| {
            format!(
                "{} · {}",
                clock(l.start_ms),
                seconds(l.end_ms.saturating_sub(l.start_ms))
            )
        });
        let (model, state) = (self.model.clone(), self.state.clone());
        let split = {
            let (model, state) = (model.clone(), state.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                split_now(&model, &state, cx);
            }
        };
        let join = {
            let state = state.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(index) = index {
                    join_line(&state, index, cx);
                }
            }
        };
        let remove = {
            let state = state.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                remove_selected_line(&state, cx);
            }
        };
        let to = {
            let (model, state) = (model.clone(), state.clone());
            move |number: &u8, _: &mut Window, cx: &mut App| {
                move_line_to(&model, &state, None, *number, cx);
            }
        };
        let new = {
            let (model, state) = (model.clone(), state.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                new_speaker(&model, &state, cx);
            }
        };
        let undo = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| state.undo(cx));
        };
        let new_title: SharedString = match free {
            Some(free) => format!("Move the line to a new speaker ({free})").into(),
            None => "A clip has 7 speakers at most".into(),
        };
        row.child(
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .child(
                    split_box.child(
                        Button::new("line-split", "Split")
                            .hint("Shift+Enter")
                            .title("Split this line at the caret (Shift+Enter)")
                            .look(split_look)
                            .disabled(!can_split)
                            .on_click(split),
                    ),
                )
                .child(
                    join_box.child(
                        Button::new("line-join", "Join")
                            .hint("J")
                            .title("Join with the next line of this speaker (J)")
                            .look(join_look)
                            .disabled(!can_join)
                            .on_click(join),
                    ),
                ),
        )
        .child(
            Button::new("line-remove", "Remove")
                .hint("X")
                .title("Remove this line (X)")
                .disabled(line.is_none())
                .on_click(remove),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .ml(px(size::SPACE_2))
                .child(super::subtitles::label("line-speaker-label", "Speaker", cx))
                .child(Help::new("line-speaker-help", "Speaker", TIP_SPEAKER_KEYS))
                .child(
                    Segmented::new("line-speakers", "Speaker of this line", cells, checked)
                        .disabled(line.is_none())
                        .on_change(to),
                )
                .child(
                    Button::new("line-new", "New")
                        .title(new_title)
                        .disabled(line.is_none() || free.is_none())
                        .on_click(new),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_3))
                .ml_auto()
                .when_some(range, |el, range| {
                    el.child(
                        div()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data("line-range", range)),
                    )
                })
                .child(
                    Button::new("line-undo", "Undo")
                        .hint("Ctrl+Z")
                        .title("Undo (Ctrl+Z)")
                        .disabled(!can_undo)
                        .on_click(undo),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_after_a_moved_line_is_the_next_of_the_list_or_its_first() {
        assert_eq!(next_listed(&[1, 3, 4], 3), Some(4));
        assert_eq!(next_listed(&[1, 3, 4], 4), None);
        // A line that the filter does not list: the first line of the list
        // (`listed[listed.indexOf(index) + 1]` of `moveLineTo`).
        assert_eq!(next_listed(&[1, 3, 4], 2), Some(1));
        assert_eq!(next_listed(&[], 2), None);
    }
}
