//! The part of the editor over the video for the edits on the picture (`Editor.svelte`, the
//! picture box): the crop frame with its shades, and the text item at the playhead with its
//! drag, its typing and its tools (`S`, `M`, `L`, `Remove text`).
//!
//! WP-GP6 draws it over the picture box, in the size of [`EditorState::picture_size`], below
//! the subtitles ([`super::video_subs`]). It reads and changes the shared state of the editor
//! only through [`EditorState`]. It draws again for the playhead only when the text item that
//! the picture shows changes.

use std::cell::RefCell;
use std::rc::Rc;

use fn8_types::edit::TextSize;
use fn8_view::edits::{
    TextPatch, add_text as add_text_item, crop_width, remove_text, set_crop, set_text,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, DispatchPhase, ElementId, Entity, Focusable as _, FontWeight,
    HitboxBehavior, HitboxId, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, px,
};

use super::timeline::{CHAR_WIDTH, frame_of, shown_text, text_half_width};
use super::{EditorEvent, EditorPart, EditorState, Selection};
use crate::icons::IconName;
use crate::kit::{
    IconButton, InputLook, Segment, Segmented, StyleExt as _, TextInput, TextInputEvent, data,
    focus_ring, key, use_focus,
};
use crate::model::AppModel;
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The longest text of a text item (`maxlength` of the field).
pub const MAX_TEXT: usize = 200;
/// The padding of a text item: 2 px above and below, 6 px at each side.
const PAD_X: f32 = 6.0;
const PAD_Y: f32 = 2.0;
/// The edge of a text item: 0.06 of its font size (`text-shadow` of `.video-text`).
const EDGE: f32 = 0.06;

/// A drag on the picture: a text item, or the crop frame.
#[derive(Clone, Copy, Debug)]
enum PictureDrag {
    Text {
        index: usize,
        from: Point<Pixels>,
        start: (f64, f64),
    },
    Crop {
        from: Pixels,
        start: f64,
    },
}

/// The part of the editor over the video for the crop frame and the text items.
pub struct VideoTextsPart {
    state: Entity<EditorState>,
    input: Entity<TextInput>,
    /// The text item that the picture shows, for the observer of the playhead.
    shown: Option<usize>,
    drag: Rc<RefCell<Option<PictureDrag>>>,
    capture: Rc<std::cell::Cell<Option<HitboxId>>>,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for VideoTextsPart {
    fn new(
        _model: Entity<AppModel>,
        _app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new("Text", cx);
            input.set_max_chars(MAX_TEXT);
            input
        });
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            cx.observe(&playhead, |this, _, cx| {
                let shown = this.shown_now(cx);
                if shown != this.shown {
                    this.shown = shown;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&state, window, |this, _, event, window, cx| {
                this.on_state(event, window, cx);
            }),
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                TextInputEvent::Changed(text) => this.typed(text, cx),
                TextInputEvent::Submitted(_)
                | TextInputEvent::Cancelled
                | TextInputEvent::Blurred(_) => this.end_typing(window, cx),
            }),
        ];
        Self {
            state,
            input,
            shown: None,
            drag: Rc::new(RefCell::new(None)),
            capture: Rc::new(std::cell::Cell::new(None)),
            _subscriptions: subscriptions,
        }
    }
}

/// `Text` (T, `textTool`): a text item at the playhead, selected, with its typing.
pub fn add_text(state: &Entity<EditorState>, _window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        let (Some(edits), Some(clip)) = (state.edits(), state.clip()) else {
            return;
        };
        let Some((next, index)) = add_text_item(
            edits,
            state.playhead_ms(cx),
            clip.width,
            clip.height,
            clip.duration_ms,
        ) else {
            return;
        };
        state.commit(Some(next), None, cx);
        state.select(Selection::Text(index), cx);
        state.set_editing(true, cx);
    });
}

/// The width of `text` at text size `size` in px of a picture of `height` px.
fn text_width(text: &str, size: TextSize, height: u32) -> f64 {
    text.chars().count() as f64 * CHAR_WIDTH * size.height_fraction() * f64::from(height)
}

/// Move the crop to `value` (`moveCrop`): the text items stay inside the frame.
fn move_crop(state: &Entity<EditorState>, value: f64, cx: &mut App) {
    state.update(cx, |state, cx| {
        let (Some(edits), Some(clip)) = (state.edits(), state.clip()) else {
            return;
        };
        let (width, height) = (clip.width, clip.height);
        let next = set_crop(edits, Some(value), width, height, |index| {
            text_half_width(edits, index, width, height)
        });
        state.commit(next, Some("crop"), cx);
    });
}

