//! The name of a speaker (`SpeakerName.svelte`, `design/v2/spec.md` section 22.6): the number
//! cell and the name that the user types. WP-GP6 (a lane of the timeline) and WP-GP8 (the
//! panel of the subtitles) use it.
//!
//! - [`SpeakerCell`] (`.spk-cell`): the number of a speaker in a square of 16 px, dashed when
//!   fn8 is not sure of the speaker of a line. No hue.
//! - [`SpeakerName`]: an entity with the cell and the name. A click selects the speaker
//!   ([`SpeakerNameEvent::Select`]); a double click or Enter starts the typing
//!   ([`SpeakerName::start`]): a field with the name selected, at most
//!   [`MAX_SPEAKER_NAME`] characters. While the user types, a list below the field has each
//!   voice that fn8 remembers whose name starts with the typed letters (at most 5); Down and Up
//!   move in it, Enter takes the voice ([`SpeakerNameEvent::Take`]). Enter ends the typing
//!   with the new name, Esc keeps the old name ([`SpeakerNameEvent::End`] with `None`), Tab and
//!   a click outside end it with the new name. The screen makes an empty name `Speaker` and
//!   the number again (`fn8_types::edit::Speaker::label`). The list opens above the field
//!   when the window has no room below it, as a menu of the kit does.
//! - The screen sets the rest: [`SpeakerName::set_number`] (the panel shows another speaker),
//!   [`SpeakerName::set_hidden`] (`.tl-row--speaker.is-hidden`),
//!   [`SpeakerName::set_large`] (`.spk-block .spk-name`), [`SpeakerName::set_current`]
//!   (`.is-current`) and [`SpeakerName::cancel`] (the typing ends from outside, with no event,
//!   as the field of Svelte goes when `typing` turns false).

use fn8_subtitles::VoiceInfo;
use fn8_types::edit::MAX_SPEAKER_NAME;
use gpui::{
    Anchor, AnchoredPositionMode, App, AppContext as _, Bounds, Context, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    point, prelude::FluentBuilder as _, px, size as area,
};

use super::{
    Icon, KEY_CAPTURE, Look, PRESS, StyleExt as _, TextInput, TextInputEvent, data, focus_ring,
    key, tip_view,
};
use crate::icons::IconName;
use crate::theme::{font, size, theme};

/// The most voices in the list below the field.
pub const MAX_VOICES: usize = 5;
/// The side of a number cell (`.spk-cell`).
pub const CELL: f32 = 16.0;

/// The number of a speaker in a square: its mark in the UI, and the key that moves a line to
/// it.
#[derive(IntoElement)]
pub struct SpeakerCell {
    id: ElementId,
    number: u32,
    unsure: bool,
    hidden: bool,
}

impl SpeakerCell {
    /// The cell of speaker `number`.
    pub fn new(id: impl Into<ElementId>, number: u32) -> Self {
        Self {
            id: id.into(),
            number,
            unsure: false,
            hidden: false,
        }
    }

    /// fn8 is not sure of the speaker of this line (`.is-unsure`): a dashed frame, normal
    /// weight.
    pub fn unsure(mut self, unsure: bool) -> Self {
        self.unsure = unsure;
        self
    }

    /// The speaker is hidden on the video (`.tl-row--speaker.is-hidden .spk-cell`): a gray
    /// number and a light frame.
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
}

impl RenderOnce for SpeakerCell {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let (fg, border) = if self.hidden {
            (c.text_tertiary, c.stroke)
        } else {
            (c.text, c.stroke_control)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(CELL))
            .border(px(size::LINE))
            .border_color(border)
            .text_color(fg)
            .type_style(font::CAPTION_STRONG)
            .line_height(px(CELL - 2.0 * size::LINE))
            .when(self.unsure, |el| {
                el.border_dashed().font_weight(FontWeight::NORMAL)
            })
            .child(data(self.id, self.number.to_string()))
    }
}

/// The voices of `voices` that the typed `text` can take: not the voice of the owner, not a
/// refused voice, not the current name, and a name that starts with the typed letters (no
/// case), at most [`MAX_VOICES`]. The rule of `SpeakerName.svelte` (`matches`).
pub fn voice_matches<'a>(
    voices: &'a [VoiceInfo],
    refused: &[String],
    label: &str,
    text: &str,
) -> Vec<&'a VoiceInfo> {
    let typed = text.trim().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    voices
        .iter()
        .filter(|voice| {
            !voice.own
                && !refused.contains(&voice.id)
                && voice.name.to_lowercase().starts_with(&typed)
                && voice.name != label
        })
        .take(MAX_VOICES)
        .collect()
}

