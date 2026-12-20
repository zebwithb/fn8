//! Settings > Highlights (`HighlightsSection.svelte`, `design/v2/spec.md` section 20.4): `Save
//! highlights` (off by default) with the first-time help of `Reads`, the switches of the kinds
//! that the detectors give, `Cap` with the info bar `Clips expire`, `Sound`, the list `Games`
//! with the state of each game, and the info bar `No detection` (`LostBar.svelte`). With `Save
//! highlights` off the section has 2 rows. Each change writes the config.
//!
//! The list `Games` is 1 Tab stop (spec section 20.11 rule 5): Up and Down move the focus over
//! the rows whose switch is not off.

use std::collections::HashMap;

use fn8_types::config::HighlightsConfig;
use fn8_ui::{HighlightGame, HighlightsUsage};
use fn8_view::format::mb;
use fn8_view::highlights::{
    Detect, DetectMark, GameRow, KIND_ROWS, KindRow, TIP_CAP, TIP_EXPIRE, TIP_GAMES, TIP_READS,
    TIP_SAVE, TIP_SOUND, detect_words, game_rows, kind_rows, lost_bar, set_game, turn_off,
};
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use super::clip::is_recording;
use super::{RowHelp, Section, row, row_with};
use crate::icons::IconName;
use crate::kit::lost_bar::LostBar;
use crate::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use crate::kit::{
    self, Button, Help, Icon, InfoBar, Mark, MarkKind, StyleExt as _, Switch, data, text,
};
use crate::model::{self, AppModel, PartKind};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The mark of the window that the first use of `Save highlights` sets: the tooltip of `Reads`
/// opens 1 time (`HighlightsSection.svelte` line 24).
pub const INTRODUCED: &str = "highlights.introduced";
/// 1 GB = 1,000,000,000 bytes.
pub const GB: u64 = 1_000_000_000;
/// The least cap in GB. An empty field gives it (`Number("")` is 0 in `setCap`).
pub const MIN_GB: f64 = 1.0;
/// The largest cap in GB.
pub const MAX_GB: f64 = 100.0;
/// The width of the state of a game (`.highlight-state`).
const STATE_WIDTH: f32 = 160.0;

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

/// The values of the status that the section Highlights shows: the detection state and its
/// lost game (`highlights`), and the game that it records (the row of a game with no
/// detector). Another change draws nothing: a press of push to talk, the free disk room, the
/// last press.
type HighlightsShown = Option<(fn8_types::highlight::HighlightsStatus, bool, Option<String>)>;

