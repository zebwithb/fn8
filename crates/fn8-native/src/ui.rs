//! The fn8 window in CPUI: the library screen and the player, in the design v2 look.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cpui::{App, Color, Frame, Key, Rect, Response, Sizing, Ui};
use fn8_types::clip::ClipMeta;

use crate::data::{
    LibraryData, LocalTime, day_header, game_name, length_text, local_time, now_unix_ms,
    size_badge, storage_line,
};
use crate::player::Player;
use crate::status::{Recorder, Symbol};
use crate::theme::{Tokens, gray};
use crate::thumbs::Thumbs;

/// The tag of the custom area that shows the video.
const VIDEO_AREA: u32 = 1;

/// The order of the clip grid (design v2 section 5.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Newest first, with day headers.
    #[default]
    Newest,
    /// Oldest first, with day headers.
    Oldest,
    /// Largest first, no day headers.
    Largest,
    /// Smallest first, no day headers.
    Smallest,
}

impl Sort {
    fn label(self) -> &'static str {
        match self {
            Sort::Newest => "Newest",
            Sort::Oldest => "Oldest",
            Sort::Largest => "Largest",
            Sort::Smallest => "Smallest",
        }
    }

    fn next(self) -> Sort {
        match self {
            Sort::Newest => Sort::Oldest,
            Sort::Oldest => Sort::Largest,
            Sort::Largest => Sort::Smallest,
            Sort::Smallest => Sort::Newest,
        }
    }
}

/// The kind of a rectangle that the last frame drew, for the pixel checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// A control or a framed cell: its corners must be square.
    Control,
    /// A thumbnail or the video: excluded from the gray check.
    Picture,
    /// A help glyph: a control with a tooltip.
    Help,
}

/// The fn8 app: the library screen, and the player when a clip is open.
pub struct Fn8App {
    /// Dark (black) or light (white) theme.
    pub dark: bool,
    /// The clips and the game list.
    pub data: LibraryData,
    /// Thumbnails by clip path.
    pub thumbs: Thumbs,
    /// The recorder state of the top bar.
    pub recorder: Arc<Mutex<Recorder>>,
    /// The open clip.
    pub player: Option<Player>,
    /// The size of the player frames: fit within this many pixels.
    pub video_max: (u32, u32),
    /// Rectangles drawn in the last frame, for the pixel checks.
    pub drawn: Vec<(Drawn, Rect)>,
    /// Start the thumbnail thread on the first frame (off when the caller loads them).
    pub load_thumbs: bool,
    /// Errors since the start, also printed to stderr.
    pub errors: Vec<String>,
    game: Option<String>,
    search: String,
    sort: Sort,
    favorites_only: bool,
    today: LocalTime,
    started: bool,
    video_revision: u64,
}

impl Fn8App {
    /// The app over `data`. Thumbnails load on a thread after the first frame.
    pub fn new(data: LibraryData, dark: bool) -> Fn8App {
        Fn8App {
            dark,
            data,
            thumbs: Thumbs::default(),
            recorder: Arc::new(Mutex::new(Recorder::NotRunning)),
            player: None,
            video_max: (1600, 900),
            drawn: Vec::new(),
            load_thumbs: true,
            errors: Vec::new(),
            game: None,
            search: String::new(),
            sort: Sort::Newest,
            favorites_only: false,
            today: local_time(now_unix_ms()),
            started: false,
            video_revision: 0,
        }
    }

    /// Sets the date that the day headers count from.
    pub fn set_today(&mut self, today: LocalTime) {
        self.today = today;
    }

    /// Opens `path` in the player. `wake` asks the window for a new frame.
    pub fn open_clip(&mut self, path: &Path, wake: Arc<dyn Fn() + Send + Sync>) {
        self.player = None;
        match Player::open(path, self.video_max.0, self.video_max.1, wake) {
            Ok(player) => self.player = Some(player),
            Err(e) => self.error(format!("cannot open {}: {e}", path.display())),
        }
    }

    fn error(&mut self, message: String) {
        eprintln!("fn8-native: {message}");
        self.errors.push(message);
    }

    fn tokens(&self) -> Tokens {
        Tokens::of(self.dark)
    }

