//! The part of the editor over the video for the subtitles (`VideoSubs.svelte`,
//! `design/v2/spec.md` sections 18.7 and 22.8): the lines at the playhead as the export draws
//! them, 2 at most, each in its slot and in the color of its speaker. The lower slot is at the
//! position of the style, the upper slot 1.6 text heights above it (below it when the block has
//! no room above). `Line`: 1 or 2 rows (1 row for a line that shares its time); `Word pop`: a
//! group of 1 to 3 words with the current word in the highlight color. The font is the font of
//! the style, or the font with the pointer in the open font list
//! ([`EditorState::preview_font`]).
//!
//! A click selects the line, a double click starts its typing in the tab `Subtitles`, a drag
//! or the arrow keys move the position of both slots. The colors are content of the video: the
//! part declares its area for the look checks.
//!
//! WP-GP6 draws the part over the picture box, in the size of [`EditorState::picture_size`],
//! above the text items ([`super::video_texts`]). The part observes the playhead, and it draws
//! again only when the shown text changes: the line, its piece, its current word or its color.
//! A frame of the player inside the time where nothing of that can change (the next start or
//! end of a line, a kept segment or a word) compares 2 numbers and allocates nothing.

use std::collections::HashMap;

use fn8_types::edit::{KeptSegment, PlacedLine, SLOT_GAP_EM, Slot, SubtitleKind};
use fn8_view::speakers::{ShownLine, shown_at};
use fn8_view::subtitles::{WIDTH_LIMIT, is_dark, piece_at, pieces, place_block};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TextRun, Window,
    canvas, div, px,
};

use super::speakers::{self as lines, StyleWrite};
use super::{EditLine, EditorEvent, EditorPart, EditorState, TogglePlay};
use crate::kit::wheel::hex_color;
use crate::kit::{CONTROL, data, key, picture_area, tip_view};
use crate::model::AppModel;
use crate::shell::AppView;
use crate::theme::theme;

/// The font that a missing font falls back to (`"Cascadia Mono", monospace`).
const FALLBACK_FONT: &str = "Cascadia Mono";
/// The line height of the subtitles, in text heights (`.video-subs`: `line-height: 1.2`).
const LINE: f32 = 1.2;
/// The padding of a block: `0.1em 0.3em`.
const PAD_Y: f32 = 0.1;
const PAD_X: f32 = 0.3;
/// The edge of the text (`text-shadow` of `.video-subs`), in text heights.
const EDGE: [(f32, f32); 5] = [
    (-0.05, -0.05),
    (0.05, -0.05),
    (-0.05, 0.05),
    (0.05, 0.05),
    (0.0, 0.1),
];

/// The pieces of a line: each piece a list of rows, each row a list of word indexes.
type Pieces = Vec<Vec<Vec<usize>>>;

/// The measure of the lines for 1 set of edits, 1 font and 1 size of the picture: the placed
/// lines, the kept segments and the pieces of each placed line (`measured` of
/// `VideoSubs.svelte`). Computed once for each change, never for a frame of the player.
struct Measured {
    key: MeasureKey,
    placed: Vec<PlacedLine>,
    kept: Vec<KeptSegment>,
    /// The pieces of each placed line, and the width of each of its words.
    pieces: HashMap<usize, (Pieces, Vec<f32>)>,
    space: f32,
    /// The placed lines have 2 or more speakers: a group of 1 word in Word pop keeps the
    /// color of its speaker (section 22.8 rule 8).
    several: bool,
}

/// What a measure depends on: the edits ([`EditorState::edits_revision`]), the kind of the
/// style, the font, the text height (the size of the style and of the picture) and the width
/// of the export picture.
#[derive(Clone, Debug, PartialEq)]
struct MeasureKey {
    edits: u64,
    kind: SubtitleKind,
    font: String,
    em: f32,
    export_w: f32,
}

/// 1 block that the picture shows: its line, its rows (word indexes), the current word, its
/// colors and its place.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    shown: ShownLine,
    rows: Vec<Vec<usize>>,
    now: Option<usize>,
    highlight: String,
}

/// The words of 1 block for a draw: each row with its word indexes and words, and the words
/// of its line.
struct Words {
    rows: Vec<Vec<(usize, SharedString)>>,
    text: SharedString,
}