/// The text of the field when the typing starts: empty for `Speaker` and a number.
pub fn start_text(label: &str) -> &str {
    if label.starts_with("Speaker ") {
        ""
    } else {
        label
    }
}

/// What a speaker name tells its screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeakerNameEvent {
    /// A click on the name: select the speaker.
    Select,
    /// The typing started.
    Start,
    /// The typing ended: the new name, or `None` for Esc.
    End(Option<SharedString>),
    /// A voice of the list: its ID. The typing ended.
    Take(String),
}

/// The cell and the name of 1 speaker. See the module doc.
pub struct SpeakerName {
    number: u32,
    label: SharedString,
    voices: Vec<VoiceInfo>,
    refused: Vec<String>,
    current: bool,
    hidden: bool,
    large: bool,
    typing: bool,
    /// The voice of the list with the keyboard focus, or `None` (the field).
    active: Option<usize>,
    focus: FocusHandle,
    input: Entity<TextInput>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SpeakerNameEvent> for SpeakerName {}

impl Focusable for SpeakerName {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SpeakerName {
    /// The name of speaker `number` that shows `label` (`Speaker 4` for a speaker with no
    /// name).
    pub fn new(
        number: u32,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (input, subscriptions) = Self::field(number, window, cx);
        Self {
            number,
            label: label.into(),
            voices: Vec::new(),
            refused: Vec::new(),
            current: false,
            hidden: false,
            large: false,
            typing: false,
            active: None,
            focus: cx.focus_handle().tab_stop(true),
            input,
            _subscriptions: subscriptions,
        }
    }