    /// The clips that the grid shows, in the grid order.
    pub fn visible_clips(&self) -> Vec<&ClipMeta> {
        let needle = self.search.to_lowercase();
        let mut clips: Vec<&ClipMeta> = self
            .data
            .clips
            .iter()
            .filter(|c| self.game.as_ref().is_none_or(|g| &c.game == g))
            .filter(|c| !self.favorites_only || c.favorite)
            .filter(|c| {
                needle.is_empty()
                    || title_of(c).to_lowercase().contains(&needle)
                    || c.game.to_lowercase().contains(&needle)
                    || c.path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&needle))
            })
            .collect();
        match self.sort {
            Sort::Newest => {}
            Sort::Oldest => clips.reverse(),
            Sort::Largest => clips.sort_by_key(|c| std::cmp::Reverse(c.bytes)),
            Sort::Smallest => clips.sort_by_key(|c| c.bytes),
        }
        clips
    }
}

/// The title of a card: the user title, else the game name.
fn title_of(clip: &ClipMeta) -> &str {
    clip.title.as_deref().unwrap_or(game_name(&clip.game))
}

fn wake_of(ui: &Ui<'_>) -> Arc<dyn Fn() + Send + Sync> {
    let waker = ui.waker();
    Arc::new(move || waker.wake())
}

impl App for Fn8App {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.drawn.clear();
        if !self.started {
            self.started = true;
            if self.load_thumbs {
                self.thumbs.load(clip_paths(&self.data), ui.waker());
            }
        }
        let k = self.tokens();
        let theme = k.theme();
        if ui.theme() != theme {
            ui.set_theme(theme);
        }
        ui.column()
            .fill()
            .bg(gray(k.bg))
            .text_color(gray(k.text))
            .children(|ui| {
                if self.player.is_some() {
                    self.player_screen(ui, k);
                } else {
                    self.top_bar(ui, k);
                    ui.row().fill().children(|ui| {
                        self.sidebar(ui, k);
                        vline(ui, k);
                        self.library_main(ui, k);
                    });
                    self.status_bar(ui, k, "LIBRARY", &self.data.folder.display().to_string());
                }
            });
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag != VIDEO_AREA {
            return;
        }
        frame.rect(rect, gray(0));
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let Some(video) = player.frame() else {
            return;
        };
        // The decoder scales to the area's size in physical pixels; then the frame is copied
        // as is. After a resize, the renderer scales it (nearest pixel, no filter).
        let (w, h) = (video.image.width(), video.image.height());
        let px = frame.scale();
        let (aw, ah) = (rect.w * px, rect.h * px);
        let (fw, fh) = (w as f32, h as f32);
        let exact = fw <= aw + 0.5 && fh <= ah + 0.5 && (aw - fw <= 4.0 || ah - fh <= 4.0);
        if exact {
            let x = rect.x + (rect.w - fw / px) / 2.0;
            let y = rect.y + (rect.h - fh / px) / 2.0;
            frame.pixels((x, y), w, h, video.image.pixels(), rect);
        } else {
            let scale = (aw / fw).min(ah / fh);
            let (dw, dh) = (fw * scale / px, fh * scale / px);
            let at = Rect::new(
                rect.x + (rect.w - dw) / 2.0,
                rect.y + (rect.h - dh) / 2.0,
                dw,
                dh,
            );
            frame.pixels_scaled(at, w, h, video.image.pixels(), rect);
        }
    }
}

// ---------- Shared parts ----------

fn vline(ui: &mut Ui<'_>, k: Tokens) {
    ui.row().w(1).h_fill().bg(gray(k.stroke)).children(|_| {});
}

fn hline(ui: &mut Ui<'_>, k: Tokens) {
    ui.row().w_fill().h(1).bg(gray(k.stroke)).children(|_| {});
}

impl Fn8App {
    fn control(&mut self, r: &Response) {
        self.drawn.push((Drawn::Control, r.rect()));
    }

    /// A text button with a 1 px frame. `inverse` makes it the primary action.
    fn button(&mut self, ui: &mut Ui<'_>, k: Tokens, label: &str, inverse: bool) -> Response {
        let (bg, fg, hover) = if inverse {
            (k.inv, k.on_inv, k.inv_hover)
        } else {
            (k.control, k.text, k.control_hover)
        };
        let (_, r) = ui
            .row()
            .h(28)
            .px(10)
            .items_center()
            .bg(gray(bg))
            .border(1, gray(if inverse { k.inv } else { k.stroke_control }))
            .hover(|s| s.bg(gray(hover)))
            .children_with_response(|ui| {
                ui.text(label).font_bold().text_color(gray(fg));
            });
        self.control(&r);
        r
    }