/// A drag of the position: the pointer at its start and the position then.
#[derive(Clone, Copy, Debug)]
struct Drag {
    from: Point<Pixels>,
    start: fn8_types::edit::SubtitlePosition,
}

/// The part of the editor over the video for the subtitles.
pub struct VideoSubsPart {
    model: Entity<AppModel>,
    _app: Entity<AppView>,
    state: Entity<EditorState>,
    focus: FocusHandle,
    measured: Option<Measured>,
    /// The blocks that the last frame showed: a new playhead draws again only when they
    /// change.
    blocks: Vec<Block>,
    /// The clip times (from, to) where the blocks stay the same: a playhead inside them
    /// computes nothing.
    still: Option<(f64, f64)>,
    drag: Option<Drag>,
    /// The write of the position into the config, 400 ms after the last step.
    style_write: StyleWrite,
    /// The count of the frames that the part drew (a test reads it).
    draws: u64,
    /// The count of the times that the part computed its blocks (a test reads it).
    computes: u64,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for VideoSubsPart {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            // The part does not show the selection: only a change of what it draws counts.
            cx.subscribe_in(&state, window, |this, _, event, window, cx| match event {
                EditorEvent::Edits | EditorEvent::Loaded | EditorEvent::Clip => {
                    // A drag of the block ends at a clip change: the next clip keeps its place.
                    if matches!(event, EditorEvent::Clip) {
                        this.drag = None;
                    }
                    this.refresh(window, cx, true);
                }
                EditorEvent::PreviewFont | EditorEvent::Picture => {
                    this.refresh(window, cx, true);
                }
                // The user left the editor: a drag ends, and the last position is in the
                // config at once.
                EditorEvent::Left => {
                    this.drag = None;
                    this.style_write.write_now(&this.model, cx);
                }
                _ => {}
            }),
            // A frame of the player: draw again only when the shown text changes.
            cx.observe_in(&playhead, window, |this, _, window, cx| {
                this.refresh(window, cx, false);
            }),
        ];
        Self {
            model,
            _app: app,
            state,
            focus: cx.focus_handle().tab_stop(true),
            measured: None,
            blocks: Vec::new(),
            still: None,
            drag: None,
            style_write: StyleWrite::default(),
            draws: 0,
            computes: 0,
            _subscriptions: subscriptions,
        }
    }
}

/// The focus of the blocks (a picture gives them the keyboard focus).
impl Focusable for VideoSubsPart {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VideoSubsPart {
    /// The count of the frames that the part drew.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The count of the times that the part computed its blocks for a playhead (a frame of
    /// the player inside the still time computes nothing).
    pub fn computes(&self) -> u64 {
        self.computes
    }

    /// The text of the lines that the picture shows, the lower slot first (a test reads it).
    pub fn shown_text(&self, cx: &App) -> Vec<String> {
        let state = self.state.read(cx);
        let Some(subtitles) = state.edits().and_then(|e| e.subtitles.as_ref()) else {
            return Vec::new();
        };
        self.blocks
            .iter()
            .filter_map(|block| {
                let line = subtitles.lines.get(block.shown.line)?;
                Some(
                    block
                        .rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .filter_map(|&w| line.words.get(w).map(|w| w.text.as_str()))
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            })
            .collect()
    }

    /// The text height in px: a part of the picture height (`SUB_HEIGHT`).
    fn em(&self, cx: &App) -> f32 {
        let state = self.state.read(cx);
        let height = f32::from(state.picture_size().height);
        state
            .edits()
            .and_then(|e| e.subtitles.as_ref())
            .map_or(0.0, |s| {
                (s.style.size.height_fraction(s.style.kind) as f32) * height
            })
    }

    /// The left edge and the width of the export picture as parts of the picture width: the
    /// 9:16 crop frame, or the whole picture.
    fn frame(&self, cx: &App) -> (f64, f64) {
        let state = self.state.read(cx);
        match (state.edits().and_then(|e| e.crop_9x16), state.clip()) {
            (Some(crop), Some(clip)) => {
                let frame = fn8_view::edits::crop_frame(crop, clip.width, clip.height);
                (frame.left, frame.width)
            }
            _ => (0.0, 1.0),
        }
    }

    /// The font of the subtitles now: the previewed font, else the font of the style.
    fn font<'a>(&self, cx: &'a App) -> &'a str {
        let state = self.state.read(cx);
        state
            .preview_font()
            .or_else(|| {
                state
                    .edits()
                    .and_then(|e| e.subtitles.as_ref())
                    .map(|s| s.style.font.as_str())
            })
            .unwrap_or_default()
    }

