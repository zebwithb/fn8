//! The text input (`.input`): one line of text with a caret, a selection with the pointer and
//! the keys, copy, cut, paste and undo, and the input methods of Windows. It follows the text
//! input example of GPUI 0.3.0 (`crates/gpui/examples/input.rs`, Apache-2.0), with the look of
//! the design and the keys of an HTML input.
//!
//! A text input is an entity: a screen creates it once with [`TextInput::new`], draws it as a
//! child, and subscribes to its [`TextInputEvent`]s.
//!
//! The caret moves by what the user sees as 1 character (a grapheme: a flag, an emoji with a
//! skin tone, a letter with a combining accent). Ctrl+Left and Ctrl+Right move by word,
//! Ctrl+Backspace and Ctrl+Delete delete a word, a double click selects a word, Ctrl+Z undoes
//! the last change (a run of typed characters is 1 step), Ctrl+Y and Ctrl+Shift+Z do it again.
//! The line scrolls with the caret. A drag selection goes on outside the box.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    FontWeight, GlobalElementId, Hsla, InspectorElementId, InteractiveElement as _, IntoElement,
    KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    ParentElement as _, Pixels, Point, Render, Role, ShapedLine, SharedString,
    StatefulInteractiveElement as _, Style, Styled as _, Subscription, TextRun, UTF16Selection,
    Window, actions, div, fill, point, prelude::FluentBuilder as _, px, relative, size as area,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::{Look, StyleExt as _, focus_ring};
use crate::theme::{font, size, theme};

actions!(
    fn8_text_input,
    [
        /// Delete the character before the caret or the selection.
        Backspace,
        /// Delete the character after the caret or the selection.
        Delete,
        /// Delete the word before the caret.
        BackspaceWord,
        /// Delete the word after the caret.
        DeleteWord,
        /// Move the caret left.
        Left,
        /// Move the caret right.
        Right,
        /// Move the caret to the start of the word before it.
        WordLeft,
        /// Move the caret to the end of the word after it.
        WordRight,
        /// Extend the selection left.
        SelectLeft,
        /// Extend the selection right.
        SelectRight,
        /// Extend the selection to the start of the word before the caret.
        SelectWordLeft,
        /// Extend the selection to the end of the word after the caret.
        SelectWordRight,
        /// Select the whole text.
        SelectAll,
        /// Move the caret to the start.
        Home,
        /// Move the caret to the end.
        End,
        /// Extend the selection to the start.
        SelectHome,
        /// Extend the selection to the end.
        SelectEnd,
        /// Paste the text of the clipboard.
        Paste,
        /// Cut the selection.
        Cut,
        /// Copy the selection.
        Copy,
        /// Undo the last change.
        Undo,
        /// Do the change again that Ctrl+Z undid.
        Redo,
        /// Enter: the input submits.
        Submit,
        /// Esc: the input tells its owner (a rename ends with no change).
        Cancel,
    ]
);

/// The key context of a text input.
const CONTEXT: &str = "TextInput";
/// The most changes that Ctrl+Z can undo.
const UNDO_DEPTH: usize = 100;
/// The height of the title field (`.input--title`) and of a typed subtitle line
/// (`.sub-edit`: a line of 18 px in a border of 1 px).
const SMALL_HEIGHT: f32 = 20.0;
/// The line of a typed subtitle line (`.sub-edit`).
const LINE_EDIT_LINE: f32 = 18.0;
/// The line height of a bare field as a part of its type size (`.video-text`: 1.2).
const BARE_LINE: f32 = 1.2;