    /// The `?` help glyph with its tooltip (design v2 section 3.6).
    fn help(&mut self, ui: &mut Ui<'_>, label: &str, tip: &str) {
        let r = ui
            .button("?")
            .outline()
            .small()
            .w(20)
            .aria_label(format_args!("Help: {label}"))
            .tooltip(tip)
            .response();
        self.drawn.push((Drawn::Help, r.rect()));
    }

    /// A 20 px cell with a symbol (design v2 "mark").
    fn mark(&mut self, ui: &mut Ui<'_>, color: Color, symbol: fn(&mut cpui::Painter<'_>, Color)) {
        let r = ui.canvas(20, 20).paint(|p| symbol(p, color));
        self.control(&r);
    }

    fn status_bar(&mut self, ui: &mut Ui<'_>, k: Tokens, screen: &str, data: &str) {
        hline(ui, k);
        ui.row()
            .w_fill()
            .h(27)
            .items_center()
            .bg(gray(k.surface))
            .children(|ui| {
                ui.row()
                    .h_fill()
                    .px(16)
                    .items_center()
                    .bg(gray(k.inv))
                    .children(|ui| {
                        ui.text(screen)
                            .text_sm()
                            .font_bold()
                            .text_color(gray(k.on_inv));
                    });
                ui.row().px(16).children(|ui| {
                    ui.text(data)
                        .text_sm()
                        .text_color(gray(k.text_secondary))
                        .truncate();
                });
                ui.spacer();
                ui.row().pr(8).children(|ui| {
                    let r = ui
                        .row()
                        .h(20)
                        .px(6)
                        .gap(6)
                        .items_center()
                        .border(1, gray(k.stroke_control))
                        .children_with_response(|ui| {
                            ui.text("Keys").text_sm().font_bold();
                            ui.text("?").text_sm().text_color(gray(k.text_tertiary));
                        })
                        .1;
                    self.control(&r);
                });
            });
    }

    // ---------- Library ----------

    fn top_bar(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        let recorder = self
            .recorder
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        ui.row()
            .w_fill()
            .h(39)
            .items_center()
            .bg(gray(k.surface))
            .children(|ui| {
                ui.row()
                    .h_fill()
                    .px(16)
                    .items_center()
                    .bg(gray(k.inv))
                    .children(|ui| {
                        ui.text("fn8").font_bold().text_color(gray(k.on_inv));
                    });
                for (name, selected) in [("Library", true), ("Settings", false)] {
                    ui.column().h_fill().px(16).children(|ui| {
                        ui.spacer();
                        let t = ui.text(name);
                        if selected {
                            t.font_bold();
                        } else {
                            t.text_color(gray(k.text_secondary));
                        }
                        ui.spacer();
                        let bar = if selected { k.text } else { k.surface };
                        ui.row().w_fill().h(2).bg(gray(bar)).children(|_| {});
                    });
                    vline(ui, k);
                }
                ui.spacer();
                let (symbol, text) = recorder.display();
                ui.row().gap(8).items_center().pr(16).children(|ui| {
                    let color = gray(k.text);
                    ui.canvas(12, 12)
                        .aria_label(format_args!("Recorder: {text}"))
                        .paint(|p| state_symbol(p, symbol, color));
                    let t = ui.text(&text).text_color(gray(k.text_secondary));
                    if symbol == Symbol::Triangle {
                        t.font_bold();
                    }
                });
                ui.row().gap(8).items_center().pr(12).children(|ui| {
                    ui.text("Buffer").font_bold();
                    let on = recorder.buffer_on();
                    let (_, r) = ui
                        .row()
                        .h(24)
                        .border(1, gray(k.stroke_control))
                        .children_with_response(|ui| {
                            for (label, active) in [("Off", !on), ("On", on)] {
                                let (bg, fg) = if active {
                                    (k.inv, k.on_inv)
                                } else {
                                    (k.control, k.text_tertiary)
                                };
                                ui.row()
                                    .h_fill()
                                    .px(10)
                                    .items_center()
                                    .bg(gray(bg))
                                    .children(|ui| {
                                        ui.text(label).text_sm().font_bold().text_color(gray(fg));
                                    });
                            }
                        });
                    self.control(&r);
                });
            });
        hline(ui, k);
    }

    fn sidebar(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        let total = self.data.clips.len();
        let games = self.data.games.clone();
        ui.column()
            .w(208)
            .h_fill()
            .bg(gray(k.surface))
            .children(|ui| {
                ui.row().px(16).pt(16).pb(8).children(|ui| {
                    ui.text("GAMES")
                        .text_sm()
                        .font_bold()
                        .text_color(gray(k.text_secondary));
                });
                ui.scroll().w_fill().h_fill().children(|ui| {
                    let rows = std::iter::once((None, "All games".to_owned(), total)).chain(
                        games
                            .iter()
                            .map(|(g, n)| (Some(g.clone()), game_name(g).to_owned(), *n)),
                    );
                    for (game, name, count) in rows {
                        let selected = self.game == game;
                        ui.key(&name, |ui| {
                            let bg = if selected { k.selected } else { k.surface };
                            let (_, r) = ui
                                .row()
                                .w_fill()
                                .h(28)
                                .items_center()
                                .bg(gray(bg))
                                .hover(|s| s.bg(gray(k.surface_hover)))
                                .children_with_response(|ui| {
                                    let bar = if selected { k.text } else { bg };
                                    ui.row().w(2).h_fill().bg(gray(bar)).children(|_| {});
                                    ui.row().w_fill().pl(14).pr(16).items_center().children(
                                        |ui| {
                                            if selected {
                                                ui.text(&name).truncate().font_bold();
                                            } else {
                                                ui.text(&name).truncate();
                                            }
                                            ui.spacer();
                                            ui.text(count)
                                                .text_sm()
                                                .text_color(gray(k.text_tertiary));
                                        },
                                    );
                                });
                            if r.clicked() {
                                self.game = game.clone();
                            }
                        });
                    }
                });
                hline(ui, k);
                ui.column().w_fill().p(16).gap(8).children(|ui| {
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.text("STORAGE")
                            .text_sm()
                            .font_bold()
                            .text_color(gray(k.text_secondary));
                        self.help(
                            ui,
                            "Storage",
                            "Space that clips use, and the cap after which fn8 removes the oldest clips.",
                        );
                    });
                    ui.text(storage_line(self.data.used_bytes, self.data.cap_bytes))
                        .font_bold();
                    if let Some(cap) = self.data.cap_bytes {
                        let part = (self.data.used_bytes as f32 / cap as f32).clamp(0.0, 1.0);
                        let (fill, edge) = (gray(k.text), gray(k.stroke_control));
                        let r = ui.canvas(Sizing::FILL, 10).paint(|p| {
                            let (w, h) = p.size();
                            p.rect(Rect::new(0.0, 0.0, w, h), edge);
                            p.rect(Rect::new(1.0, 1.0, w - 2.0, h - 2.0), gray(k.surface));
                            p.rect(Rect::new(1.0, 1.0, (w - 2.0) * part, h - 2.0), fill);
                        });
                        self.control(&r);
                    }
                });
            });
    }

    fn library_main(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        ui.column().fill().children(|ui| {
            self.toolbar(ui, k);
            hline(ui, k);
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().p(16).gap(12).children(|ui| {
                    self.grid(ui, k);
                });
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        let favorites = self.data.clips.iter().filter(|c| c.favorite).count();
        let found = self.visible_clips().len();
        ui.row()
            .w_fill()
            .h(43)
            .px(16)
            .gap(8)
            .items_center()
            .children(|ui| {
                let (_, r) = ui
                    .row()
                    .w(240)
                    .h(28)
                    .pl(6)
                    .gap(4)
                    .items_center()
                    .border(1, gray(k.stroke_control))
                    .children_with_response(|ui| {
                        let r = ui
                            .row()
                            .w(18)
                            .h(18)
                            .center()
                            .border(1, gray(k.stroke_control))
                            .children_with_response(|ui| {
                                ui.text("/").text_sm().text_color(gray(k.text_tertiary));
                            })
                            .1;
                        self.control(&r);
                        let input = ui
                            .text_input(&mut self.search)
                            .placeholder("Search")
                            .w(Sizing::FILL)
                            .aria_label("Search clips")
                            .response();
                        self.control(&input);
                        if ui.key_pressed(Key::Escape) && input.focused() {
                            self.search.clear();
                        }
                    });
                self.control(&r);
                let (_, r) = ui
                    .row()
                    .h(28)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .border(1, gray(k.stroke_control))
                    .hover(|s| s.bg(gray(k.control_hover)))
                    .children_with_response(|ui| {
                        ui.text(self.sort.label()).font_bold();
                        let c = gray(k.text);
                        ui.canvas(10, 10).paint(|p| down_triangle(p, c));
                    });
                self.control(&r);
                if r.clicked() {
                    self.sort = self.sort.next();
                }
                let on = self.favorites_only;
                let (bg, fg) = if on {
                    (k.inv, k.on_inv)
                } else {
                    (k.control, k.text)
                };
                let (_, r) = ui
                    .row()
                    .h(28)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .bg(gray(bg))
                    .border(1, gray(if on { k.inv } else { k.stroke_control }))
                    .children_with_response(|ui| {
                        let c = gray(fg);
                        ui.canvas(14, 14)
                            .aria_label("Favorites only")
                            .paint(|p| star(p, c, on));
                        ui.text(favorites).font_bold().text_color(c);
                    });
                self.control(&r);
                if r.clicked() {
                    self.favorites_only = !self.favorites_only;
                }
                ui.spacer();
                if !self.search.is_empty() {
                    ui.text(format_args!("{found}/{}", self.data.clips.len()))
                        .text_color(gray(k.text_tertiary));
                }
            });
    }

    fn grid(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        let clips: Vec<ClipMeta> = self.visible_clips().into_iter().cloned().collect();
        if clips.is_empty() {
            ui.row().w_fill().py(48).gap(8).center().children(|ui| {
                let c = gray(k.text);
                self.mark(ui, c, info_symbol);
                ui.text(if self.data.clips.is_empty() {
                    "No clips yet"
                } else {
                    "No match"
                });
            });
            return;
        }
        let headers = matches!(self.sort, Sort::Newest | Sort::Oldest);
        let mut groups: Vec<(String, Vec<ClipMeta>)> = Vec::new();
        for clip in clips {
            let day = if headers {
                day_header(local_time(clip.created_unix_ms), self.today)
            } else {
                String::new()
            };
            match groups.last_mut() {
                Some((d, list)) if *d == day => list.push(clip),
                _ => groups.push((day, vec![clip])),
            }
        }
        for (day, list) in groups {
            if headers {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text(&day).text_sm().font_bold();
                    ui.text(list.len())
                        .text_sm()
                        .text_color(gray(k.text_tertiary));
                    ui.row().w_fill().h(1).bg(gray(k.stroke)).children(|_| {});
                });
            }
            ui.grid(240).w_fill().gap(12).children(|ui| {
                for clip in &list {
                    ui.key(&clip.path, |ui| self.card(ui, k, clip));
                }
            });
        }
    }

    fn card(&mut self, ui: &mut Ui<'_>, k: Tokens, clip: &ClipMeta) {
        let limit = self.data.limit_of(clip);
        let over = clip.bytes > limit;
        let thumb = self.thumbs.get(&clip.path);
        let has_title = clip.title.is_some();
        let time = local_time(clip.created_unix_ms);
        let clock = format!("{:02}:{:02}", time.hour, time.minute);
        let detail = if has_title {
            format!("{} · {clock}", game_name(&clip.game))
        } else {
            clock
        };
        let (_, card) = ui
            .column()
            .w_fill()
            .bg(gray(k.surface))
            .border(1, gray(k.stroke))
            .p(1)
            .hover(|s| s.bg(gray(k.surface_hover)))
            .children_with_response(|ui| {
                let (_, pic) = ui
                    .stack()
                    .w_fill()
                    .aspect_ratio(16.0 / 9.0)
                    .bg(gray(0))
                    .children_with_response(|ui| {
                        if let Some(bitmap) = &thumb {
                            ui.image(bitmap)
                                .size(Sizing::FILL, Sizing::FILL)
                                .alt(title_of(clip));
                        }
                        ui.column().fill().children(|ui| {
                            ui.spacer();
                            ui.row().w_fill().children(|ui| {
                                ui.spacer();
                                ui.row().px(4).py(2).bg(gray(0).alpha(0.78)).children(|ui| {
                                    ui.text(length_text(clip.duration_ms))
                                        .text_sm()
                                        .font_bold()
                                        .text_color(gray(0xff));
                                });
                            });
                        });
                    });
                self.drawn.push((Drawn::Picture, pic.rect()));
                ui.column().w_fill().px(10).pt(10).gap(2).children(|ui| {
                    ui.text(title_of(clip)).font_bold().truncate();
                    ui.text(&detail)
                        .text_sm()
                        .text_color(gray(k.text_tertiary))
                        .truncate();
                });
                ui.row()
                    .w_fill()
                    .p(10)
                    .gap(8)
                    .items_center()
                    .children(|ui| {
                        self.size_badge(ui, k, clip.bytes, limit);
                        ui.spacer();
                        let label = if over { "Fit" } else { "Copy" };
                        let r = self.button(ui, k, label, over);
                        if r.clicked()
                            && !over
                            && let Err(e) = fn8_shell::copy_file_to_clipboard(&clip.path)
                        {
                            self.error(format!("copy: {e}"));
                        }
                    });
            });
        self.control(&card);
        if card.double_clicked() {
            // Decode at the size of the player area in physical pixels: the window less the
            // player's bars (175 px).
            let (w, h) = ui.window_size();
            let px = ui.scale_factor();
            self.video_max = ((w * px) as u32, ((h - 175.0).max(90.0) * px) as u32);
            let wake = wake_of(ui);
            self.open_clip(&clip.path, wake);
        }
    }

    /// `[✓|18.4/20 MB]`: a frame when it fits, the inverse fill and a cross when over.
    fn size_badge(&mut self, ui: &mut Ui<'_>, k: Tokens, bytes: u64, limit: u64) {
        let over = bytes > limit;
        let (bg, fg) = if over {
            (k.inv, k.on_inv)
        } else {
            (k.control, k.text)
        };
        let label = if over { "Over the limit: " } else { "Fits: " };
        let text = size_badge(bytes, limit);
        let (_, r) = ui
            .row()
            .h(24)
            .items_center()
            .bg(gray(bg))
            .border(1, gray(if over { k.inv } else { k.stroke_control }))
            .children_with_response(|ui| {
                let c = gray(fg);
                ui.row().w(22).h_fill().center().children(|ui| {
                    ui.canvas(12, 12)
                        .aria_label(label)
                        .paint(|p| if over { cross(p, c) } else { check(p, c) });
                });
                ui.row()
                    .w(1)
                    .h_fill()
                    .bg(gray(if over { k.on_inv } else { k.stroke_control }))
                    .children(|_| {});
                ui.row().px(8).children(|ui| {
                    let t = ui.text(&text).text_sm().text_color(c);
                    if over {
                        t.font_bold();
                    }
                });
            });
        self.control(&r);
    }

    // ---------- Player ----------

    fn player_screen(&mut self, ui: &mut Ui<'_>, k: Tokens) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let changed = player.advance();
        let path = player.path.clone();
        let info = player.info.clone();
        let playing = player.is_playing();
        let position = player.position();
        let audio_out = player.audio_out;
        let peaks = player
            .waveform
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map(|w| Arc::clone(&w.peaks));
        if changed {
            self.video_revision += 1;
        }
        let clip = self.data.clips.iter().find(|c| c.path == path).cloned();
        let mut toggle = ui.key_pressed(Key::Space);
        let mut back = ui.key_pressed(Key::Escape);
        let mut seek = None;
        if ui.key_pressed(Key::Left) {
            seek = Some(position - 5.0);
        }
        if ui.key_pressed(Key::Right) {
            seek = Some(position + 5.0);
        }

        // Header, 44 px.
        ui.row()
            .w_fill()
            .h(43)
            .px(12)
            .gap(12)
            .items_center()
            .bg(gray(k.surface))
            .children(|ui| {
                let (_, r) = ui
                    .row()
                    .h(28)
                    .px(8)
                    .gap(8)
                    .items_center()
                    .border(1, gray(k.stroke_control))
                    .hover(|s| s.bg(gray(k.control_hover)))
                    .children_with_response(|ui| {
                        let c = gray(k.text);
                        ui.canvas(14, 14)
                            .aria_label("Back")
                            .paint(|p| left_arrow(p, c));
                        ui.text("Esc").text_sm().text_color(gray(k.text_tertiary));
                    });
                self.control(&r);
                back |= r.clicked();
                let title = clip.as_ref().map_or("Clip", title_of).to_owned();
                ui.text(title).font_bold().truncate();
                let game = clip.as_ref().map_or("", |c| game_name(&c.game)).to_owned();
                ui.text(format_args!(
                    "{game} · {} · {} x {} · {:.0} fps",
                    length_text((info.duration * 1000.0) as u32),
                    info.width,
                    info.height,
                    info.fps
                ))
                .text_sm()
                .text_color(gray(k.text_tertiary))
                .truncate();
                ui.spacer();
                if let Some(c) = &clip {
                    let limit = self.data.limit_of(c);
                    self.size_badge(ui, k, c.bytes, limit);
                }
            });
        hline(ui, k);

        // The video.
        let r = ui
            .custom_area(VIDEO_AREA, Sizing::FILL, Sizing::FILL)
            .opaque()
            .revision(self.video_revision)
            .aria_label("Video")
            .response();
        self.drawn.push((Drawn::Picture, r.rect()));
        toggle |= r.clicked();
        hline(ui, k);

        // Transport, 28 px.
        ui.row()
            .w_fill()
            .h(28)
            .px(12)
            .gap(12)
            .items_center()
            .bg(gray(k.surface))
            .children(|ui| {
                let (_, r) = ui
                    .row()
                    .h(22)
                    .px(6)
                    .gap(6)
                    .items_center()
                    .border(1, gray(k.stroke_control))
                    .hover(|s| s.bg(gray(k.control_hover)))
                    .children_with_response(|ui| {
                        let c = gray(k.text);
                        ui.canvas(12, 12)
                            .aria_label(if playing { "Pause" } else { "Play" })
                            .paint(|p| if playing { pause(p, c) } else { play(p, c) });
                        ui.text("Space").text_sm().text_color(gray(k.text_tertiary));
                    });
                self.control(&r);
                toggle |= r.clicked();
                ui.text(format_args!(
                    "{} / {}",
                    clock_text(position),
                    clock_text(info.duration)
                ))
                .text_sm();
                ui.spacer();
                if !audio_out {
                    let c = gray(k.text);
                    self.mark(ui, c, muted_speaker);
                    ui.text("Muted")
                        .text_sm()
                        .text_color(gray(k.text_secondary));
                    self.help(
                        ui,
                        "Muted",
                        "Audio output is off: set FN8_ALLOW_AUDIO_RENDER=1 to hear the clip.",
                    );
                }
            });
        hline(ui, k);

        // The waveform with the playhead; a click or a drag seeks.
        let (wave, line, head) = (gray(k.text_secondary), gray(k.stroke), gray(k.text));
        let bg = gray(k.surface);
        let part = (position / info.duration.max(1e-6)) as f32;
        let r = ui
            .canvas(Sizing::FILL, 72)
            .aria_label("Timeline")
            .aria_range(position, 0.0, info.duration)
            .paint(|p| {
                let (w, h) = p.size();
                p.rect(Rect::new(0.0, 0.0, w, h), bg);
                let mid = h / 2.0;
                p.rect(Rect::new(0.0, mid, w, 1.0), line);
                if let Some(peaks) = &peaks {
                    let columns = w.max(1.0) as usize;
                    for x in 0..columns {
                        let a = x * peaks.len() / columns;
                        let b = ((x + 1) * peaks.len() / columns).max(a + 1);
                        let (lo, hi) = peaks[a..b.min(peaks.len())]
                            .iter()
                            .fold((0.0f32, 0.0f32), |(l, h), &(pl, ph)| (l.min(pl), h.max(ph)));
                        let top = mid - hi.clamp(0.0, 1.0) * (mid - 4.0);
                        let bottom = mid - lo.clamp(-1.0, 0.0) * (mid - 4.0);
                        p.rect(Rect::new(x as f32, top, 1.0, (bottom - top).max(1.0)), wave);
                    }
                }
                p.rect(Rect::new((w * part).floor() - 1.0, 0.0, 2.0, h), head);
            });
        if r.pressed()
            && let Some((x, _)) = ui.pointer()
        {
            let rect = r.rect();
            let at = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
            seek = Some(f64::from(at) * info.duration);
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.status_bar(ui, k, "PLAYER", &name);

        if back {
            self.player = None;
            return;
        }
        if let Some(player) = self.player.as_mut() {
            if let Some(s) = seek {
                player.seek(s);
            }
            if toggle {
                player.toggle();
            }
        }
    }
}

