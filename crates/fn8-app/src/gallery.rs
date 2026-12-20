//! The gallery of the kit: the tab `Kit` of `fn8-app.exe --demo` only. Each group shows first
//! its live controls, which keep their value and react to the mouse and the keys (a menu item
//! and a button show a snackbar with their name), and then, in a row under the caption
//! `STATES`, the same control in each forced look (hover, press, focus, disabled) for the
//! pictures and the checks of the look.
//!
//! No control of the gallery opens by itself in the program. The forced open states (an open
//! select, an open help glyph) show only in a picture run ([`show_open_states`],
//! `tests/gpu_shot.rs`). The shared kit controls of WP-GP0K add their rows in
//! `gallery/shared.rs`.

mod shared;

use fn8_types::config::{BufferMode, CaptureMode, EncodeProfile};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Global,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    Styled as _, Window, div, px,
};

use crate::icons::IconName;
use crate::kit::{
    self, Button, ButtonKind, ButtonSize, GridHandle, GridSection, Help, IconButton, InfoBar,
    InputLook, KeysList, KindTag, ListTabs, Look, Mark, MarkKind, MenuButton, MenuItem, ScrollArea,
    Segment, Segmented, Select, SizeBadge, Slider, StyleExt as _, Switch, TextInput, Thumb,
    ThumbCache, VirtualGrid, text,
};
use crate::model::{AppModel, Snack, SnackAction, SnackBadge};
use crate::shell::{AppView, Screen, ScreenEntry, ScreenId, modes, screen_root};
use crate::theme::{font, size, theme};

/// The cards of the grid of the gallery: as many as a large library.
pub const GRID_CARDS: usize = 600;

/// The games of the long select (`.list()`): 24 items, so the letter keys and the scroll bar of
/// a list can be tried. The last name is long: the list is as wide as its items.
pub const GAMES: [&str; 24] = [
    "Apex Legends",
    "Battlefield 2042",
    "Call of Duty",
    "Counter-Strike 2",
    "Deadlock",
    "Dota 2",
    "Elden Ring",
    "Escape from Tarkov",
    "Fortnite",
    "Grand Theft Auto V",
    "Hearthstone",
    "League of Legends",
    "Marvel Rivals",
    "Minecraft",
    "Overwatch 2",
    "PUBG: Battlegrounds",
    "Rainbow Six Siege",
    "Rocket League",
    "Rust",
    "Splitgate",
    "Team Fortress 2",
    "The Finals",
    "Valorant",
    "World of Warcraft: The War Within",
];

/// The height of a card of the gallery below its picture: the title line, its padding and the
/// border.
const CARD_EXTRA: f32 = 20.0 + 2.0 * size::SPACE_2 + 2.0 * size::LINE;

/// The entry of the gallery in [`crate::shell::SCREENS`]: the tab `Kit`, only with `--demo`.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<Gallery>(ScreenId::Kit, Some("Kit"), None, "Kit", &[("Tab", "Next")])
        .demo_only();

/// A picture run: the gallery also shows the forced open states.
struct OpenStates;

impl Global for OpenStates {}

/// Show the forced open states of the gallery (an open select, an open help glyph). Only the
/// picture run calls it; the demo never does.
pub fn show_open_states(cx: &mut App) {
    cx.set_global(OpenStates);
}

/// The values of the live controls of the gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveValues {
    /// The switch `Desktop`.
    pub desktop: bool,
    /// The switch with the label `Advanced`.
    pub advanced: bool,
    /// The segmented control `Buffer`.
    pub buffer: BufferMode,
    /// The segmented control `Source`.
    pub source: CaptureMode,
    /// The select `Length` in seconds.
    pub length: u32,
    /// The list select `Game`: the index in [`GAMES`].
    pub game: usize,
    /// The slider `Volume`.
    pub volume: u8,
    /// The small slider `Gain`.
    pub gain: u8,
    /// The list tabs.
    pub list: &'static str,
    /// The segmented control `Profile` with a help glyph after each cell.
    pub profile: EncodeProfile,
    /// The select-look menu `GPU`: `None` is `Auto`.
    pub gpu: Option<&'static str>,
}

