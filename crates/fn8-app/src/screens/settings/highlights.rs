//! Settings > Highlights (`HighlightsSection.svelte`, `design/v2/spec.md` section 20.4): `Save
//! highlights` (off by default) with the first-time help of `Reads`, the switches of the kinds
//! that the detectors give, `Cap` with the info bar `Clips expire`, `Sound`, the list `Games`
//! with the state of each game, and the info bar `No detection` (`LostBar.svelte`). With `Save
//! highlights` off the section has 2 rows. Each change writes the config.

use fn8_types::config::HighlightsConfig;
use fn8_ui::{HighlightGame, HighlightsUsage};
use fn8_view::format::mb;
use fn8_view::highlights::{
    DetectMark, GameRow, KIND_ROWS, KindRow, TIP_CAP, TIP_EXPIRE, TIP_GAMES, TIP_READS, TIP_SAVE,
    TIP_SOUND, detect_words, game_rows, kind_rows, lost_bar, set_game, turn_off,
};
use gpui::{
    App, AppContext as _, Context, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::games::{ListSwitch, SwitchFocus};
use super::{Section, row};
use crate::icons::IconName;
use crate::kit::lost_bar::LostBar;
use crate::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use crate::kit::{self, Button, Help, Icon, InfoBar, Mark, MarkKind, Switch, data, text};
use crate::model::{AppModel, PartKind};
use crate::shell::AppView;
use crate::theme::{size, theme};

/// The mark of the window that the first use of `Save highlights` sets: the tooltip of `Reads`
/// opens 1 time (`HighlightsSection.svelte` line 24).
pub const INTRODUCED: &str = "highlights.introduced";
/// 1 GB = 1,000,000,000 bytes.
pub const GB: u64 = 1_000_000_000;
/// The least cap in GB.
pub const MIN_GB: f64 = 1.0;
/// The largest cap in GB.
pub const MAX_GB: f64 = 100.0;

// CCR 7: the offset of the local time is a private function of the model
// (`local_offset_min`); the time in `No detection` needs it. Until it is public, the bar shows
// the time in UTC.
/// The offset of the local time from UTC in minutes.
const OFFSET_MIN: i32 = 0;

/// The cap of `config` in whole GB.
pub fn cap_gb(config: &HighlightsConfig) -> f64 {
    (config.cap_bytes as f64 / GB as f64).round()
}

/// The detail of `Clips expire`: `2 clips · 41.3 MB`.
pub fn expire_detail(usage: &HighlightsUsage) -> String {
    format!(
        "{} {} · {} MB",
        usage.over_count,
        if usage.over_count == 1 {
            "clip"
        } else {
            "clips"
        },
        mb(usage.over_bytes)
    )
}

/// The switch of the kind `kind` in `config`.
fn kind_on(config: &HighlightsConfig, kind: KindRow) -> bool {
    match kind {
        KindRow::Kill => config.kill,
        KindRow::MultiKill => config.multi_kill,
        KindRow::Ace => config.ace,
        KindRow::Clutch => config.clutch,
        KindRow::Death => config.death,
    }
}

/// Set the switch of the kind `kind` in `config`.
fn set_kind(config: &mut HighlightsConfig, kind: KindRow, on: bool) {
    match kind {
        KindRow::Kill => config.kill = on,
        KindRow::MultiKill => config.multi_kill = on,
        KindRow::Ace => config.ace = on,
        KindRow::Clutch => config.clutch = on,
        KindRow::Death => config.death = on,
    }
}

/// The section Highlights.
pub struct HighlightsSection {
    model: Entity<AppModel>,
    /// The games with a detector and their kinds.
    games: Vec<HighlightGame>,
    usage: Option<HighlightsUsage>,
    /// The cap before the last change of the field, for `Undo` of `Clips expire`.
    undo_cap: Option<u64>,
    cap: Entity<NumberField>,
    reads_focus: FocusHandle,
    switches: SwitchFocus,
    /// The game whose switch has the focus of the list.
    focus_name: Option<String>,
    /// The game whose switch takes the focus in the next frame.
    focus_next: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl Section for HighlightsSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = model
            .read(cx)
            .config(cx)
            .map_or(10.0, |config| cap_gb(&config.highlights));
        let spec = NumberSpec::new("Cap in GB", "GB")
            .range(MIN_GB, Some(MAX_GB))
            .fallback(value);
        let cap = cx.new(|cx| NumberField::new(spec, value, window, cx));
        let subscriptions = vec![
            AppModel::observe(&model, PartKind::Config, cx, |this, cx| {
                if let Some(value) = this
                    .model
                    .read(cx)
                    .config(cx)
                    .map(|config| cap_gb(&config.highlights))
                {
                    this.cap.update(cx, |field, cx| field.set_value(value, cx));
                }
                cx.notify();
            }),
            AppModel::observe(&model, PartKind::Status, cx, |_, cx| cx.notify()),
            cx.subscribe(&cap, |this, _, event: &NumberFieldEvent, cx| {
                let NumberFieldEvent::Changed(value) = event;
                this.set_cap(*value, cx);
            }),
        ];
        Self {
            model,
            games: Vec::new(),
            usage: None,
            undo_cap: None,
            cap,
            reads_focus: cx.focus_handle(),
            switches: SwitchFocus::default(),
            focus_name: None,
            focus_next: None,
            _subscriptions: subscriptions,
        }
    }

    fn shown(&mut self, shown: bool, _window: &mut Window, cx: &mut Context<Self>) {
        if !shown {
            return;
        }
        // `onMount`: the games of the detectors and the size of the list, each time the
        // section opens.
        let games = self.model.read(cx).call(cx, |app| app.highlight_games());
        cx.spawn(async move |this, cx| {
            let games = games.await;
            this.update(cx, |this, cx| {
                this.games = games;
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.read_usage(cx);
    }
}

impl HighlightsSection {
    /// The highlights config of the window.
    fn config(&self, cx: &App) -> Option<HighlightsConfig> {
        self.model
            .read(cx)
            .config(cx)
            .map(|config| config.highlights.clone())
    }

    /// Write `highlights` (`save` of `HighlightsSection.svelte`).
    fn save(&self, highlights: HighlightsConfig, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            model.update_config(|config| config.highlights = highlights, cx)
        });
    }

    /// Read the size of the list and the clips over the cap (`readUsage`).
    fn read_usage(&mut self, cx: &mut Context<Self>) {
        let usage = self.model.read(cx).call(cx, |app| app.highlights_usage());
        cx.spawn(async move |this, cx| {
            let usage = usage.await;
            this.update(cx, |this, cx| {
                this.usage = usage
                    .inspect_err(|error| tracing::warn!("the highlights usage: {error}"))
                    .ok();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// `Save highlights`: the first use gives the focus to the help of `Reads`, so its
    /// tooltip opens 1 time.
    pub fn set_enabled(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut next) = self.config(cx) else {
            return;
        };
        next.enabled = on;
        self.save(next, cx);
        if on
            && self
                .model
                .update(cx, |model, cx| model.first_time(INTRODUCED, cx))
        {
            let focus = self.reads_focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
    }

    /// The field `Cap in GB` took `value`: a new cap, with `Undo` while `Clips expire` shows.
    pub fn set_cap(&mut self, value: f64, cx: &mut Context<Self>) {
        let Some(mut next) = self.config(cx) else {
            return;
        };
        if !value.is_finite() {
            return;
        }
        let gb = value.round().clamp(MIN_GB, MAX_GB);
        if gb == cap_gb(&next) {
            return;
        }
        let before = next.cap_bytes;
        next.cap_bytes = gb as u64 * GB;
        self.save(next, cx);
        self.undo_cap = Some(before);
        self.read_usage(cx);
    }

    /// `Undo` of `Clips expire`: the cap before the last change.
    fn undo(&mut self, cx: &mut Context<Self>) {
        let (Some(cap), Some(mut next)) = (self.undo_cap.take(), self.config(cx)) else {
            return;
        };
        next.cap_bytes = cap;
        self.save(next, cx);
        self.read_usage(cx);
    }

    /// Up and Down in the list `Games` move over the rows whose switch is not off (spec
    /// section 20.11 rule 5).
    fn list_key(
        &mut self,
        name: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let step: isize = match kit::key(event) {
            Some("down") if !event.keystroke.modifiers.shift => 1,
            Some("up") if !event.keystroke.modifiers.shift => -1,
            _ => return false,
        };
        let (Some(config), status) = (
            self.config(cx),
            self.model.read(cx).status(cx).flatten().cloned(),
        ) else {
            return false;
        };
        let open: Vec<String> = game_rows(&self.games, status.as_ref(), &config)
            .into_iter()
            .filter(|row| !row.locked)
            .map(|row| row.name)
            .collect();
        let at = open.iter().position(|open| open == name).unwrap_or(0) as isize;
        let next = (at + step).clamp(0, open.len() as isize - 1) as usize;
        if let Some(target) = open.get(next).cloned() {
            self.focus_name = Some(target.clone());
            match self.switches.borrow().get(&target) {
                Some(focus) => window.focus(focus, cx),
                None => self.focus_next = Some(target),
            }
            cx.notify();
        }
        true
    }

    /// The `Reads` row: its help glyph has a focus handle, so the first use opens its tip.
    fn render_reads(&self, cx: &App) -> gpui::AnyElement {
        // CCR 8: `row_with` has no help glyph with a focus handle (`Help::with_focus`), so this
        // row has the layout of `row` with its own glyph until `RowHelp` gets one.
        let c = theme(cx).colors;
        div()
            .id("row-reads")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(size::SPACE_6))
            .min_h(px(44.0))
            .py(px(6.0))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(text("row-reads-name", "Reads"))
                    .child(
                        Help::new("row-reads-help", "Reads", TIP_READS)
                            .with_focus(self.reads_focus.clone()),
                    ),
            )
            .child(text("reads-value", "Own recording only"))
            .into_any_element()
    }

    fn render_row(
        &self,
        game: &GameRow,
        focus_now: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let words = detect_words(game.detect);
        let id = SharedString::from(format!("highlight-{}", game.name));
        let state = if words.text.is_empty() {
            "off".to_owned()
        } else {
            words.text.to_lowercase()
        };
        let mark = words.mark.map(|mark| {
            let kind = match mark {
                DetectMark::Ok => MarkKind::Ok,
                DetectMark::Warning => MarkKind::Warning,
                DetectMark::Info => MarkKind::Info,
            };
            Mark::new(SharedString::from(format!("{id}-mark")), kind)
        });
        let model = self.model.clone();
        let name = game.name.clone();
        let on = game.on;
        let switch_id: ElementId = SharedString::from(format!("{id}-switch")).into();
        let switch = Switch::new(
            switch_id.clone(),
            format!("Highlights in {}", game.name),
            game.on,
        )
        .disabled(game.locked)
        .on_change(move |_, _, cx| {
            let name = name.clone();
            model.update(cx, |model, cx| {
                model.update_config(
                    |config| config.highlights = set_game(&config.highlights, &name, !on),
                    cx,
                )
            });
        });
        let this = cx.weak_entity();
        let key_name = game.name.clone();
        let title: SharedString = game.title.clone().into();
        div()
            .id(id.clone())
            .role(Role::ListItem)
            .aria_label(format!("{}, {state}", game.name))
            .tooltip(move |_, cx| kit::tip_view(title.clone(), cx))
            .on_key_down(move |event, window, cx| {
                let taken = this
                    .update(cx, |this, cx| this.list_key(&key_name, event, window, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            })
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .h(px(super::games::ROW_PX))
            .px(px(size::SPACE_2))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .child(
                div()
                    .flex_none()
                    .w(px(size::ICON))
                    .when(game.records, |el| {
                        el.child(Icon::new(IconName::StateBuffering, c.text))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(data(
                        SharedString::from(format!("{id}-name")),
                        game.name.clone(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .text_color(c.text_secondary)
                    .children(mark)
                    .when(!words.text.is_empty(), |el| {
                        el.child(text(SharedString::from(format!("{id}-state")), words.text))
                    }),
            )
            .child(ListSwitch::new(
                switch_id,
                switch,
                game.name.clone(),
                &self.switches,
                focus_now,
            ))
            .into_any_element()
    }
}

impl Render for HighlightsSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let highlights = config.highlights.clone();
        let this = cx.weak_entity();
        let enabled = highlights.enabled;
        let mut section = section
            .child(row(
                "save-highlights",
                "Save highlights",
                TIP_SAVE,
                Switch::new("save-highlights", "Save highlights", enabled).on_change(
                    move |on, window, cx| {
                        let on = *on;
                        this.update(cx, |this, cx| this.set_enabled(on, window, cx))
                            .ok();
                    },
                ),
                cx,
            ))
            .child(self.render_reads(cx));
        if !enabled {
            return section;
        }
        for kind in kind_rows(&self.games) {
            let Some(meta) = KIND_ROWS.iter().find(|meta| meta.key == kind) else {
                continue;
            };
            let model = self.model.clone();
            let id = format!("kind-{}", meta.name.to_lowercase());
            section = section.child(row(
                &id,
                meta.name,
                meta.tip,
                Switch::new(
                    SharedString::from(id.clone()),
                    meta.name,
                    kind_on(&highlights, kind),
                )
                .on_change(move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |model, cx| {
                        model.update_config(|config| set_kind(&mut config.highlights, kind, on), cx)
                    });
                }),
                cx,
            ));
        }
        section = section.child(row("highlights-cap", "Cap", TIP_CAP, self.cap.clone(), cx));
        if let Some(usage) = self.usage.as_ref().filter(|usage| usage.over_count > 0) {
            let this = cx.weak_entity();
            let undo = self.undo_cap.is_some().then(|| {
                Button::new("expire-undo", "Undo").on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| this.undo(cx)).ok();
                })
            });
            let mut bar = InfoBar::new("expire", MarkKind::Warning, "Clips expire")
                .detail(expire_detail(usage))
                .tip(TIP_EXPIRE);
            if let Some(undo) = undo {
                bar = bar.action(undo);
            }
            section = section.child(bar);
        }
        let sound_model = self.model.clone();
        section = section.child(row(
            "highlights-sound",
            "Sound",
            TIP_SOUND,
            Switch::new("highlights-sound", "Sound", highlights.sound).on_change(
                move |on, _, cx| {
                    let on = *on;
                    sound_model.update(cx, |model, cx| {
                        model.update_config(|config| config.highlights.sound = on, cx)
                    });
                },
            ),
            cx,
        ));
        let c = theme(cx).colors;
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .h(px(size::TOOLBAR_HEIGHT))
                .child(text("highlight-games-name", "Games"))
                .child(Help::new("highlight-games-help", "Games", TIP_GAMES))
                .child(
                    div()
                        .text_color(c.text_secondary)
                        .child(data("highlight-games-count", self.games.len().to_string())),
                ),
        );
        let status = self.model.read(cx).status(cx).flatten().cloned();
        let rows = game_rows(&self.games, status.as_ref(), &highlights);
        let focus_next = self.focus_next.take();
        self.switches.borrow_mut().clear();
        let items: Vec<_> = rows
            .iter()
            .map(|game| {
                self.render_row(game, focus_next.as_deref() == Some(game.name.as_str()), cx)
            })
            .collect();
        section = section.child(
            div()
                .id("highlight-games")
                .role(Role::List)
                .aria_label("Games with highlights")
                .flex()
                .flex_col()
                .border_t(px(size::LINE))
                .border_color(c.stroke)
                .children(items),
        );
        let model = self.model.clone();
        let lost = lost_bar(
            status.as_ref().map(|status| &status.highlights),
            Some(&highlights),
            OFFSET_MIN,
        );
        section.children(lost.map(|view| {
            LostBar::new("highlights-lost", view, move |game, _, cx| {
                let game = game.to_owned();
                model.update(cx, |model, cx| {
                    model.update_config(
                        |config| config.highlights = turn_off(&config.highlights, &game),
                        cx,
                    )
                });
            })
        }))
    }
}