/// `0:23.4`: minutes, seconds and tenths.
fn clock_text(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0) as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

// ---------- Symbols: straight lines only, in the text color ----------

fn state_symbol(p: &mut cpui::Painter<'_>, symbol: Symbol, c: Color) {
    let (w, h) = p.size();
    match symbol {
        Symbol::Frame => frame_box(p, Rect::new(0.0, 0.0, w, h), 1.5, c),
        Symbol::FrameDot => {
            frame_box(p, Rect::new(0.0, 0.0, w, h), 1.5, c);
            p.rect(Rect::new(w * 0.3, h * 0.3, w * 0.4, h * 0.4), c);
        }
        Symbol::Solid => p.rect(Rect::new(0.0, 0.0, w, h), c),
        Symbol::Triangle => {
            for row in 0..h as usize {
                let y = row as f32;
                let half = (y + 1.0) / h * w / 2.0;
                p.rect(Rect::new(w / 2.0 - half, y, half * 2.0, 1.0), c);
            }
        }
    }
}

fn frame_box(p: &mut cpui::Painter<'_>, r: Rect, t: f32, c: Color) {
    p.rect(Rect::new(r.x, r.y, r.w, t), c);
    p.rect(Rect::new(r.x, r.y + r.h - t, r.w, t), c);
    p.rect(Rect::new(r.x, r.y, t, r.h), c);
    p.rect(Rect::new(r.x + r.w - t, r.y, t, r.h), c);
}