/// The look of a text input ([`TextInput::set_look`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum InputLook {
    /// `.input`: a box of 28 px with a border and the body type.
    #[default]
    Box,
    /// `.input--title`: the rename of a clip title (`ClipCard.svelte` line 233,
    /// `Editor.svelte` line 1650): the full width, 20 px high, the strong body type.
    Title,
    /// `.video-text input` (`Editor.svelte` line 1826, `ui/src/styles/app.css` line 225): no
    /// box (no border, no fill, no padding, no focus ring), bold type of the size in px (a part
    /// of the picture height), a line of 1.2 times the size, the text color of the parent, as
    /// wide as its text.
    Bare(f32),
    /// `.sub-edit` (`SubtitlesPanel.svelte` line 592): a typed subtitle line in a dashed
    /// border of the text color, the caption type on an 18 px line, 20 px high.
    Line,
    /// The rename of the editor title (`.editor-title` with an input of the box look): a box
    /// of 28 px with a border, the subtitle type, as wide as 60 % of its row. Put the input
    /// in the row itself: the look sets its width.
    Heading,
    /// `.sub-hex` (`ColorControl.svelte` line 82): a box of 28 px with a border, the caption
    /// type and a padding of 6 px, so a field of 64 px shows `#RRGGBB` whole.
    Caption,
}

/// The part of its row that a heading input takes ([`InputLook::Heading`]).
const HEADING_SHARE: f32 = 0.6;
/// The padding of a caption input (`.sub-hex`: `0 6px`).
const CAPTION_PAD: f32 = 6.0;

/// Bind the keys of the text input.
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new("ctrl-backspace", BackspaceWord, Some(CONTEXT)),
        KeyBinding::new("ctrl-delete", DeleteWord, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("ctrl-left", WordLeft, Some(CONTEXT)),
        KeyBinding::new("ctrl-right", WordRight, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        KeyBinding::new("home", Home, Some(CONTEXT)),
        KeyBinding::new("end", End, Some(CONTEXT)),
        KeyBinding::new("shift-home", SelectHome, Some(CONTEXT)),
        KeyBinding::new("shift-end", SelectEnd, Some(CONTEXT)),
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-x", Cut, Some(CONTEXT)),
        KeyBinding::new("ctrl-z", Undo, Some(CONTEXT)),
        KeyBinding::new("ctrl-y", Redo, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-z", Redo, Some(CONTEXT)),
        KeyBinding::new("enter", Submit, Some(CONTEXT)),
        // With the Keys list or the queue open, Esc closes the popup first (`App.svelte` line
        // 64): the binding of the input does not match then.
        KeyBinding::new(
            "escape",
            Cancel,
            Some(&format!("{CONTEXT} && !{}", super::POPUP)),
        ),
    ]);
}

/// What a text input tells its screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextInputEvent {
    /// The text changed (a key, a paste, a cut, an undo, an input method).
    Changed(SharedString),
    /// Enter.
    Submitted(SharedString),
    /// Esc. The key goes on to the bindings after it and to the key listeners of the owner.
    Cancelled,
    /// The input lost the focus (a click elsewhere, Tab), with its text: a rename field ends
    /// as the `onblur` of the Svelte fields does.
    Blurred(SharedString),
}

/// The start of the grapheme before `offset` in `text`.
pub(crate) fn previous_grapheme(text: &str, offset: usize) -> usize {
    text[..offset]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(index, _)| index)
}

/// The end of the grapheme at `offset` in `text`.
pub(crate) fn next_grapheme(text: &str, offset: usize) -> usize {
    text[offset..]
        .graphemes(true)
        .next()
        .map_or(text.len(), |grapheme| offset + grapheme.len())
}

/// The start of the word before `offset`: skip the spaces, then the word.
pub(crate) fn previous_word(text: &str, offset: usize) -> usize {
    text[..offset]
        .split_word_bound_indices()
        .rev()
        .find(|(_, word)| !word.trim().is_empty())
        .map_or(0, |(index, _)| index)
}

/// The end of the word after `offset`: skip the spaces, then the word.
pub(crate) fn next_word(text: &str, offset: usize) -> usize {
    text[offset..]
        .split_word_bound_indices()
        .find(|(_, word)| !word.trim().is_empty())
        .map_or(text.len(), |(index, word)| offset + index + word.len())
}