    /// The bold font of the subtitles, with Cascadia Mono after it.
    fn text_font(family: &str) -> gpui::Font {
        let mut font = gpui::font(SharedString::from(family.to_owned()));
        font.weight = FontWeight::BOLD;
        font.fallbacks = Some(gpui::FontFallbacks::from_fonts(vec![FALLBACK_FONT.into()]));
        font
    }

    /// Measure the lines again when the edits, the kind, the font or the size changed. A frame
    /// of the player with the same measure allocates nothing.
    fn measure(&mut self, window: &Window, cx: &App) {
        let em = self.em(cx);
        let width = f32::from(self.state.read(cx).picture_size().width);
        let (_, frame_w) = self.frame(cx);
        let export_w = frame_w as f32 * width;
        let font = self.font(cx);
        let state = self.state.read(cx);
        let revision = state.edits_revision();
        let kind = state
            .edits()
            .and_then(|e| e.subtitles.as_ref())
            .map(|s| s.style.kind)
            .unwrap_or_default();
        if self.measured.as_ref().is_some_and(|m| {
            m.key.edits == revision
                && m.key.kind == kind
                && m.key.em == em
                && m.key.export_w == export_w
                && m.key.font == font
        }) {
            return;
        }
        self.still = None;
        let key = MeasureKey {
            edits: revision,
            kind,
            font: font.to_owned(),
            em,
            export_w,
        };
        let Some(edits) = state.edits() else {
            self.measured = None;
            return;
        };
        let placed = if edits.subtitles.is_some() {
            edits.placed_lines()
        } else {
            Vec::new()
        };
        let kept = edits.kept_segments();
        let font = Self::text_font(&key.font);
        let measure = |word: &str| -> f32 {
            if em <= 0.0 || word.is_empty() {
                return 0.0;
            }
            let run = TextRun {
                len: word.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(
                window
                    .text_system()
                    .shape_line(SharedString::from(word.to_owned()), px(em), &[run], None)
                    .width,
            )
        };
        // The space of the font, as the export measures it; 0.3 em only when the font gives
        // no width for it.
        let space = match measure(" ") {
            width if width > 0.0 => width,
            _ => em * 0.3,
        };
        let mut list = HashMap::new();
        let mut several = false;
        if let Some(subtitles) = &edits.subtitles {
            let max = WIDTH_LIMIT as f32 * key.export_w;
            let mut first = None;
            for entry in &placed {
                let Some(line) = subtitles.lines.get(entry.line) else {
                    continue;
                };
                several |= *first.get_or_insert(line.speaker) != line.speaker;
                let widths: Vec<f32> = line.words.iter().map(|w| measure(&w.text)).collect();
                let rows = if entry.shared { 1 } else { 2 };
                let found = pieces(subtitles.style.kind, &widths, space, max, rows);
                list.insert(entry.line, (found, widths));
            }
        }
        self.measured = Some(Measured {
            key,
            placed,
            kept,
            pieces: list,
            space,
            several,
        });
    }

    /// The blocks at the playhead (`blocks` of `VideoSubs.svelte`).
    fn blocks_now(&self, cx: &App) -> Vec<Block> {
        let state = self.state.read(cx);
        let (Some(edits), Some(measured)) = (state.edits(), self.measured.as_ref()) else {
            return Vec::new();
        };
        let Some(subtitles) = &edits.subtitles else {
            return Vec::new();
        };
        if measured.key.em <= 0.0 {
            return Vec::new();
        }
        let ms = state.playhead_ms(cx);
        let shown = shown_at(edits, ms, &measured.placed, &measured.kept);
        shown
            .into_iter()
            .filter_map(|entry| {
                // A line of other edits than the measure gives no block (never an index past
                // the end of the lines).
                let line = subtitles.lines.get(entry.line)?;
                let list = measured
                    .pieces
                    .get(&entry.line)
                    .map(|(p, _)| p.as_slice())
                    .unwrap_or_default();
                let rows = piece_at(line, list, ms).to_vec();
                let words: usize = rows.iter().map(Vec::len).sum();
                let highlight = if measured.several && words == 1 {
                    entry.color.clone()
                } else {
                    entry
                        .word_color
                        .clone()
                        .unwrap_or_else(|| subtitles.style.highlight.clone())
                };
                let now = (subtitles.style.kind == SubtitleKind::Pop)
                    .then_some(entry.current_word)
                    .flatten();
                Some(Block {
                    shown: entry,
                    rows,
                    now,
                    highlight,
                })
            })
            .collect()
    }

    /// The clip times around `ms` where [`Self::blocks_now`] gives the same blocks: from the
    /// last start or end of a placed line, of a kept segment or of a word of a shown line at or
    /// before `ms`, to the first one after it. (The shown lines, their pieces and their current
    /// word change only at those times.)
    fn still_at(&self, ms: f64, blocks: &[Block], cx: &App) -> Option<(f64, f64)> {
        let measured = self.measured.as_ref()?;
        let subtitles = self
            .state
            .read(cx)
            .edits()
            .and_then(|e| e.subtitles.as_ref())?;
        let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut edge = |at: u32| {
            let at = f64::from(at);
            if at <= ms {
                from = from.max(at);
            } else {
                to = to.min(at);
            }
        };
        for placed in &measured.placed {
            edge(placed.start_ms);
            edge(placed.end_ms);
        }
        for segment in &measured.kept {
            edge(segment.start_ms);
            edge(segment.end_ms);
        }
        for block in blocks {
            for word in subtitles
                .lines
                .get(block.shown.line)
                .map(|line| line.words.as_slice())
                .unwrap_or_default()
            {
                edge(word.start_ms);
            }
        }
        Some((from, to))
    }

    /// Compute the blocks again; draw when they changed (or always with `force`). A playhead
    /// inside the still time of the last blocks computes nothing.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>, force: bool) {
        self.measure(window, cx);
        let ms = self.state.read(cx).playhead_ms(cx);
        if !force && self.still.is_some_and(|(from, to)| from <= ms && ms < to) {
            return;
        }
        self.computes += 1;
        let blocks = self.blocks_now(cx);
        self.still = self.still_at(ms, &blocks, cx);
        if force || blocks != self.blocks {
            self.blocks = blocks;
            cx.notify();
        }
    }