fn check(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    p.line((w * 0.12, h * 0.55), (w * 0.4, h * 0.82), 1.75, c);
    p.line((w * 0.4, h * 0.82), (w * 0.9, h * 0.2), 1.75, c);
}

fn cross(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    p.line((w * 0.15, h * 0.15), (w * 0.85, h * 0.85), 1.75, c);
    p.line((w * 0.85, h * 0.15), (w * 0.15, h * 0.85), 1.75, c);
}

fn down_triangle(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    let rows = (h * 0.5) as usize;
    for row in 0..rows {
        let inset = row as f32;
        p.rect(Rect::new(inset, h * 0.25 + inset, w - 2.0 * inset, 1.0), c);
    }
}

fn play(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    for col in 0..w as usize {
        let x = col as f32;
        let half = (1.0 - x / w) * h / 2.0;
        p.rect(Rect::new(x, h / 2.0 - half, 1.0, half * 2.0), c);
    }
}

fn pause(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    p.rect(Rect::new(w * 0.15, 0.0, w * 0.25, h), c);
    p.rect(Rect::new(w * 0.6, 0.0, w * 0.25, h), c);
}

fn left_arrow(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    p.line((w * 0.1, h / 2.0), (w * 0.9, h / 2.0), 1.5, c);
    p.line((w * 0.1, h / 2.0), (w * 0.45, h * 0.15), 1.5, c);
    p.line((w * 0.1, h / 2.0), (w * 0.45, h * 0.85), 1.5, c);
}