impl VideoTextsPart {
    /// The text item that the picture shows now.
    fn shown_now(&self, cx: &App) -> Option<usize> {
        let state = self.state.read(cx);
        let edits = state.edits()?;
        shown_text(edits, state.selection(), state.playhead_ms(cx))
    }

    fn on_state(&mut self, event: &EditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Editing => {
                let state = self.state.read(cx);
                if let (true, Selection::Text(index)) = (state.editing(), state.selection()) {
                    self.start_typing(index, window, cx);
                }
            }
            // Another clip: a drag of a text item or of the crop frame of the clip before ends,
            // so its next move changes nothing of this clip.
            EditorEvent::Clip => self.left(window),
            _ => {}
        }
        match event {
            EditorEvent::Editing
            | EditorEvent::Edits
            | EditorEvent::Loaded
            | EditorEvent::Clip
            | EditorEvent::Selection
            | EditorEvent::Picture => {}
            _ => return,
        }
        self.shown = self.shown_now(cx);
        cx.notify();
    }

    /// The field of the text item `index` takes the text and the focus.
    fn start_typing(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (Some(edits), Some(clip)) = (state.edits(), state.clip()) else {
            return;
        };
        let Some(item) = edits.texts.get(index) else {
            return;
        };
        let text = item.text.clone();
        let size = item.size;
        let height = clip.height;
        // The text is not wider than the picture or the crop frame (spec section 6.12 rule 4).
        let room = if edits.crop_9x16.is_some() {
            f64::from(crop_width(clip.width, clip.height))
        } else {
            f64::from(clip.width)
        };
        let font_px = font_px(item.size, state.picture_size().height);
        self.input.update(cx, |input, cx| {
            input.set_filter(move |text| {
                !text.contains(['\r', '\n']) && text_width(text, size, height) <= room
            });
            input.set_look(InputLook::Bare(font_px), cx);
            input.set_text(text, cx);
        });
        let focus = self.input.focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// The text of the field changed: each change shows on the picture at once.
    fn typed(&mut self, text: &SharedString, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let Selection::Text(index) = state.selection() else {
                return;
            };
            let next = state.edits().and_then(|edits| {
                set_text(
                    edits,
                    index,
                    &TextPatch {
                        text: Some(text.to_string()),
                        ..TextPatch::default()
                    },
                )
            });
            let key = TEXT_KEYS[index.min(TEXT_KEYS.len() - 1)];
            state.commit(next, Some(key), cx);
        });
    }

    /// The end of the typing (`endTyping`, spec section 6.12 rule 2): a text item with no text
    /// goes away.
    fn end_typing(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        end_typing(&self.state, cx);
    }

    /// The editor was left: a drag on the picture in work ends, so a press after the next open
    /// moves nothing of it.
    pub fn left(&mut self, window: &mut Window) {
        if self.drag.borrow_mut().take().is_some() {
            window.release_pointer();
        }
    }
}

/// The end of the typing of the selected item (`endTyping`, spec section 6.12 rule 2; also the
/// typing of a line ends): a text item with no text goes away.
pub fn end_typing(state: &Entity<EditorState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        if !state.editing() {
            return;
        }
        state.set_editing(false, cx);
        let Selection::Text(index) = state.selection() else {
            return;
        };
        let empty = state
            .edits()
            .and_then(|edits| edits.texts.get(index))
            .is_some_and(|text| text.text.trim().is_empty());
        if empty {
            let next = state.edits().and_then(|edits| remove_text(edits, index));
            state.commit(next, None, cx);
            state.select(Selection::None, cx);
        }
    });
}

/// The keys of the undo steps of the typing of a text item (`text-<index>`).
const TEXT_KEYS: [&str; 8] = [
    "text-0", "text-1", "text-2", "text-3", "text-4", "text-5", "text-6", "text-7+",
];
/// The keys of the undo steps of a move of a text item (`text-move-<index>`).
const MOVE_KEYS: [&str; 8] = [
    "text-move-0",
    "text-move-1",
    "text-move-2",
    "text-move-3",
    "text-move-4",
    "text-move-5",
    "text-move-6",
    "text-move-7+",
];

/// The font size of a text item of `size` on a picture of `height` px.
fn font_px(size: TextSize, height: Pixels) -> f32 {
    size.height_fraction() as f32 * f32::from(height)
}