impl Default for LiveValues {
    fn default() -> Self {
        Self {
            desktop: false,
            advanced: false,
            buffer: BufferMode::Auto,
            source: CaptureMode::Window,
            length: 30,
            game: 22,
            volume: 40,
            gain: 65,
            list: "clips",
            profile: EncodeProfile::Fluid,
            gpu: None,
        }
    }
}

/// The gallery view.
pub struct Gallery {
    model: Entity<AppModel>,
    focus: FocusHandle,
    values: LiveValues,
    input: Entity<TextInput>,
    filled: Entity<TextInput>,
    /// The 3 other looks of a text input: the title, a bare field over the video, a typed
    /// subtitle line.
    looks: [Entity<TextInput>; 3],
    cache: Entity<ThumbCache>,
    scroll: ScrollHandle,
    grid: GridHandle,
}

impl Screen for Gallery {
    /// The gallery; it opens a sample snackbar.
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        focus: FocusHandle,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let folder = snack(&model, "Folder");
        model.update(cx, |model, cx| {
            let mut snack = Snack::new(Some(IconName::Check), "Copied");
            snack.detail = Some("Valorant 21:30".into());
            snack.tag = Some("New".into());
            snack.badge = Some(SnackBadge {
                text: "18.4/20 MB".into(),
                over: Some(false),
                edited: false,
            });
            snack.action = Some(SnackAction {
                label: "Folder".into(),
                hint: None,
                primary: false,
                title: Some("Show the clip in its folder".into()),
                run: std::rc::Rc::new(folder),
            });
            model.show_snack(snack, cx);
        });
        let input = cx.new(|cx| {
            let mut input = TextInput::new("Search", cx);
            input.set_placeholder("Search");
            input
        });
        let filled = cx.new(|cx| {
            let mut input = TextInput::new("Title", cx);
            input.set_text("Ace on Ascent", cx);
            input
        });
        let look = |aria: &'static str, text: &'static str, look: InputLook| {
            move |cx: &mut Context<TextInput>| {
                let mut input = TextInput::new(aria, cx);
                input.set_text(text, cx);
                input.set_look(look, cx);
                input
            }
        };
        let looks = [
            cx.new(look("Clip title", "Ace on Ascent", InputLook::Title)),
            cx.new(look("Text", "GG", InputLook::Bare(24.0))),
            cx.new(look("Words of line 1", "nice shot", InputLook::Line)),
        ];
        Self {
            cache: ThumbCache::new(kit::THUMB_CACHE_SIZE, &model, cx),
            model,
            focus,
            values: LiveValues::default(),
            input,
            filled,
            looks,
            scroll: ScrollHandle::new(),
            grid: GridHandle::default(),
        }
    }
}

impl Gallery {
    /// The values of the live controls.
    pub fn values(&self) -> &LiveValues {
        &self.values
    }

    /// The text inputs: `Search` and `Title`.
    pub fn inputs(&self) -> (&Entity<TextInput>, &Entity<TextInput>) {
        (&self.input, &self.filled)
    }

    /// The text inputs of the other looks: the title, the bare field, the typed line.
    pub fn input_looks(&self) -> &[Entity<TextInput>; 3] {
        &self.looks
    }

    /// The scroll position of the gallery: it outlives a change of the screen.
    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }
}

/// A callback of a live control: it changes the values of the gallery and draws it again.
fn set<T: 'static>(
    gallery: &Entity<Gallery>,
    change: impl Fn(&mut LiveValues, &T) + 'static,
) -> impl Fn(&T, &mut Window, &mut App) + 'static {
    let gallery = gallery.clone();
    move |value, _, cx| {
        gallery.update(cx, |gallery, cx| {
            change(&mut gallery.values, value);
            cx.notify();
        });
    }
}

/// A callback that shows a snackbar with `name`: a menu item or a button of the gallery.
fn snack(model: &Entity<AppModel>, name: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    let model = model.clone();
    move |_, cx| {
        model.update(cx, |model, cx| {
            model.show_snack(Snack::new(Some(IconName::Check), name), cx);
        });
    }
}