fn star(p: &mut cpui::Painter<'_>, c: Color, filled: bool) {
    let (w, h) = p.size();
    let (cx, cy, r) = (w / 2.0, h / 2.0 + 0.5, w / 2.0);
    let points: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
            let rr = if i % 2 == 0 { r } else { r * 0.42 };
            (cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect();
    for i in 0..10 {
        p.line(points[i], points[(i + 1) % 10], 1.25, c);
    }
    if filled {
        for i in (1..10).step_by(2) {
            p.line((cx, cy), points[i], r * 0.42 * 1.2, c);
        }
    }
}

fn info_symbol(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    frame_box(p, Rect::new(0.0, 0.0, w, h), 1.0, c);
    p.rect(Rect::new(w / 2.0 - 1.0, h * 0.25, 2.0, 2.0), c);
    p.rect(Rect::new(w / 2.0 - 1.0, h * 0.4, 2.0, h * 0.38), c);
}

fn muted_speaker(p: &mut cpui::Painter<'_>, c: Color) {
    let (w, h) = p.size();
    p.rect(Rect::new(w * 0.15, h * 0.38, w * 0.15, h * 0.24), c);
    p.line((w * 0.3, h * 0.38), (w * 0.5, h * 0.2), 1.5, c);
    p.line((w * 0.3, h * 0.62), (w * 0.5, h * 0.8), 1.5, c);
    p.line((w * 0.5, h * 0.2), (w * 0.5, h * 0.8), 1.5, c);
    p.line((w * 0.62, h * 0.38), (w * 0.86, h * 0.62), 1.5, c);
    p.line((w * 0.86, h * 0.38), (w * 0.62, h * 0.62), 1.5, c);
}

/// The paths of clips, for the thumbnail loader.
pub fn clip_paths(data: &LibraryData) -> Vec<PathBuf> {
    data.clips.iter().map(|c| c.path.clone()).collect()
}