/// Move text item `index` to `x`, `y` (parts of the picture), inside the crop frame.
fn move_text(state: &Entity<EditorState>, index: usize, x: f64, y: f64, cx: &mut App) {
    state.update(cx, |state, cx| {
        let (Some(edits), Some(clip)) = (state.edits(), state.clip()) else {
            return;
        };
        let mut x = x;
        if let Some(frame) = frame_of(edits, clip.width, clip.height) {
            let half =
                text_half_width(edits, index, clip.width, clip.height).min(frame.width / 2.0);
            x = x
                .max(frame.left + half)
                .min(frame.left + frame.width - half);
        }
        let next = set_text(
            edits,
            index,
            &TextPatch {
                x: Some(x),
                y: Some(y),
                ..TextPatch::default()
            },
        );
        state.commit(next, Some(MOVE_KEYS[index.min(MOVE_KEYS.len() - 1)]), cx);
    });
}

impl Render for VideoTextsPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let picture = state.picture_size();
        let (Some(edits), Some(clip)) = (state.edits().cloned(), state.clip().cloned()) else {
            return div().id("video-texts").size_full();
        };
        let (width, height) = (f32::from(picture.width), f32::from(picture.height));
        let selection = state.selection();
        let editing = state.editing();
        self.shown = shown_text(&edits, selection, state.playhead_ms(cx));
        let mut root = div().id("video-texts").relative().size_full();

        // The crop: 2 shades and the frame, a slider that a drag and Left, Right move.
        if let Some(frame) = frame_of(&edits, clip.width, clip.height) {
            let left = frame.left as f32 * width;
            let frame_width = frame.width as f32 * width;
            let id = ElementId::Name("crop-frame".into());
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(
                &focus,
                size::LINE_STRONG,
                crate::kit::Look::Rest,
                window,
                cx,
            );
            let crop = edits.crop_9x16.unwrap_or(0.5);
            let key_state = self.state.clone();
            let drag = Rc::clone(&self.drag);
            let capture = Rc::clone(&self.capture);
            let down_focus = focus.clone();
            let grip = |left: bool| {
                div()
                    .absolute()
                    .top(gpui::relative(0.5))
                    .mt(px(-16.0))
                    .when(left, |el| el.left(px(-4.0)))
                    .when(!left, |el| el.right(px(-4.0)))
                    .w(px(6.0))
                    .h(px(32.0))
                    .border_1()
                    .border_color(c.on_handle)
                    .bg(c.handle)
            };
            root = root
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(left))
                        .bg(c.scrim),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(left + frame_width))
                        .right_0()
                        .bg(c.scrim),
                )
                .child(
                    div()
                        .id(id)
                        .role(gpui::Role::Slider)
                        .aria_label("Crop position")
                        .aria_numeric_value((crop * 100.0).round())
                        .aria_min_numeric_value(0.0)
                        .aria_max_numeric_value(100.0)
                        .track_focus(&focus.tab_stop(true))
                        .key_context(crate::kit::CONTROL)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(left))
                        .w(px(frame_width))
                        .border(px(size::LINE_STRONG))
                        .border_color(c.handle)
                        .cursor_ew_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            move |event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                window.focus(&down_focus, cx);
                                *drag.borrow_mut() = Some(PictureDrag::Crop {
                                    from: event.position.x,
                                    start: crop,
                                });
                                if let Some(id) = capture.get() {
                                    window.capture_pointer(id);
                                }
                            },
                        )
                        .on_key_down(move |event, _, cx| {
                            let step = match key(event) {
                                Some("right") => 1.0,
                                Some("left") => -1.0,
                                _ => return,
                            };
                            cx.stop_propagation();
                            let step = step
                                * if event.keystroke.modifiers.shift {
                                    0.1
                                } else {
                                    0.01
                                };
                            move_crop(&key_state, crop + step, cx);
                        })
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_1()
                                .border_color(c.on_handle),
                        )
                        .child(grip(true))
                        .child(grip(false))
                        .child(
                            div()
                                .absolute()
                                .top(px(size::SPACE_1))
                                .left(px(size::SPACE_1))
                                .px(px(size::SPACE_1))
                                .bg(c.scrim)
                                .text_color(c.on_scrim)
                                .type_style(font::CAPTION_STRONG)
                                .whitespace_nowrap()
                                .child(data(
                                    "crop-format",
                                    format!(
                                        "{} x {}",
                                        crop_width(clip.width, clip.height),
                                        clip.height
                                    ),
                                )),
                        )
                        .children(ring),
                );
        }

        // The text item at the playhead (or the selected one).
        if let Some(index) = self.shown
            && let Some(item) = edits.texts.get(index)
        {
            let selected = selection == Selection::Text(index);
            let typing = selected && editing;
            let font_px = font_px(item.size, picture.height);
            let words = item.text.clone();
            let box_width = if typing {
                text_width(
                    self.input.read(cx).text(),
                    item.size,
                    picture.height.as_f32() as u32,
                ) as f32
            } else {
                words.chars().count() as f32 * CHAR_WIDTH as f32 * font_px
            } + 2.0 * PAD_X
                + 2.0;
            let box_height = font_px * 1.2 + 2.0 * PAD_Y + 2.0;
            let x = item.x as f32 * width - box_width / 2.0;
            let y = item.y as f32 * height - box_height / 2.0;
            let id = ElementId::Name(format!("video-text-{index}").into());
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(&focus, size::LINE, crate::kit::Look::Rest, window, cx);
            let (down_state, key_state, size_state, remove_state) = (
                self.state.clone(),
                self.state.clone(),
                self.state.clone(),
                self.state.clone(),
            );
            let drag = Rc::clone(&self.drag);
            let capture = Rc::clone(&self.capture);
            let start = (item.x, item.y);
            let (item_x, item_y) = (item.x, item.y);
            let edge = font_px * EDGE;
            let text_layer = |dx: f32, dy: f32, color: gpui::Rgba, n: usize| {
                div()
                    .absolute()
                    .left(px(PAD_X + dx))
                    .top(px(PAD_Y + dy))
                    .text_color(color)
                    .child(data(
                        ElementId::Name(format!("video-text-words-{index}-{n}").into()),
                        words.clone(),
                    ))
            };
            let down_focus = focus.clone();
            let mut item_box = div()
                .id(id)
                .debug_selector(move || format!("video-text-{index}"))
                .role(gpui::Role::Button)
                .aria_label(SharedString::from(format!("Text {}", item.text)))
                .track_focus(&focus.tab_stop(true))
                .key_context(crate::kit::CONTROL)
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(box_width))
                .h(px(box_height))
                .border(px(size::LINE))
                .border_color(crate::kit::transparent())
                .when(selected, |el| el.border_color(c.handle))
                .when(typing, |el| el.border_dashed())
                .font_family(theme(cx).font.clone())
                .font_weight(FontWeight::BOLD)
                .text_size(px(font_px))
                .line_height(px(font_px * 1.2))
                .whitespace_nowrap()
                .cursor_move()
                .on_mouse_down(
                    MouseButton::Left,
                    move |event: &MouseDownEvent, window, cx| {
                        // The press never reaches the picture below (a press there plays or
                        // pauses), also while the item is typed: then it goes to the field.
                        cx.stop_propagation();
                        if down_state.read(cx).editing() {
                            return;
                        }
                        // A click gives the item the focus: the arrows move it, Enter types.
                        window.focus(&down_focus, cx);
                        down_state.update(cx, |state, cx| {
                            state.select(Selection::Text(index), cx);
                            if event.click_count >= 2 {
                                state.set_editing(true, cx);
                            }
                        });
                        if event.click_count >= 2 {
                            return;
                        }
                        *drag.borrow_mut() = Some(PictureDrag::Text {
                            index,
                            from: event.position,
                            start,
                        });
                        if let Some(id) = capture.get() {
                            window.capture_pointer(id);
                        }
                    },
                )
                .on_key_down(move |event, _, cx| {
                    if key_state.read(cx).editing() {
                        return;
                    }
                    let moves = match key(event) {
                        Some("left") => Some((-0.01, 0.0)),
                        Some("right") => Some((0.01, 0.0)),
                        Some("up") => Some((0.0, -0.01)),
                        Some("down") => Some((0.0, 0.01)),
                        Some("enter") => {
                            cx.stop_propagation();
                            key_state.update(cx, |state, cx| {
                                state.select(Selection::Text(index), cx);
                                state.set_editing(true, cx);
                            });
                            return;
                        }
                        _ => None,
                    };
                    let Some((dx, dy)) = moves else {
                        return;
                    };
                    cx.stop_propagation();
                    key_state.update(cx, |state, cx| state.select(Selection::Text(index), cx));
                    move_text(&key_state, index, item_x + dx, item_y + dy, cx);
                });
            if typing {
                item_box = item_box.child(
                    div()
                        .absolute()
                        .left(px(PAD_X))
                        .top(px(PAD_Y))
                        .text_color(c.video_text)
                        .child(self.input.clone()),
                );
            } else {
                // The black edge of the text: 4 copies around it (GPUI has no text shadow).
                for (n, (dx, dy)) in [(-edge, 0.0), (edge, 0.0), (0.0, -edge), (0.0, edge)]
                    .into_iter()
                    .enumerate()
                {
                    item_box = item_box.child(text_layer(dx, dy, c.video_text_edge, n));
                }
                item_box = item_box.child(text_layer(0.0, 0.0, c.video_text, 4));
            }
            if selected && !typing {
                let current = item.size;
                item_box = item_box.child(
                    div()
                        .absolute()
                        .top(gpui::relative(1.0))
                        .mt(px(size::SPACE_2))
                        .left(px(box_width / 2.0 - 88.0))
                        .flex()
                        .gap(px(size::SPACE_1))
                        .p(px(size::SPACE_1))
                        .border(px(size::LINE))
                        .border_color(c.stroke_control)
                        .bg(c.surface_raised)
                        .text_color(c.text)
                        .font_weight(FontWeight::NORMAL)
                        .type_style(font::BODY)
                        .cursor_default()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Segmented::new(
                                "text-size",
                                "Text size",
                                vec![
                                    Segment::new(TextSize::S, "S"),
                                    Segment::new(TextSize::M, "M"),
                                    Segment::new(TextSize::L, "L"),
                                ],
                                Some(current),
                            )
                            .on_change(move |size, _, cx| {
                                let size = *size;
                                size_state.update(cx, |state, cx| {
                                    let next = state.edits().and_then(|edits| {
                                        set_text(
                                            edits,
                                            index,
                                            &TextPatch {
                                                size: Some(size),
                                                ..TextPatch::default()
                                            },
                                        )
                                    });
                                    state.commit(next, None, cx);
                                });
                            }),
                        )
                        .child(
                            IconButton::new("remove-text", IconName::Bin, "Remove text")
                                .title("Remove text (X)")
                                .on_click(move |_, _, cx| remove_selected_text(&remove_state, cx)),
                        ),
                );
            }
            root = root.child(item_box.children(ring));
        }

        // The pointer of a drag on the picture.
        let drag = Rc::clone(&self.drag);
        let capture = Rc::clone(&self.capture);
        let state = self.state.clone();
        root.child(
            canvas(
                move |bounds, window, _| {
                    let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                    capture.set(Some(hitbox.id));
                },
                move |_, _, window, _| listen(drag, state, width, height, window),
            )
            .absolute()
            .size_full(),
        )
    }
}