/// A labelled group of the gallery: the live controls, then the state rows.
fn group(
    id: &str,
    name: &str,
    cx: &App,
    live: Vec<AnyElement>,
    states: Vec<AnyElement>,
) -> AnyElement {
    let c = theme(cx).colors;
    let row = |items: Vec<AnyElement>| {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(size::SPACE_3))
            .children(items)
    };
    let caption = |key: &str, word: &str| {
        div()
            .text_color(c.text_secondary)
            .type_style(font::CAPTION_STRONG)
            .child(text(
                SharedString::from(format!("{id}-{key}")),
                word.to_owned(),
            ))
    };
    let has_states = !states.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(size::SPACE_2))
        .pb(px(size::SPACE_4))
        .border_b(px(size::LINE))
        .border_color(c.stroke)
        .child(caption("name", &name.to_uppercase()))
        .child(row(live))
        .children(has_states.then(|| caption("states", "STATES")))
        .children(has_states.then(|| row(states)))
        .into_any_element()
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open_states = cx.has_global::<OpenStates>();
        let this = cx.entity();
        let v = self.values.clone();
        let looks = [Look::Hover, Look::Press, Look::Focus];

        let buttons_live = vec![
            Button::new("b-copy", "Copy")
                .hint("Ctrl+C")
                .on_click({
                    let run = snack(&self.model, "Copy");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            Button::new("b-icon", "Save")
                .icon(IconName::Check)
                .on_click({
                    let run = snack(&self.model, "Save");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            Button::new("b-primary", "Export")
                .kind(ButtonKind::Primary)
                .hint("Ctrl+E")
                .on_click({
                    let run = snack(&self.model, "Export");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            Button::new("b-quiet", "Cancel")
                .kind(ButtonKind::Quiet)
                .on_click({
                    let run = snack(&self.model, "Cancel");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            Button::new("b-large", "Start")
                .size(ButtonSize::Large)
                .kind(ButtonKind::Primary)
                .on_click({
                    let run = snack(&self.model, "Start");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            Button::new("b-small", "Keys")
                .size(ButtonSize::Small)
                .hint("?")
                .on_click({
                    let run = snack(&self.model, "Keys");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
        ];
        let buttons_states: Vec<AnyElement> = looks
            .iter()
            .map(|look| {
                Button::new(SharedString::from(format!("b-{look:?}")), "Copy")
                    .hint("Ctrl+C")
                    .look(*look)
                    .into_any_element()
            })
            .chain([
                Button::new("b-primary-hover", "Export")
                    .kind(ButtonKind::Primary)
                    .look(Look::Hover)
                    .into_any_element(),
                Button::new("b-pressed", "Mute")
                    .pressed(true)
                    .into_any_element(),
                Button::new("b-disabled", "Retry")
                    .disabled(true)
                    .into_any_element(),
            ])
            .collect();
        let icon_live = vec![
            IconButton::new("i-star", IconName::Star, "Favorite")
                .on_click({
                    let run = snack(&self.model, "Favorite");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
            IconButton::new("i-quiet", IconName::Cross, "Close")
                .quiet()
                .on_click({
                    let run = snack(&self.model, "Close");
                    move |_, window, cx| run(window, cx)
                })
                .into_any_element(),
        ];
        let icon_states: Vec<AnyElement> = looks
            .iter()
            .map(|look| {
                IconButton::new(
                    SharedString::from(format!("i-{look:?}")),
                    IconName::Star,
                    "Favorite",
                )
                .look(*look)
                .into_any_element()
            })
            .chain([
                IconButton::new("i-on", IconName::Volume, "Mute")
                    .pressed(true)
                    .into_any_element(),
                IconButton::new("i-disabled", IconName::Bin, "Delete")
                    .disabled(true)
                    .into_any_element(),
            ])
            .collect();
        let icons: Vec<AnyElement> = IconName::ALL
            .iter()
            .map(|icon| kit::Icon::new(*icon, theme(cx).colors.text).into_any_element())
            .collect();
        let helps_live = vec![
            Help::new(
                "h-rest",
                "Desktop",
                "fn8 records the desktop while no game runs.",
            )
            .into_any_element(),
            Help::new(
                "h-center",
                "Pointer",
                "Shows the mouse pointer in the clip.",
            )
            .center()
            .up()
            .into_any_element(),
        ];
        let helps_states: Vec<AnyElement> = open_states
            .then(|| {
                Help::new("h-open", "Source", "Window shows only the game.")
                    .open()
                    .into_any_element()
            })
            .into_iter()
            .collect();
        let switches_live = vec![
            Switch::new("s-desktop", "Desktop", v.desktop)
                .on_change(set(&this, |v, on| v.desktop = *on))
                .into_any_element(),
            Switch::new("s-label", "Advanced", v.advanced)
                .label("Advanced")
                .on_change(set(&this, |v, on| v.advanced = *on))
                .into_any_element(),
        ];
        let switches_states = vec![
            Switch::new("s-focus", "Sound", true)
                .look(Look::Focus)
                .into_any_element(),
            Switch::new("s-disabled", "Balance", true)
                .disabled(true)
                .into_any_element(),
        ];
        let sources = || {
            vec![
                Segment::new(CaptureMode::Window, "Window"),
                Segment::new(CaptureMode::Monitor, "Monitor"),
            ]
        };
        let segmented_live = vec![
            Segmented::new("g-buffer", "Buffer", modes(), Some(v.buffer))
                .on_change(set(&this, |v, mode| v.buffer = *mode))
                .into_any_element(),
            Segmented::new("g-source", "Source", sources(), Some(v.source))
                .on_change(set(&this, |v, mode| v.source = *mode))
                .into_any_element(),
            // A help glyph after each cell: `Profile` of Settings > Clip.
            Segmented::new(
                "g-profile",
                "Profile",
                vec![
                    Segment::new(EncodeProfile::Fluid, "Fluid")
                        .help("AV1 at 60 fps, and long clips get a smaller picture."),
                    Segment::new(EncodeProfile::Sharp, "Sharp")
                        .help("AV1 with the largest picture, and long clips drop to 30 fps."),
                    Segment::new(EncodeProfile::Classic, "Classic")
                        .help("H.264 plays on every phone and PC."),
                ],
                Some(v.profile),
            )
            .on_change(set(&this, |v, profile| v.profile = *profile))
            .into_any_element(),
        ];
        let segmented_states = vec![
            Segmented::new(
                "g-source-focus",
                "Source",
                sources(),
                Some(CaptureMode::Window),
            )
            .look(Look::Focus)
            .into_any_element(),
            Segmented::new("g-none", "Buffer", modes(), None)
                .disabled(true)
                .into_any_element(),
        ];
        let lengths: Vec<(u32, SharedString)> = vec![
            (30, "30 s".into()),
            (60, "1 min".into()),
            (120, "2 min".into()),
        ];
        let games: Vec<(usize, SharedString)> = GAMES
            .iter()
            .enumerate()
            .map(|(index, name)| (index, SharedString::from(*name)))
            .collect();
        let selects_live = vec![
            Select::new("sel-length", "Length", lengths.clone(), v.length)
                .on_change(set(&this, |v, seconds| v.length = *seconds))
                .into_any_element(),
            Select::new("sel-game", "Game", games.clone(), v.game)
                .list()
                .on_change(set(&this, |v, game| v.game = *game))
                .into_any_element(),
        ];
        let mut selects_states = vec![
            Select::new("sel-focus", "Length", lengths.clone(), 60)
                .look(Look::Focus)
                .into_any_element(),
            Select::new("sel-disabled", "Mic device", lengths, 30)
                .disabled(true)
                .into_any_element(),
        ];
        if open_states {
            selects_states.push(
                // The longest item: the list is as wide as its items (a picture of it).
                Select::new("sel-open", "Game", games, GAMES.len() - 1)
                    .list()
                    .open()
                    .into_any_element(),
            );
        }
        let gpu_item = |name: Option<&'static str>, detail: &'static str, h264: bool| {
            let gallery = this.clone();
            let item = MenuItem::new(name.unwrap_or("Auto"), move |_, cx| {
                gallery.update(cx, |gallery, cx| {
                    gallery.values.gpu = name;
                    cx.notify();
                });
            })
            .checked(v.gpu == name)
            .disabled(!h264);
            Some(if name.is_some() {
                item.detail(detail)
            } else {
                item
            })
        };
        let menus = vec![
            MenuButton::new(
                "more",
                "More",
                vec![
                    Some(MenuItem::new("Rename", snack(&self.model, "Rename")).hint("F2")),
                    Some(MenuItem::new("Copy", snack(&self.model, "Copy")).hint("Ctrl+C")),
                    None,
                    Some(MenuItem::new("Delete", snack(&self.model, "Delete")).hint("Del")),
                    Some(MenuItem::new("Folder", |_, _| {}).disabled(true)),
                ],
            )
            .into_any_element(),
            // A menu with the look of a select: Settings > Clip > GPU.
            MenuButton::new(
                "gpu",
                "GPU",
                vec![
                    gpu_item(None, "", true),
                    gpu_item(Some("NVIDIA GeForce RTX 4070"), "AV1 · H.264", true),
                    gpu_item(Some("Intel UHD Graphics 770"), "H.264", true),
                    gpu_item(Some("Microsoft Basic Display Adapter"), "None", false),
                ],
            )
            .select(v.gpu.unwrap_or("Auto"))
            .end()
            .into_any_element(),
        ];
        let sliders_live = vec![
            Slider::new("sl-volume", "Volume", v.volume)
                .on_change(set(&this, |v, value| v.volume = *value))
                .into_any_element(),
            Slider::new("sl-gain", "Gain", v.gain)
                .small()
                .on_change(set(&this, |v, value| v.gain = *value))
                .into_any_element(),
        ];
        let sliders_states = vec![
            Slider::new("sl-focus", "Quality", 80)
                .min(1)
                .look(Look::Focus)
                .into_any_element(),
            Slider::new("sl-disabled", "Volume", 25)
                .disabled(true)
                .into_any_element(),
        ];
        let [title_look, bare_look, line_look] = self.looks.clone();
        let inputs = vec![
            div()
                .id("in-search")
                .debug_selector(|| "in-search".into())
                .w(px(240.0))
                .child(self.input.clone())
                .into_any_element(),
            div()
                .id("in-title")
                .debug_selector(|| "in-title".into())
                .w(px(240.0))
                .child(self.filled.clone())
                .into_any_element(),
            // `.input--title`: the rename of a clip title.
            div()
                .id("in-look-title")
                .debug_selector(|| "in-look-title".into())
                .w(px(240.0))
                .child(title_look)
                .into_any_element(),
            // `.video-text input`: a bare field of 24 px in the color of its parent.
            div()
                .id("in-look-bare")
                .debug_selector(|| "in-look-bare".into())
                .px(px(6.0))
                .py(px(2.0))
                .border(px(size::LINE))
                .border_dashed()
                .border_color(theme(cx).colors.text)
                .text_color(theme(cx).colors.text)
                .child(bare_look)
                .into_any_element(),
            // `.sub-edit`: a typed subtitle line in a row of the caption type.
            div()
                .id("in-look-line")
                .debug_selector(|| "in-look-line".into())
                .w(px(240.0))
                .type_style(font::CAPTION)
                .child(line_look)
                .into_any_element(),
        ];
        let tab_items = || {
            vec![
                ("clips", "Clips".into(), "124".into()),
                ("highlights", "Highlights".into(), "38".into()),
            ]
        };
        let tabs_live = vec![
            div()
                .w(px(size::SIDEBAR_WIDTH))
                .child(
                    ListTabs::new("lists", tab_items(), v.list)
                        .on_select(set(&this, |v, list: &&'static str| v.list = *list)),
                )
                .into_any_element(),
        ];
        let tabs_states = vec![
            div()
                .w(px(size::SIDEBAR_WIDTH))
                .child(ListTabs::new("lists-focus", tab_items(), "clips").look(Look::Focus))
                .into_any_element(),
        ];
        let bars = vec![
            div()
                .w(px(520.0))
                .flex()
                .flex_col()
                .gap(px(size::SPACE_2))
                .child(
                    InfoBar::new("ib-info", MarkKind::Info, "Buffer restarts")
                        .tip("The buffer starts again with the new settings."),
                )
                .child(
                    InfoBar::new("ib-warning", MarkKind::Warning, "F8 clash")
                        .detail("Medal")
                        .tip(
                            "Medal is running and also uses F8, so change the key in one program.",
                        ),
                )
                .child(
                    InfoBar::new("ib-error", MarkKind::Error, "Settings not saved")
                        .detail("C:/Users/Sam/AppData/Roaming/fn8/config.toml")
                        .tip("fn8 cannot write the settings file.")
                        .action(Button::new("ib-retry", "Retry").on_click({
                            let run = snack(&self.model, "Retry");
                            move |_, window, cx| run(window, cx)
                        })),
                )
                .into_any_element(),
        ];
        let badges = vec![
            SizeBadge::new("bd-fits", "18.4/20 MB", Some(false)).into_any_element(),
            SizeBadge::new("bd-over", "23.1/20 MB", Some(true)).into_any_element(),
            SizeBadge::new("bd-edited", "9.8/20 MB", Some(false))
                .edited(true)
                .into_any_element(),
            SizeBadge::new("bd-none", "88.0 MB", None).into_any_element(),
            KindTag::new("tag-new", "New").into_any_element(),
        ];
        let marks: Vec<AnyElement> = [
            MarkKind::Ok,
            MarkKind::Fail,
            MarkKind::Error,
            MarkKind::Warning,
            MarkKind::Info,
            MarkKind::Wait,
            MarkKind::Run,
            MarkKind::Cancelled,
        ]
        .into_iter()
        .map(|kind| Mark::new(SharedString::from(format!("m-{kind:?}")), kind).into_any_element())
        .collect();
        let keys = vec![
            KeysList::new(
                "g-keys",
                vec![
                    ("Tab".into(), "Next".into()),
                    ("Up/Down".into(), "Section".into()),
                    ("Q".into(), "Queue".into()),
                ],
            )
            .into_any_element(),
        ];
        let cache = self.cache.clone();
        let sections = vec![
            GridSection::with_header(4),
            GridSection::with_header(GRID_CARDS - 4),
        ];
        let grid = vec![
            div()
                .w_full()
                .h(px(320.0))
                .flex()
                .child(
                    VirtualGrid::new("grid", sections, cache, move |index, _, cx| {
                        let c = theme(cx).colors;
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .border(px(size::LINE))
                            .border_color(c.stroke)
                            .bg(c.surface)
                            .child(Thumb::new(None))
                            .child(
                                div()
                                    .px(px(10.0))
                                    .py(px(size::SPACE_2))
                                    .type_style(font::BODY_STRONG)
                                    .child(kit::data(
                                        SharedString::from(format!("card-{index}")),
                                        format!("Valorant {index}"),
                                    )),
                            )
                            .into_any_element()
                    })
                    .track(&self.grid)
                    .card_extra(CARD_EXTRA)
                    .header(size::CONTROL_HEIGHT, |section, _, cx| {
                        let c = theme(cx).colors;
                        div()
                            .flex()
                            .items_center()
                            .size_full()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION_STRONG)
                            .child(text(
                                SharedString::from(format!("day-{section}")),
                                if section == 0 { "TODAY" } else { "YESTERDAY" },
                            ))
                            .into_any_element()
                    }),
                )
                .into_any_element(),
        ];
        let none = Vec::new;
        screen_root("Kit", &self.focus).flex().flex_col().child(
            ScrollArea::new("gallery-scroll").track(&self.scroll).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(size::SPACE_4))
                    .p(px(size::SPACE_6))
                    .child(group("buttons", "Button", cx, buttons_live, buttons_states))
                    .child(group(
                        "icon-buttons",
                        "Icon button",
                        cx,
                        icon_live,
                        icon_states,
                    ))
                    .child(group("icons", "Icon", cx, icons, none()))
                    .child(group("help", "Help", cx, helps_live, helps_states))
                    .child(group(
                        "switches",
                        "Switch",
                        cx,
                        switches_live,
                        switches_states,
                    ))
                    .child(group(
                        "segmented",
                        "Segmented",
                        cx,
                        segmented_live,
                        segmented_states,
                    ))
                    .child(group("selects", "Select", cx, selects_live, selects_states))
                    .child(group("menus", "Menu", cx, menus, none()))
                    .child(group("sliders", "Slider", cx, sliders_live, sliders_states))
                    .child(group("inputs", "Text input", cx, inputs, none()))
                    .child(group("tabs", "List tabs", cx, tabs_live, tabs_states))
                    .child(group("bars", "Info bar", cx, bars, none()))
                    .child(group("badges", "Size badge", cx, badges, none()))
                    .child(group("marks", "Mark", cx, marks, none()))
                    .child(group("keys", "Keys list", cx, keys, none()))
                    .children(
                        shared::groups(cx)
                            .into_iter()
                            .map(|(id, name, live, states)| group(id, name, cx, live, states)),
                    )
                    .child(group("grid", "Grid", cx, grid, none())),
            ),
        )
    }
}