    /// Move the position of the block (a drag, an arrow key): 1 undo step for each drag
    /// (`sub-move`). The config gets the position 400 ms after the last step.
    fn move_to(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let position = place_block(x, y);
        let style = lines::change_style(
            &self.state,
            |style| style.position = Some(position),
            Some("sub-move"),
            cx,
        );
        if let Some(style) = style {
            self.style_write.remember(
                &self.model,
                style,
                |this: &mut Self| &mut this.style_write,
                cx,
            );
        }
    }

    /// The drag ends: the position goes into the config at once.
    fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.style_write.write_now(&self.model, cx);
        cx.notify();
    }

    fn position(&self, cx: &App) -> fn8_types::edit::SubtitlePosition {
        self.state
            .read(cx)
            .edits()
            .and_then(|e| e.subtitles.as_ref())
            .map_or(SubtitleKind::Line.default_position(), |s| {
                s.style.block_position()
            })
    }

    /// The keys of the focused block: the arrow keys move the position, 1% a step and 10% with
    /// Shift; Space plays and Enter types the selected line, as from the editor
    /// (`VideoSubs.svelte` lets them reach the window).
    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (dx, dy) = match key(event) {
            Some("left") => (-1.0, 0.0),
            Some("right") => (1.0, 0.0),
            Some("up") => (0.0, -1.0),
            Some("down") => (0.0, 1.0),
            Some("space") if !event.keystroke.modifiers.modified() => {
                cx.stop_propagation();
                window.dispatch_action(Box::new(TogglePlay), cx);
                return;
            }
            Some("enter") if !event.keystroke.modifiers.modified() => {
                cx.stop_propagation();
                window.dispatch_action(Box::new(EditLine), cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        let step = if event.keystroke.modifiers.shift {
            0.1
        } else {
            0.01
        };
        let position = self.position(cx);
        self.move_to(position.x + dx * step, position.y + dy * step, cx);
    }

    /// The drag follows the pointer also outside the block: a canvas that listens to the
    /// mouse of the whole window while a drag runs (a listener of the paint).
    fn drag_listeners(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.drag?;
        let this = cx.entity();
        let size = self.state.read(cx).picture_size();
        let (_, frame_w) = self.frame(cx);
        let export_w = frame_w as f32 * f32::from(size.width);
        let height = f32::from(size.height);
        Some(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let moves = this.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Bubble || export_w <= 0.0 || height <= 0.0
                        {
                            return;
                        }
                        moves.update(cx, |this, cx| {
                            let Some(drag) = this.drag else {
                                return;
                            };
                            // The button is up: a release that this part did not see (a press
                            // and a release in 1 frame, Alt+Tab) ends the drag.
                            if event.pressed_button != Some(MouseButton::Left) {
                                this.end_drag(cx);
                                return;
                            }
                            let dx =
                                f64::from(f32::from(event.position.x - drag.from.x) / export_w);
                            let dy = f64::from(f32::from(event.position.y - drag.from.y) / height);
                            this.move_to(drag.start.x + dx, drag.start.y + dy, cx);
                        });
                    });
                    let ends = this.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Bubble {
                            ends.update(cx, |this, cx| this.end_drag(cx));
                        }
                    });
                },
            )
            .size_0(),
        )
    }
}