    /// The field of speaker `number` with its events.
    fn field(
        number: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextInput>, Vec<Subscription>) {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(format!("Name of speaker {number}"), cx);
            input.set_max_chars(MAX_SPEAKER_NAME);
            input
        });
        let field = input.focus_handle(cx);
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                TextInputEvent::Changed(_) => this.typed(cx),
                TextInputEvent::Submitted(text) => {
                    let text = text.clone();
                    this.enter(text, window, cx);
                }
                // Esc and the loss of the focus: the keys of the field and the blur below.
                TextInputEvent::Cancelled | TextInputEvent::Blurred(_) => {}
            }),
            cx.on_blur(&field, window, |this, window, cx| {
                if this.typing {
                    let text = this.input.read(cx).text().clone();
                    this.end(Some(text), false, window, cx);
                }
            }),
        ];
        (input, subscriptions)
    }

    /// The number of the speaker that shows (the panel shows the speaker of another line).
    /// A typing of the old speaker ends with no event ([`Self::cancel`]).
    pub fn set_number(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        if number == self.number {
            return;
        }
        self.cancel(window, cx);
        self.number = number;
        let (input, subscriptions) = Self::field(number, window, cx);
        self.input = input;
        self._subscriptions = subscriptions;
        cx.notify();
    }

    /// The number of the speaker.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The speaker is hidden on the video (`.tl-row--speaker.is-hidden`): a gray name and
    /// number.
    pub fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if hidden != self.hidden {
            self.hidden = hidden;
            cx.notify();
        }
    }

    /// The name in the panel of the subtitles (`.spk-block .spk-name`): the body type, bold.
    pub fn set_large(&mut self, large: bool, cx: &mut Context<Self>) {
        if large != self.large {
            self.large = large;
            cx.notify();
        }
    }

    /// End the typing from outside (another speaker, another action): the field goes with no
    /// event, and the name takes the focus that the field had.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.typing {
            return;
        }
        self.typing = false;
        self.active = None;
        if self.input.focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// The name that shows.
    pub fn label(&self) -> &SharedString {
        &self.label
    }

    /// The user types the name now.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// The text of the field.
    pub fn text<'a>(&self, cx: &'a App) -> &'a SharedString {
        self.input.read(cx).text()
    }

    /// The voices of the list ([`voice_matches`]) for the typed text.
    pub fn matches(&self, cx: &App) -> Vec<&VoiceInfo> {
        voice_matches(&self.voices, &self.refused, &self.label, self.text(cx))
    }

    /// Show `label`.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if label != self.label {
            self.label = label;
            cx.notify();
        }
    }

    /// The voices that fn8 remembers, and the voices that this speaker is not (`Not Mira`).
    pub fn set_voices(
        &mut self,
        voices: Vec<VoiceInfo>,
        refused: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if voices == self.voices && refused == self.refused {
            return;
        }
        self.voices = voices;
        self.refused = refused;
        cx.notify();
    }

    /// The speaker that the right panel shows (`.is-current`): the name is bold.
    pub fn set_current(&mut self, current: bool, cx: &mut Context<Self>) {
        if current != self.current {
            self.current = current;
            cx.notify();
        }
    }

    /// Start the typing: the field has the name (empty for `Speaker` and a number), selected.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing {
            return;
        }
        self.typing = true;
        self.active = None;
        let text: SharedString = start_text(&self.label).to_owned().into();
        self.input.update(cx, |input, cx| {
            input.set_text(text, cx);
            input.select_all(cx);
        });
        let field = self.input.focus_handle(cx);
        window.focus(&field, cx);
        cx.emit(SpeakerNameEvent::Start);
        cx.notify();
    }

    /// The text changed: the list starts with no active voice.
    fn typed(&mut self, cx: &mut Context<Self>) {
        self.active = None;
        cx.notify();
    }

    /// Enter in the field: the active voice, or the end with the text.
    fn enter(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.typing {
            return;
        }
        let voice = self
            .active
            .and_then(|index| self.matches(cx).get(index).map(|voice| voice.id.clone()));
        match voice {
            Some(id) => self.take(id, window, cx),
            None => self.end(Some(text), true, window, cx),
        }
    }

    /// Take the voice `id`: the typing ends.
    fn take(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.typing = false;
        self.active = None;
        window.focus(&self.focus, cx);
        cx.emit(SpeakerNameEvent::Take(id));
        cx.notify();
    }

    /// End the typing with `name` (`None`: Esc). `refocus`: the name takes the focus back.
    fn end(
        &mut self,
        name: Option<SharedString>,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.typing {
            return;
        }
        self.typing = false;
        self.active = None;
        if refocus {
            window.focus(&self.focus, cx);
        }
        cx.emit(SpeakerNameEvent::End(name));
        cx.notify();
    }

    /// The keys of the field: Down, Up, Esc, Tab and Shift+Tab.
    fn field_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.matches(cx).len();
        let shift = event.keystroke.modifiers.shift;
        match key(event) {
            Some("down") if count > 0 => {
                self.active = Some(self.active.map_or(0, |a| (a + 1).min(count - 1)));
            }
            Some("up") if self.active.is_some() => {
                self.active = self.active.and_then(|a| a.checked_sub(1));
            }
            Some("escape") => self.end(None, true, window, cx),
            Some("tab") => {
                let text = self.input.read(cx).text().clone();
                self.end(Some(text), false, window, cx);
                // The order of the frame that drew the field: the next stop after it.
                if shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The list of the voices below the field (above it when the window has no room below):
    /// the place of a menu of the kit (`menu::below`), from the height of the field.
    fn voice_list(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let c = theme(cx).colors;
        let items: Vec<_> = self
            .matches(cx)
            .into_iter()
            .enumerate()
            .map(|(index, voice)| (index, voice.id.clone(), voice.name.clone()))
            .collect();
        if items.is_empty() {
            return None;
        }
        let rows = items.into_iter().map(|(index, id, name)| {
            let active = self.active == Some(index);
            let (bg, fg) = if active {
                (Some(c.inv), c.on_inv)
            } else {
                (None, c.text)
            };
            let title: SharedString = format!("This speaker is {name}").into();
            div()
                .id(SharedString::from(format!("voice-{index}")))
                .role(Role::MenuItem)
                .aria_label(SharedString::from(name.clone()))
                .aria_selected(active)
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(size::CONTROL_HEIGHT))
                .px(px(size::SPACE_3))
                .whitespace_nowrap()
                .when_some(bg, |el, bg| el.bg(bg))
                .text_color(fg)
                .hover(|s| s.bg(c.inv).text_color(c.on_inv))
                .cursor_pointer()
                .tooltip(move |_, cx| tip_view(title.clone(), cx))
                // A press takes the voice before the field loses the focus.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.take(id.clone(), window, cx);
                    }),
                )
                .child(Icon::new(IconName::Voice, fg).size(12.0))
                .child(data(
                    SharedString::from(format!("voice-name-{index}")),
                    name,
                ))
        });
        let list = div()
            .id("voices")
            .debug_selector(|| "speaker-voices".to_owned())
            .role(Role::Menu)
            .aria_label("Voices")
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(168.0))
            .py(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .type_style(font::BODY)
            .children(rows);
        let field = Bounds::new(
            point(px(0.0), px(0.0)),
            area(px(0.0), px(size::CONTROL_HEIGHT)),
        );
        Some(
            div().absolute().top_0().left_0().size_0().child(
                deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .attach(field, Anchor::BottomLeft)
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.0), px(size::SPACE_1)))
                        .child(list),
                )
                .with_priority(1),
            ),
        )
    }
}