fn highlights_status(model: &Entity<AppModel>, cx: &App) -> HighlightsShown {
    model
        .read(cx)
        .status(cx)
        .flatten()
        .map(|s| (s.highlights.clone(), is_recording(s), s.game.clone()))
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
    /// The focus handle of the switch of each game, by its name.
    switches: HashMap<String, FocusHandle>,
    /// The game whose switch has the focus of the list (`focusName`).
    focus_name: Option<String>,
    /// The section shows.
    shown: bool,
    /// The count of the opens and the leaves of the section: the games of an older open
    /// change nothing.
    opens: u64,
    /// The count of the reads of the usage, and of the opens and the leaves: a reply of an
    /// older read changes nothing.
    reads: u64,
    /// The values of the status that the section draws now.
    shown_status: HighlightsShown,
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
            .fallback(MIN_GB);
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
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| {
                let now = highlights_status(&this.model, cx);
                if this.shown && now != this.shown_status {
                    this.shown_status = now;
                    cx.notify();
                }
            }),
            cx.subscribe(&cap, |this, _, event: &NumberFieldEvent, cx| {
                let NumberFieldEvent::Changed(value) = event;
                this.set_cap(*value, cx);
            }),
        ];
        let shown_status = highlights_status(&model, cx);
        Self {
            model,
            games: Vec::new(),
            usage: None,
            undo_cap: None,
            cap,
            reads_focus: cx.focus_handle(),
            switches: HashMap::new(),
            focus_name: None,
            shown: false,
            opens: 0,
            reads: 0,
            shown_status,
            _subscriptions: subscriptions,
        }
    }

    fn shown(&mut self, shown: bool, _window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        self.opens += 1;
        self.reads += 1;
        if !shown {
            // The Svelte section ends when it hides: its `Undo` and its focus end too.
            self.undo_cap = None;
            self.focus_name = None;
            return;
        }
        if self.shown_status != highlights_status(&self.model, cx) {
            self.shown_status = highlights_status(&self.model, cx);
            cx.notify();
        }
        // `onMount`: the games of the detectors and the size of the list, each time the
        // section opens.
        let open = self.opens;
        let games = self.model.read(cx).call(cx, |app| app.highlight_games());
        cx.spawn(async move |this, cx| {
            let games = games.await;
            this.update(cx, |this, cx| this.games_arrived(open, games, cx))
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

    /// The games of the detectors of the open `open` arrived.
    fn games_arrived(&mut self, open: u64, games: Vec<HighlightGame>, cx: &mut Context<Self>) {
        if !self.shown || open != self.opens {
            return;
        }
        self.games = games;
        cx.notify();
    }

    /// Read the size of the list and the clips over the cap (`readUsage`), after the newest
    /// config is on the disk: the backend reads the cap from the file (`await save` of
    /// `setCap`).
    fn read_usage(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        let read = self.reads;
        let flush = self.model.read(cx).config_flush();
        let usage = self.model.read(cx).call(cx, move |app| {
            flush.flush(app);
            app.highlights_usage()
        });
        cx.spawn(async move |this, cx| {
            let usage = usage.await;
            this.update(cx, |this, cx| this.usage_arrived(read, usage, cx))
                .ok();
        })
        .detach();
    }

    /// The usage of the read `read` arrived: only the reply of the newest read while the
    /// section shows changes it.
    fn usage_arrived(
        &mut self,
        read: u64,
        usage: fn8_ui::AppResult<HighlightsUsage>,
        cx: &mut Context<Self>,
    ) {
        if !self.shown || read != self.reads {
            return;
        }
        self.usage = usage
            .inspect_err(|error| tracing::warn!("the highlights usage: {error}"))
            .ok();
        cx.notify();
    }

    /// `Save highlights`: the first use gives the focus to the help of `Reads`, so its
    /// tooltip opens 1 time, after a good write and while the section shows
    /// (`if (!(await save(..)) || !on) return` of `setEnabled`).
    pub fn set_enabled(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut next) = self.config(cx) else {
            return;
        };
        next.enabled = on;
        let written = self.model.update(cx, |model, cx| {
            model.update_config_task(|config| config.highlights = next, cx)
        });
        let open = self.opens;
        cx.spawn_in(window, async move |this, cx| {
            if !written.await || !on {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                if !this.shown || open != this.opens {
                    return;
                }
                if this
                    .model
                    .update(cx, |model, cx| model.first_time(INTRODUCED, cx))
                {
                    window.focus(&this.reads_focus, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The field `Cap in GB` took `value`: a new cap, with `Undo` while `Clips expire` shows
    /// after a good write (`if (await save(..)) undoCap = before` of `setCap`); the usage is
    /// read again after the write.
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
        let written = self.model.update(cx, |model, cx| {
            model.update_config_task(|config| config.highlights = next, cx)
        });
        let open = self.opens;
        cx.spawn(async move |this, cx| {
            let written = written.await;
            this.update(cx, |this, cx| {
                // A leave of the section ends its `Undo`: a late reply sets none.
                if open != this.opens {
                    return;
                }
                if written {
                    this.undo_cap = Some(before);
                }
                this.read_usage(cx);
            })
            .ok();
        })
        .detach();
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

    /// The rows of the list `Games`.
    fn rows(&self, cx: &App) -> Vec<GameRow> {
        let Some(config) = self.config(cx) else {
            return Vec::new();
        };
        let status = self.model.read(cx).status(cx).flatten().cloned();
        game_rows(&self.games, status.as_ref(), &config)
    }

    /// The game whose switch is the Tab stop of the list (`tabName`): the game with the focus,
    /// else the first game whose switch is not off.
    fn tab_name(&self, rows: &[GameRow]) -> Option<String> {
        rows.iter()
            .find(|row| Some(&row.name) == self.focus_name.as_ref() && !row.locked)
            .or_else(|| rows.iter().find(|row| !row.locked))
            .map(|row| row.name.clone())
    }

    /// The focus handle of the switch of `name`.
    fn switch_focus(&mut self, name: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.switches
            .entry(name.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// Up and Down in the list `Games` move over the rows whose switch is not off (spec
    /// section 20.11 rule 5, `onListKey`). No key acts while the Keys list or the queue is
    /// open.
    fn list_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let popups = self.model.read(cx).popups(cx);
        if popups.keys || popups.queue {
            return false;
        }
        let step: isize = match kit::key(event) {
            Some("down") if !event.keystroke.modifiers.shift => 1,
            Some("up") if !event.keystroke.modifiers.shift => -1,
            _ => return false,
        };
        let rows = self.rows(cx);
        let open: Vec<String> = rows
            .iter()
            .filter(|row| !row.locked)
            .map(|row| row.name.clone())
            .collect();
        if open.is_empty() {
            return true;
        }
        let tab = self.tab_name(&rows);
        let at = open
            .iter()
            .position(|open| Some(open) == tab.as_ref())
            .unwrap_or(0) as isize;
        let next = (at + step).clamp(0, open.len() as isize - 1) as usize;
        let target = open[next].clone();
        let focus = self.switch_focus(&target, cx);
        self.focus_name = Some(target);
        window.focus(&focus, cx);
        cx.notify();
        true
    }

    /// The `Reads` row: its help glyph has a focus handle, so the first use opens its tip.
    fn render_reads(&self, cx: &App) -> gpui::AnyElement {
        row_with(
            "reads",
            "Reads",
            RowHelp::Focus(TIP_READS, &self.reads_focus),
            text("reads-value", "Own recording only"),
            cx,
        )
    }

    fn render_row(
        &mut self,
        game: &GameRow,
        tab_stop: bool,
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
        let this = cx.weak_entity();
        let switch = Switch::new(
            SharedString::from(format!("{id}-switch")),
            format!("Highlights in {}", game.name),
            game.on,
        )
        .disabled(game.locked)
        .tab_stop(tab_stop)
        .with_focus(self.switch_focus(&game.name, cx))
        .on_change(move |_, _, cx| {
            let name = name.clone();
            this.update(cx, |this, _| this.focus_name = Some(name.clone()))
                .ok();
            model.update(cx, |model, cx| {
                model.update_config(
                    |config| config.highlights = set_game(&config.highlights, &name, !on),
                    cx,
                )
            });
        });
        let this = cx.weak_entity();
        let title: SharedString = game.title.clone().into();
        // `.game:has(.game-toggle[aria-checked="false"]) .game-name` and `:disabled`.
        let name_color = if game.on && !game.locked {
            c.text
        } else {
            c.text_tertiary
        };
        // `.highlight-state`: the text color while it watches or lost the detection.
        let state_color = if matches!(game.detect, Detect::Watching | Detect::Lost) {
            c.text
        } else {
            c.text_secondary
        };
        div()
            .id(id.clone())
            .role(Role::ListItem)
            .aria_label(format!("{}, {state}", game.name))
            .tooltip(move |_, cx| kit::tip_view(title.clone(), cx))
            .on_key_down(move |event, window, cx| {
                let taken = this
                    .update(cx, |this, cx| this.list_key(event, window, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            })
            .flex()
            .items_center()
            .gap(px(size::SPACE_3))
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
                    .text_color(name_color)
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
                    .gap(px(size::SPACE_2))
                    .w(px(STATE_WIDTH))
                    .whitespace_nowrap()
                    .type_style(font::CAPTION)
                    .text_color(state_color)
                    .children(mark)
                    .when(!words.text.is_empty(), |el| {
                        el.child(text(SharedString::from(format!("{id}-state")), words.text))
                    }),
            )
            .child(switch)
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
            // `.settings-group > .infobar`: 8 px above and below.
            section = section.child(div().my(px(size::SPACE_2)).child(bar));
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
        let tab = self.tab_name(&rows);
        let items: Vec<_> = rows
            .iter()
            .map(|game| {
                let tab_stop = tab.as_deref() == Some(game.name.as_str());
                self.render_row(game, tab_stop, cx)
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
            model::local_offset_min(),
        );
        section.children(lost.map(|view| {
            let bar = LostBar::new("highlights-lost", view, move |game, _, cx| {
                let game = game.to_owned();
                model.update(cx, |model, cx| {
                    model.update_config(
                        |config| config.highlights = turn_off(&config.highlights, &game),
                        cx,
                    )
                });
            });
            // `.settings-group > .infobar`: 8 px above and below.
            div().my(px(size::SPACE_2)).child(bar)
        }))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, KeyDownEvent, Keystroke, TestAppContext, VisualTestContext};

    use super::HighlightsSection;
    use crate::screens::settings::Section as _;
    use crate::screens::settings::test_app::section_with;

    /// The section Highlights of the sample app.
    fn highlights(cx: &mut TestAppContext) -> (&mut VisualTestContext, Entity<HighlightsSection>) {
        let (cx, _, section) = section_with(cx, "highlights", "Highlights", |_| {});
        (cx, section)
    }

    /// Up or Down in a list with no game whose switch can take the focus takes the key and
    /// moves nothing: no panic.
    #[gpui::test]
    fn the_arrows_in_a_list_with_no_open_game_move_nothing(cx: &mut TestAppContext) {
        let (cx, section) = highlights(cx);
        let event = KeyDownEvent {
            keystroke: Keystroke::parse("down").expect("a key"),
            is_held: false,
            prefer_character_input: false,
        };
        cx.update(|window, cx| {
            section.update(cx, |section, cx| {
                section.games.clear();
                assert!(section.list_key(&event, window, cx));
                assert_eq!(section.focus_name, None);
            })
        });
    }

    /// The usage of a new cap is read after the newest config is on the disk: with a write in
    /// flight, the change of the cap waits behind it, and the usage still gives the new cap
    /// (the mock reads the cap from its config).
    #[gpui::test]
    fn the_usage_of_a_new_cap_reads_the_new_cap(cx: &mut TestAppContext) {
        let (cx, section) = highlights(cx);
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                section.set_cap(20.0, cx);
                section.set_cap(30.0, cx);
            })
        });
        cx.run_until_parked();
        let cap = section.read_with(cx, |section, _| {
            section.usage.as_ref().map(|usage| usage.cap_bytes)
        });
        assert_eq!(cap, Some(30 * super::GB));
    }

    /// A kept section: the replies of an open that the user left change nothing, and the
    /// leave ends `Undo` of `Clips expire`.
    #[gpui::test]
    fn the_replies_after_a_leave_change_nothing(cx: &mut TestAppContext) {
        let (cx, section) = highlights(cx);
        cx.update(|window, cx| {
            section.update(cx, |section, cx| {
                section.games.clear();
                section.usage = None;
                section.set_cap(20.0, cx);
                section.shown(true, window, cx);
                section.shown(false, window, cx);
            })
        });
        cx.run_until_parked();
        section.read_with(cx, |section, _| {
            assert!(section.games.is_empty(), "the games of a left open");
            assert!(section.usage.is_none(), "the usage of a left open");
            assert_eq!(section.undo_cap, None, "the leave ends Undo");
        });
    }
}