impl Render for VideoSubsPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        self.measure(window, cx);
        let ms = self.state.read(cx).playhead_ms(cx);
        self.blocks = self.blocks_now(cx);
        self.still = self.still_at(ms, &self.blocks, cx);
        let size = self.state.read(cx).picture_size();
        let root = div()
            .id("video-subs")
            .relative()
            // The picture box keeps its size in any layout, and a block never paints outside
            // it: each pixel with a hue stays in the declared picture area.
            .flex_none()
            .overflow_hidden()
            .w(size.width)
            .h(size.height);
        // The words of each block, read from the edits once (no copy of the subtitles).
        let (position, words) = {
            let Some(subtitles) = self
                .state
                .read(cx)
                .edits()
                .and_then(|e| e.subtitles.as_ref())
            else {
                return root;
            };
            let words: Vec<Option<Words>> = self
                .blocks
                .iter()
                .map(|block| {
                    let line = subtitles.lines.get(block.shown.line)?;
                    let rows = block
                        .rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .filter_map(|&w| {
                                    line.words
                                        .get(w)
                                        .map(|word| (w, SharedString::from(word.text.clone())))
                                })
                                .collect()
                        })
                        .collect();
                    Some(Words {
                        rows,
                        text: line.text().into(),
                    })
                })
                .collect();
            (subtitles.style.block_position(), words)
        };
        let Some(measured) = self.measured.as_ref() else {
            return root;
        };
        if self.blocks.is_empty() {
            return root;
        }
        let c = theme(cx).colors;
        let em = measured.key.em;
        let space = measured.space;
        let export_w = measured.key.export_w;
        let (frame_left, frame_w) = self.frame(cx);
        let width = f32::from(size.width);
        let height = f32::from(size.height);
        let center = ((frame_left + position.x * frame_w) as f32) * width;
        let bottom = position.y as f32 * height;
        let gap = SLOT_GAP_EM as f32 * em;
        let font = Self::text_font(&measured.key.font);
        // The frame of the block (`.video-subs:hover, :focus-visible, .is-selected`): the
        // border in `--handle` and an outer line in `--on-handle`.
        let framed = self.drag.is_some()
            || (self.focus.is_focused(window) && window.last_input_was_keyboard());
        let focus = self.focus.clone();
        let blocks: Vec<_> = self
            .blocks
            .iter()
            .zip(words)
            // `blocks_now` of this draw gave only lines of these edits.
            .filter_map(|(block, words)| Some((block, words?)))
            .map(|(block, words)| {
                let index = block.shown.line;
                let widths = measured
                    .pieces
                    .get(&index)
                    .map(|(_, w)| w.as_slice())
                    .unwrap_or_default();
                let row_w = |row: &[usize]| -> f32 {
                    row.iter()
                        .map(|&w| widths.get(w).copied().unwrap_or(0.0))
                        .sum::<f32>()
                        + space * row.len().saturating_sub(1) as f32
                };
                let text_w = block
                    .rows
                    .iter()
                    .map(|row| row_w(row))
                    .fold(0.0, f32::max)
                    .min(WIDTH_LIMIT as f32 * export_w);
                let block_w = text_w + 2.0 * PAD_X * em + 2.0;
                let high = block.rows.len() as f32 * LINE * em;
                let block_h = high + 2.0 * PAD_Y * em + 2.0;
                let top = match block.shown.slot {
                    Slot::Lower => bottom,
                    Slot::Upper if bottom - gap - high >= 0.0 => bottom - gap,
                    Slot::Upper => bottom + gap,
                };
                let color = hex_color(&block.shown.color).unwrap_or(c.video_text);
                let edge = if is_dark(&block.shown.color) {
                    c.video_text
                } else {
                    c.video_text_edge
                };
                let highlight = hex_color(&block.highlight).unwrap_or(c.video_text);
                // 1 layer of the rows: the edge layers first, then the text.
                let layer = |dx: f32, dy: f32, edge_layer: bool, id: &str| {
                    let rows = words.rows.iter().enumerate().map(|(r, row)| {
                        let row_words = row.iter().map(|(w, word)| {
                            let word_color = if edge_layer {
                                edge
                            } else if Some(*w) == block.now {
                                highlight
                            } else {
                                color
                            };
                            div().text_color(word_color).child(word.clone())
                        });
                        div()
                            .id(SharedString::from(format!("{id}-row-{r}")))
                            .flex()
                            .justify_center()
                            .gap(px(space))
                            .children(row_words)
                    });
                    div()
                        .absolute()
                        .left(px(PAD_X * em + 1.0 + dx * em))
                        .top(px(PAD_Y * em + 1.0 + dy * em))
                        .w(px(text_w))
                        .flex()
                        .flex_col()
                        .children(rows)
                };
                let edges = EDGE
                    .iter()
                    .enumerate()
                    .map(|(i, (dx, dy))| layer(*dx, *dy, true, &format!("edge-{index}-{i}")));
                let text = layer(0.0, 0.0, false, &format!("text-{index}"));
                let state = self.state.clone();
                let down_state = state.clone();
                let down_focus = focus.clone();
                let group = SharedString::from(format!("video-subs-group-{index}"));
                div()
                    .id(SharedString::from(format!("video-subs-{index}")))
                    .debug_selector(move || format!("video-subs-{index}"))
                    .group(group.clone())
                    .role(Role::Group)
                    .aria_label("Subtitles on the picture")
                    .key_context(CONTROL)
                    .track_focus(&focus)
                    .absolute()
                    .left(px(center - block_w / 2.0))
                    .top(px(top - block_h))
                    .w(px(block_w))
                    .h(px(block_h))
                    .border(px(1.0))
                    .border_color(if framed {
                        c.handle
                    } else {
                        crate::kit::transparent()
                    })
                    .hover(|s| s.border_color(c.handle))
                    .cursor(gpui::CursorStyle::ClosedHand)
                    .font(font.clone())
                    .text_size(px(em))
                    .line_height(px(LINE * em))
                    .font_weight(FontWeight::BOLD)
                    .tooltip(|_, cx| tip_view("Drag to move".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&down_focus, cx);
                            lines::select_line(&down_state, index, cx);
                            this.drag = Some(Drag {
                                from: event.position,
                                start: this.position(cx),
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(move |event, _, cx| {
                        if event.click_count() >= 2 {
                            lines::select_line(&state, index, cx);
                            state.update(cx, |state, cx| state.set_editing(true, cx));
                        }
                    })
                    .on_key_down(cx.listener(Self::on_key))
                    // The outer line (`outline: var(--line) solid var(--on-handle)`): 1 px
                    // outside the border (an inset counts from the inner edge of the border).
                    .child(
                        div()
                            .absolute()
                            .top(px(-2.0))
                            .left(px(-2.0))
                            .right(px(-2.0))
                            .bottom(px(-2.0))
                            .border(px(1.0))
                            .border_color(if framed {
                                c.on_handle
                            } else {
                                crate::kit::transparent()
                            })
                            .group_hover(group, |s| s.border_color(c.on_handle)),
                    )
                    .children(edges)
                    .child(text)
                    // The words for a screen reader and for a test.
                    .child(div().absolute().size_0().overflow_hidden().child(data(
                        SharedString::from(format!("video-subs-text-{index}")),
                        words.text,
                    )))
            })
            .collect();
        let listeners = self.drag_listeners(cx);
        root.children(blocks)
            .children(listeners)
            .child(picture_area())
    }
}