impl Render for SpeakerName {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let number = self.number;
        let row = div()
            .id("speaker")
            .key_context(PRESS)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(size::SPACE_2))
            .child(SpeakerCell::new("cell", number).hidden(self.hidden));
        if self.typing {
            let list = self.voice_list(cx);
            return row
                .child(
                    div()
                        .id("typing")
                        .debug_selector(move || format!("speaker-typing-{number}"))
                        .key_context(KEY_CAPTURE)
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .on_key_down(cx.listener(Self::field_key))
                        .child(self.input.clone())
                        .children(list),
                )
                .into_any_element();
        }
        let ring = focus_ring(&self.focus, 0.0, Look::Rest, window, cx);
        let label = self.label.clone();
        let title: SharedString =
            format!("{label}: Enter or a double-click changes the name").into();
        row.child(
            div()
                .id("name")
                .debug_selector(|| format!("speaker-name-{number}"))
                .role(Role::Button)
                .aria_label(label.clone())
                .track_focus(&self.focus)
                .relative()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(if self.hidden { c.text_tertiary } else { c.text })
                .map(|el| {
                    if self.large {
                        el.type_style(font::BODY_STRONG)
                    } else {
                        el.type_style(font::CAPTION)
                            .when(self.current, |el| el.font_weight(FontWeight::BOLD))
                    }
                })
                .cursor_pointer()
                .hover(|s| s.underline())
                .tooltip(move |_, cx| tip_view(title.clone(), cx))
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                    cx.emit(SpeakerNameEvent::Select);
                    if event.click_count() >= 2 {
                        this.start(window, cx);
                    }
                }))
                .on_key_down(cx.listener(|this, event, window, cx| match key(event) {
                    Some("enter") => {
                        cx.stop_propagation();
                        this.start(window, cx);
                    }
                    // Space selects, as a click of the button does.
                    Some("space") => {
                        cx.stop_propagation();
                        cx.emit(SpeakerNameEvent::Select);
                    }
                    _ => {}
                }))
                .child(data("label", label))
                .children(ring),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, name: &str, own: bool) -> VoiceInfo {
        VoiceInfo {
            id: id.into(),
            name: name.into(),
            color: "#FFFFFF".into(),
            own,
            clips: 3,
            last_unix_ms: 0,
        }
    }

    #[test]
    fn the_list_has_the_voices_that_start_with_the_typed_letters() {
        let voices = vec![
            voice("own", "Sam", true),
            voice("a", "Mira", false),
            voice("b", "Max", false),
            voice("c", "Mo", false),
        ];
        let names = |found: Vec<&VoiceInfo>| -> Vec<String> {
            found.into_iter().map(|v| v.name.clone()).collect()
        };
        assert_eq!(
            names(voice_matches(&voices, &[], "Speaker 2", " m")),
            ["Mira", "Max", "Mo"]
        );
        assert_eq!(
            names(voice_matches(&voices, &["b".into()], "Mo", "M")),
            ["Mira"]
        );
        assert!(
            voice_matches(&voices, &[], "Speaker 2", "s").is_empty(),
            "never the owner"
        );
        assert!(voice_matches(&voices, &[], "Speaker 2", "  ").is_empty());
    }

    #[test]
    fn the_field_starts_empty_for_a_speaker_with_no_name() {
        assert_eq!(start_text("Speaker 4"), "");
        assert_eq!(start_text("Mira"), "Mira");
    }
}