/// The word around `offset` (a double click).
pub(crate) fn word_at(text: &str, offset: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .map(|(index, word)| index..index + word.len())
        .find(|range| range.contains(&offset) || range.end == offset && offset == text.len())
        .unwrap_or(offset..offset)
}

/// The filter of a text input ([`TextInput::set_filter`]): `true` accepts the text.
type TextFilter = Box<dyn Fn(&str) -> bool>;

/// One line of text. See the module doc.
pub struct TextInput {
    focus: FocusHandle,
    aria: SharedString,
    content: SharedString,
    placeholder: SharedString,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    /// How far the line scrolled to the left, so the caret shows.
    scroll_x: Pixels,
    selecting: bool,
    disabled: bool,
    /// The text and the selection before each change, newest last.
    undo: Vec<(SharedString, Range<usize>)>,
    /// The steps that Ctrl+Z took back, newest last; a new change clears them.
    redo: Vec<(SharedString, Range<usize>)>,
    /// The caret after the last typed character of a run of typed characters: a next typed
    /// character there joins the same undo step. `None` after any other change or move.
    typing: Option<usize>,
    /// A change whose resulting text this refuses does not happen ([`Self::set_filter`]).
    filter: Option<TextFilter>,
    /// The most graphemes of the text ([`Self::set_max_chars`]).
    max_chars: Option<usize>,
    /// The text sits at the right edge of the box ([`Self::set_align_end`]).
    align_end: bool,
    /// The look of the field ([`Self::set_look`]).
    look: InputLook,
    /// The loss of the focus sends [`TextInputEvent::Blurred`]; made in the first frame (it
    /// needs the window).
    blur: Option<Subscription>,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    /// An empty text input with the name `aria` for a screen reader.
    pub fn new(aria: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            aria: aria.into(),
            content: SharedString::default(),
            placeholder: SharedString::default(),
            selected: 0..0,
            reversed: false,
            marked: None,
            last_layout: None,
            last_bounds: None,
            scroll_x: px(0.0),
            selecting: false,
            disabled: false,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            filter: None,
            max_chars: None,
            align_end: false,
            look: InputLook::Box,
            blur: None,
        }
    }

    /// Refuse each change (a typed key, a paste, a cut, a delete, a text of the input method)
    /// whose resulting text `accepts` refuses: the text, the caret, the selection and the undo
    /// list stay as they are. The number field allows digits and 1 decimal point.
    pub fn set_filter(&mut self, accepts: impl Fn(&str) -> bool + 'static) {
        self.filter = Some(Box::new(accepts));
    }

    /// The most characters that the user sees (graphemes), as `maxlength` of an HTML input:
    /// typed text beyond it is refused, and a paste is cut to what fits. The name of a speaker
    /// has 24.
    pub fn set_max_chars(&mut self, max: usize) {
        self.max_chars = Some(max);
    }

    /// The text sits at the right edge of the box (`.input--number`). The caret, the
    /// selection, the scroll of a long text and a click land on the right character.
    pub fn set_align_end(&mut self, end: bool) {
        self.align_end = end;
    }

    /// The look of the field: the box of `.input` (the default), the title, a bare field over
    /// the video, or a typed subtitle line ([`InputLook`]). The keys and the events stay.
    pub fn set_look(&mut self, look: InputLook, cx: &mut Context<Self>) {
        if self.look != look {
            self.look = look;
            cx.notify();
        }
    }

    /// The look of the field.
    pub fn look(&self) -> InputLook {
        self.look
    }

    /// Select the whole text, as Ctrl+A does; for example right after the field shows.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.commit_composition();
        self.selected = 0..self.content.len();
        self.reversed = false;
        self.typing = None;
        cx.notify();
    }

    /// The text that the change of the bytes `range` to `new_text` gives, with `new_text` cut
    /// to the room of [`Self::set_max_chars`]; `None` when the filter refuses it or no typed
    /// character fits.
    fn admit(&self, range: &Range<usize>, new_text: &str) -> Option<(SharedString, usize)> {
        let rest = self.content[..range.start].to_owned() + &self.content[range.end..];
        let mut inserted = new_text;
        if let Some(max) = self.max_chars {
            let room = max.saturating_sub(rest.graphemes(true).count());
            let end = new_text
                .grapheme_indices(true)
                .nth(room)
                .map_or(new_text.len(), |(at, _)| at);
            inserted = &new_text[..end];
            if inserted.is_empty() && !new_text.is_empty() {
                return None;
            }
        }
        let next = self.content[..range.start].to_owned() + inserted + &self.content[range.end..];
        if self.filter.as_ref().is_some_and(|accepts| !accepts(&next)) {
            return None;
        }
        Some((next.into(), inserted.len()))
    }

    /// The gray text while the input is empty.
    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>) {
        self.placeholder = placeholder.into();
    }

    /// The text.
    pub fn text(&self) -> &SharedString {
        &self.content
    }

    /// Replace the text; the caret goes to the end. Sends no event and clears the undo list.
    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = text.into();
        self.selected = self.content.len()..self.content.len();
        self.reversed = false;
        self.marked = None;
        self.undo.clear();
        self.redo.clear();
        self.typing = None;
        cx.notify();
    }

    /// The selected byte range of the text.
    pub fn selection(&self) -> Range<usize> {
        self.selected.clone()
    }

    /// A disabled input takes no focus, no text and no key; it loses the focus that it has.
    pub fn set_disabled(&mut self, disabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.focus = self.focus.clone().tab_stop(!disabled);
        if disabled {
            self.selecting = false;
            self.marked = None;
            if self.focus.is_focused(window) {
                window.blur(cx);
            }
        }
        cx.notify();
    }

    fn changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.emit(TextInputEvent::Changed(self.content.clone()));
        cx.notify();
    }

    /// A key or the pointer: an open composition of the input method ends as it is.
    fn commit_composition(&mut self) {
        self.marked = None;
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        if self.selected.is_empty() {
            self.move_to(previous_grapheme(&self.content, self.cursor()), window, cx);
        } else {
            self.move_to(self.selected.start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        if self.selected.is_empty() {
            self.move_to(next_grapheme(&self.content, self.selected.end), window, cx);
        } else {
            self.move_to(self.selected.end, window, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.move_to(previous_word(&self.content, self.cursor()), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.move_to(next_word(&self.content, self.cursor()), window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.select_to(previous_grapheme(&self.content, self.cursor()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.select_to(next_grapheme(&self.content, self.cursor()), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_composition();
        self.select_to(previous_word(&self.content, self.cursor()), window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_composition();
        self.select_to(next_word(&self.content, self.cursor()), window, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all(cx);
        window.notify_text_selection_changed(&self.focus);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.move_to(self.content.len(), window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.select_to(0, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_composition();
        self.select_to(self.content.len(), window, cx);
    }

    /// Delete the selection, or the text from the caret to `to` (a key that deletes). Ctrl+Z
    /// gives back the text and the caret as they were before the delete.
    fn delete_to(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.commit_composition();
        let range = if self.selected.is_empty() {
            let caret = self.cursor();
            if to == caret {
                return;
            }
            caret.min(to)..caret.max(to)
        } else {
            self.selected.clone()
        };
        self.replace_bytes(range, "", false, window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(previous_grapheme(&self.content, self.cursor()), window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(next_grapheme(&self.content, self.cursor()), window, cx);
    }

    fn backspace_word(&mut self, _: &BackspaceWord, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(previous_word(&self.content, self.cursor()), window, cx);
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(next_word(&self.content, self.cursor()), window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.commit_composition();
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            // One line: each line break (CR LF, LF or CR) becomes 1 space.
            let line = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
            self.replace_bytes(self.selected.clone(), &line, false, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected.clone()].to_owned(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.selected.is_empty() {
            return;
        }
        self.commit_composition();
        cx.write_to_clipboard(ClipboardItem::new_string(
            self.content[self.selected.clone()].to_owned(),
        ));
        self.replace_bytes(self.selected.clone(), "", false, window, cx);
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let Some(step) = self.undo.pop() else {
            return;
        };
        let current = (self.content.clone(), self.selected.clone());
        self.redo.push(current);
        self.restore(step, window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let Some(step) = self.redo.pop() else {
            return;
        };
        let current = (self.content.clone(), self.selected.clone());
        self.undo.push(current);
        self.restore(step, window, cx);
    }

    /// Show a step of Ctrl+Z or Ctrl+Y.
    fn restore(
        &mut self,
        (content, selected): (SharedString, Range<usize>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.content = content;
        self.selected = selected;
        self.reversed = false;
        self.marked = None;
        self.typing = None;
        window.notify_text_selection_changed(&self.focus);
        self.changed(window, cx);
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled {
            cx.emit(TextInputEvent::Submitted(self.content.clone()));
        }
    }

    /// Esc: the owner hears it, and the key goes on (a menu of the owner, the speaker name, the
    /// shell when no popup is open).
    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled {
            cx.emit(TextInputEvent::Cancelled);
        }
        cx.propagate();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        self.commit_composition();
        window.focus(&self.focus, cx);
        let at = self.index_for_position(event.position);
        if event.click_count >= 2 {
            let word = word_at(&self.content, at);
            self.move_to(word.start, window, cx);
            self.select_to(word.end, window, cx);
            return;
        }
        self.selecting = true;
        if event.modifiers.shift {
            self.select_to(at, window, cx);
        } else {
            self.move_to(at, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        self.typing = None;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        // A right-aligned text has a negative scroll: a click left of the text gives 0.
        let x = (position.x - bounds.left() + self.scroll_x).max(px(0.0));
        line.closest_index_for_x(x)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.typing = None;
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for ch in self.content.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }

    /// Keep the text and the selection before a change, for Ctrl+Z, and drop the steps of
    /// Ctrl+Y. A typed character at the end of a run of typed characters joins the step of the
    /// run.
    fn remember(&mut self, typed: bool) {
        self.redo.clear();
        let continues =
            typed && self.selected.is_empty() && self.typing == Some(self.selected.start);
        if continues {
            return;
        }
        if self.undo.len() == UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.undo
            .push((self.content.clone(), self.selected.clone()));
    }

    /// Replace the bytes `range` with `new_text` (a key, a paste, a cut, a delete); the caret
    /// goes after the new text. `typed`: a typed character, which can join the undo step of
    /// the run before it.
    fn replace_bytes(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        typed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let Some((content, inserted)) = self.admit(&range, new_text) else {
            return;
        };
        if self.marked.is_none() {
            self.remember(typed);
        }
        self.content = content;
        let caret = range.start + inserted;
        self.selected = caret..caret;
        self.reversed = false;
        self.marked = None;
        self.typing = (typed && inserted > 0).then_some(caret);
        self.changed(window, cx);
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = self.range_from_utf16(&range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One line: a typed line break (Shift+Enter, the Enter of an input method) adds
        // nothing, as in an HTML input.
        let line: std::borrow::Cow<'_, str> = if new_text.contains(['\r', '\n']) {
            new_text.replace(['\r', '\n'], "").into()
        } else {
            new_text.into()
        };
        if line.is_empty() && !new_text.is_empty() {
            return;
        }
        let range = range
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        self.replace_bytes(range, &line, true, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        let Some((content, inserted)) = self.admit(&range, new_text) else {
            return;
        };
        let new_text = &new_text[..inserted];
        if self.marked.is_none() {
            self.remember(false);
        }
        self.typing = None;
        self.content = content;
        self.marked = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let start = self.offset_to_utf16(range.start);
        let inserted = new_text.encode_utf16().count();
        self.selected = new_selected
            .map(|selected| {
                self.range_from_utf16(
                    &(start + selected.start.min(inserted)..start + selected.end.min(inserted)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.reversed = false;
        self.changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.last_layout.as_ref()?;
        if layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range);
        let left = bounds.left() - self.scroll_x;
        Some(Bounds::from_corners(
            point(left + layout.x_for_index(range.start), bounds.top()),
            point(left + layout.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&point)?;
        let layout = self.last_layout.as_ref()?;
        if layout.text != self.content {
            return None;
        }
        let x = (local.x + self.scroll_x).max(px(0.0));
        Some(self.offset_to_utf16(layout.closest_index_for_x(x)))
    }
}

/// The scroll of a line of `line_width` in a box of `width` that keeps the caret at
/// `caret_x` in view, from the scroll `scroll` of the last frame.
pub(crate) fn scroll_for_caret(
    scroll: Pixels,
    caret_x: Pixels,
    line_width: Pixels,
    width: Pixels,
) -> Pixels {
    let room = (width - px(1.0)).max(px(0.0));
    let mut scroll = scroll;
    if caret_x - scroll > room {
        scroll = caret_x - room;
    }
    if caret_x < scroll {
        scroll = caret_x;
    }
    let max = (line_width - room).max(px(0.0));
    scroll.min(max).max(px(0.0))
}

/// The line of text with its caret and selection.
struct TextLine {
    input: Entity<TextInput>,
}

/// The shaped line, its scroll and the quads of one frame.
struct LinePaint {
    line: Option<ShapedLine>,
    scroll_x: Pixels,
    caret: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl gpui::Element for TextLine {
    type RequestLayoutState = ();
    type PrepaintState = LinePaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        let input = self.input.read(cx);
        if let InputLook::Bare(_) = input.look {
            // As wide as the text (`field-sizing: content`), at least 1 character, and the
            // caret after it.
            let text = window.text_style();
            let font_size = text.font_size.to_pixels(window.rem_size());
            let shown = if input.content.is_empty() {
                input.placeholder.clone()
            } else {
                input.content.clone()
            };
            let width = |line: SharedString, window: &mut Window| {
                let run = TextRun {
                    len: line.len(),
                    font: text.font(),
                    color: text.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                window
                    .text_system()
                    .shape_line(line, font_size, &[run], None)
                    .width
            };
            let one = width("0".into(), window);
            style.size.width = (width(shown, window).max(one) + px(1.0)).into();
        }
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> LinePaint {
        let c = theme(cx).colors;
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected = input.selected.clone();
        let cursor = input.cursor();
        let focused = input.focus.is_focused(window) && !input.disabled;
        let style = window.text_style();
        let (shown, color) = if content.is_empty() {
            (input.placeholder.clone(), c.text_tertiary.into())
        } else if input.disabled {
            (content, c.text_disabled.into())
        } else {
            (content, style.color)
        };
        let run = TextRun {
            len: shown.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let composing = input.marked.is_some() && !input.content.is_empty();
        let show_selection = focused && !selected.is_empty() && !input.content.is_empty();
        let runs = match input.marked.as_ref() {
            // The text of an input method: underlined, in the text color, with no selection
            // fill under it, so it stays readable.
            Some(marked) if composing => [
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(gpui::UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: shown.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            // The selected text is in `--on-inv` on the inverse fill (`::selection`).
            _ if show_selection => [
                TextRun {
                    len: selected.start,
                    ..run.clone()
                },
                TextRun {
                    len: selected.end - selected.start,
                    color: c.on_inv.into(),
                    ..run.clone()
                },
                TextRun {
                    len: shown.len() - selected.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            _ => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(shown, font_size, &runs, None);
        // The caret of an empty right-aligned input is at the right edge.
        let caret_x = if input.content.is_empty() {
            if input.align_end { line.width } else { px(0.0) }
        } else {
            line.x_for_index(cursor)
        };
        let room = (bounds.size.width - px(1.0)).max(px(0.0));
        let scroll_x = if input.align_end && line.width <= room {
            // A right-aligned line that fits: a negative scroll puts its end at the right edge.
            line.width - room
        } else if input.content.is_empty() {
            px(0.0)
        } else {
            // A line that does not fit scrolls as a left-aligned one: the caret stays in view.
            scroll_for_caret(
                input.scroll_x.max(px(0.0)),
                caret_x,
                line.width,
                bounds.size.width,
            )
        };
        let left = bounds.left() - scroll_x;
        let (selection, caret) = if show_selection && !composing {
            let quad = fill(
                Bounds::from_corners(
                    point(left + line.x_for_index(selected.start), bounds.top()),
                    point(left + line.x_for_index(selected.end), bounds.bottom()),
                ),
                c.inv,
            );
            (Some(quad), None)
        } else if focused {
            // The caret has the text color; a bare field takes the color of its parent.
            let caret_color: Hsla = if matches!(input.look, InputLook::Bare(_)) {
                style.color
            } else {
                c.text.into()
            };
            let caret = fill(
                Bounds::new(
                    point(left + caret_x, bounds.top()),
                    area(px(1.0), bounds.size.height),
                ),
                caret_color,
            );
            (None, Some(caret))
        } else {
            (None, None)
        };
        LinePaint {
            line: Some(line),
            scroll_x,
            caret,
            selection,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        paint: &mut LinePaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus, selecting) = {
            let input = self.input.read(cx);
            (input.focus.clone(), input.selecting)
        };
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = paint.selection.take() {
            window.paint_quad(selection);
        }
        let Some(line) = paint.line.take() else {
            return;
        };
        let scroll_x = paint.scroll_x;
        if let Err(error) = line.paint(
            point(bounds.left() - scroll_x, bounds.top()),
            window.line_height(),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        ) {
            tracing::warn!("cannot paint the text of an input: {error}");
        }
        if let Some(caret) = paint.caret.take() {
            window.paint_quad(caret);
        }
        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
            input.scroll_x = scroll_x;
        });
        if selecting {
            // The drag of a selection follows the pointer outside the box until the release.
            let input = self.input.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                input.update(cx, |input, cx| {
                    if !input.selecting {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        input.selecting = false;
                        return;
                    }
                    let at = input.index_for_position(event.position);
                    input.select_to(at, window, cx);
                });
            });
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        if self.blur.is_none() {
            self.blur = Some(cx.on_blur(&self.focus, window, |this, _, cx| {
                cx.emit(TextInputEvent::Blurred(this.content.clone()));
            }));
        }
        let focused = self.focus.is_focused(window);
        let bare = matches!(self.look, InputLook::Bare(_));
        let ring = (!bare)
            .then(|| focus_ring(&self.focus, size::LINE, Look::Rest, window, cx))
            .flatten();
        let border = if self.disabled {
            c.stroke
        } else if focused || self.look == InputLook::Line {
            c.text
        } else {
            c.stroke_control
        };
        let look = self.look;
        div()
            .id("text-input")
            .role(Role::TextInput)
            .aria_label(self.aria.clone())
            .aria_value(self.content.clone())
            .aria_placeholder(self.placeholder.clone())
            .key_context(CONTEXT)
            .when(!self.disabled, |el| {
                el.track_focus(&self.focus)
                    .cursor(CursorStyle::IBeam)
                    .when(!bare, |el| el.hover(|s| s.border_color(c.text)))
                    .on_action(cx.listener(Self::backspace))
                    .on_action(cx.listener(Self::delete))
                    .on_action(cx.listener(Self::backspace_word))
                    .on_action(cx.listener(Self::delete_word))
                    .on_action(cx.listener(Self::left))
                    .on_action(cx.listener(Self::right))
                    .on_action(cx.listener(Self::word_left))
                    .on_action(cx.listener(Self::word_right))
                    .on_action(cx.listener(Self::select_left))
                    .on_action(cx.listener(Self::select_right))
                    .on_action(cx.listener(Self::select_word_left))
                    .on_action(cx.listener(Self::select_word_right))
                    .on_action(cx.listener(Self::on_select_all))
                    .on_action(cx.listener(Self::home))
                    .on_action(cx.listener(Self::end))
                    .on_action(cx.listener(Self::select_home))
                    .on_action(cx.listener(Self::select_end))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::cut))
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::undo))
                    .on_action(cx.listener(Self::redo))
                    .on_action(cx.listener(Self::submit))
                    .on_action(cx.listener(Self::cancel))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            })
            .relative()
            .flex()
            .items_center()
            .map(|el| match look {
                InputLook::Box => el
                    .h(px(size::CONTROL_HEIGHT))
                    .px(px(size::SPACE_2))
                    .border(px(size::LINE))
                    .border_color(border)
                    .bg(c.control)
                    .type_style(font::BODY),
                InputLook::Title => el
                    .w_full()
                    .h(px(SMALL_HEIGHT))
                    .px(px(size::SPACE_1))
                    .border(px(size::LINE))
                    .border_color(border)
                    .bg(c.control)
                    .type_style(font::BODY_STRONG),
                InputLook::Line => el
                    .h(px(SMALL_HEIGHT))
                    .px(px(size::SPACE_1))
                    .border(px(size::LINE))
                    .border_dashed()
                    .border_color(border)
                    .bg(c.control)
                    .type_style(font::CAPTION)
                    .line_height(px(LINE_EDIT_LINE)),
                InputLook::Heading => el
                    .w(relative(HEADING_SHARE))
                    .flex_none()
                    .h(px(size::CONTROL_HEIGHT))
                    .px(px(size::SPACE_2))
                    .border(px(size::LINE))
                    .border_color(border)
                    .bg(c.control)
                    .type_style(font::SUBTITLE),
                InputLook::Caption => el
                    .h(px(size::CONTROL_HEIGHT))
                    .px(px(CAPTION_PAD))
                    .border(px(size::LINE))
                    .border_color(border)
                    .bg(c.control)
                    .type_style(font::CAPTION),
                // The size of a text over the video is a part of the picture height, not a
                // step of the type scale.
                InputLook::Bare(type_size) => el
                    .text_size(px(type_size))
                    .line_height(px(type_size * BARE_LINE))
                    .font_weight(FontWeight::BOLD),
            })
            .when(!bare || self.disabled, |el| {
                el.text_color(if self.disabled {
                    c.text_disabled
                } else {
                    c.text
                })
            })
            // The line is clipped to the box; the focus ring outside the box is not.
            .child(
                div()
                    .flex()
                    .map(|el| {
                        if bare {
                            el.flex_none()
                        } else {
                            el.flex_1().min_w_0()
                        }
                    })
                    .overflow_hidden()
                    .child(TextLine { input: cx.entity() }),
            )
            .children(ring)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes_keep_a_flag_and_an_accent_whole() {
        let flag = "a\u{1F1F3}\u{1F1F1}";
        assert_eq!(previous_grapheme(flag, flag.len()), 1);
        let accent = "e\u{301}x";
        assert_eq!(next_grapheme(accent, 0), 3);
    }

    #[test]
    fn words_skip_the_spaces() {
        let text = "Ace on  Ascent";
        assert_eq!(previous_word(text, text.len()), 8);
        assert_eq!(previous_word(text, 8), 4);
        assert_eq!(next_word(text, 0), 3);
        assert_eq!(next_word(text, 3), 6);
        assert_eq!(word_at(text, 9), 8..14);
    }

    #[test]
    fn the_scroll_keeps_the_caret_in_the_box() {
        // A caret at 300 px in a box of 240 px: the line scrolls 61 px.
        assert_eq!(
            scroll_for_caret(px(0.0), px(300.0), px(300.0), px(240.0)),
            px(61.0)
        );
        // Home: the caret at 0 scrolls back.
        assert_eq!(
            scroll_for_caret(px(61.0), px(0.0), px(300.0), px(240.0)),
            px(0.0)
        );
    }
}