/// Remove the selected text item (`removeTool` with a text item).
pub fn remove_selected_text(state: &Entity<EditorState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Selection::Text(index) = state.selection() else {
            return;
        };
        let next = state.edits().and_then(|edits| remove_text(edits, index));
        state.commit(next, None, cx);
        state.select(Selection::None, cx);
    });
}

/// The moves and the release of a drag on the picture (`onPictureMove`).
fn listen(
    drag: Rc<RefCell<Option<PictureDrag>>>,
    state: Entity<EditorState>,
    width: f32,
    height: f32,
    window: &mut Window,
) {
    let moves = Rc::clone(&drag);
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let Some(current) = *moves.borrow() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            *moves.borrow_mut() = None;
            window.release_pointer();
            return;
        }
        match current {
            PictureDrag::Crop { from, start } => {
                let Some(clip) = state.read(cx).clip().cloned() else {
                    return;
                };
                let free = f64::from(width)
                    * (1.0
                        - f64::from(crop_width(clip.width, clip.height)) / f64::from(clip.width));
                if free > 0.0 {
                    let moved = f64::from(f32::from(event.position.x - from)) / free;
                    move_crop(&state, start + moved, cx);
                }
            }
            PictureDrag::Text { index, from, start } => {
                if width <= 0.0 || height <= 0.0 {
                    return;
                }
                let x = start.0 + f64::from(f32::from(event.position.x - from.x) / width);
                let y = start.1 + f64::from(f32::from(event.position.y - from.y) / height);
                move_text(&state, index, x, y, cx);
            }
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && drag.borrow_mut().take().is_some()
        {
            window.release_pointer();
        }
    });
}
