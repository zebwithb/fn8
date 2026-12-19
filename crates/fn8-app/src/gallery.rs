//! The gallery of the kit: each control in each state, for the pictures, the checks of the look
//! and the owner's first look. It is the screen `Kit` of `fn8-app.exe --demo` only.

use fn8_types::config::{BufferMode, CaptureMode};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};

use crate::icons::IconName;
use crate::kit::{
    self, Button, ButtonKind, ButtonSize, GridSection, Help, IconButton, InfoBar, KeysList,
    KindTag, ListTabs, Look, Mark, MarkKind, MenuButton, MenuItem, ScrollArea, Segment, Segmented,
    Select, SizeBadge, Slider, StyleExt as _, Switch, TextInput, Thumb, ThumbCache, VirtualGrid,
    text,
};
use crate::model::{AppModel, Snack, SnackAction, SnackBadge};
use crate::shell::{AppView, Screen, ScreenEntry, ScreenId, modes};
use crate::theme::{font, size, theme};

/// The cards of the grid of the gallery: as many as a large library.
pub const GRID_CARDS: usize = 600;

/// The height of a card of the gallery below its picture: the title line, its padding and the
/// border.
const CARD_EXTRA: f32 = 20.0 + 2.0 * size::SPACE_2 + 2.0 * size::LINE;

/// The entry of the gallery in [`crate::shell::SCREENS`]: the tab `Kit`, only with `--demo`.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<Gallery>(ScreenId::Kit, Some("Kit"), None, "Kit", &[("Tab", "Next")])
        .demo_only();

/// The gallery view.
pub struct Gallery {
    input: Entity<TextInput>,
    filled: Entity<TextInput>,
    cache: Entity<ThumbCache>,
}

impl Screen for Gallery {
    /// The gallery; it opens a sample snackbar.
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
                run: std::rc::Rc::new(|_, _| {}),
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
        Self {
            input,
            filled,
            cache: ThumbCache::new(kit::THUMB_CACHE_SIZE, &model, cx),
        }
    }
}

/// A labelled group of the gallery.
fn group(id: &str, name: &str, cx: &gpui::App, items: Vec<AnyElement>) -> AnyElement {
    let c = theme(cx).colors;
    div()
        .flex()
        .flex_col()
        .gap(px(size::SPACE_2))
        .pb(px(size::SPACE_4))
        .border_b(px(size::LINE))
        .border_color(c.stroke)
        .child(
            div()
                .text_color(c.text_secondary)
                .type_style(font::CAPTION_STRONG)
                .child(text(
                    SharedString::from(format!("{id}-name")),
                    name.to_uppercase(),
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(size::SPACE_3))
                .children(items),
        )
        .into_any_element()
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let looks = [Look::Rest, Look::Hover, Look::Press, Look::Focus];
        let buttons: Vec<AnyElement> = looks
            .iter()
            .map(|look| {
                Button::new(SharedString::from(format!("b-{look:?}")), "Copy")
                    .hint("Ctrl+C")
                    .look(*look)
                    .into_any_element()
            })
            .chain([
                Button::new("b-icon", "Save")
                    .icon(IconName::Check)
                    .into_any_element(),
                Button::new("b-primary", "Export")
                    .kind(ButtonKind::Primary)
                    .hint("Ctrl+E")
                    .into_any_element(),
                Button::new("b-primary-hover", "Export")
                    .kind(ButtonKind::Primary)
                    .look(Look::Hover)
                    .into_any_element(),
                Button::new("b-quiet", "Cancel")
                    .kind(ButtonKind::Quiet)
                    .into_any_element(),
                Button::new("b-pressed", "Mute")
                    .pressed(true)
                    .into_any_element(),
                Button::new("b-disabled", "Retry")
                    .disabled(true)
                    .into_any_element(),
                Button::new("b-large", "Start")
                    .size(ButtonSize::Large)
                    .kind(ButtonKind::Primary)
                    .into_any_element(),
                Button::new("b-small", "Keys")
                    .size(ButtonSize::Small)
                    .hint("?")
                    .into_any_element(),
            ])
            .collect();
        let icon_buttons: Vec<AnyElement> = looks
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
                IconButton::new("i-quiet", IconName::Cross, "Close")
                    .quiet()
                    .into_any_element(),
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
        let switches = vec![
            Switch::new("s-off", "Desktop", false).into_any_element(),
            Switch::new("s-on", "Pointer", true).into_any_element(),
            Switch::new("s-focus", "Sound", true)
                .look(Look::Focus)
                .into_any_element(),
            Switch::new("s-label", "Advanced", false)
                .label("Advanced")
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
        let segmented = vec![
            Segmented::new("g-buffer", "Buffer", modes(), Some(BufferMode::Auto))
                .into_any_element(),
            Segmented::new("g-source", "Source", sources(), Some(CaptureMode::Window))
                .look(Look::Focus)
                .into_any_element(),
            Segmented::new("g-none", "Buffer", modes(), None)
                .disabled(true)
                .into_any_element(),
            Segmented::new(
                "g-disabled",
                "Source",
                sources(),
                Some(CaptureMode::Monitor),
            )
            .disabled(true)
            .into_any_element(),
        ];
        let lengths: Vec<(u32, SharedString)> = vec![
            (30, "30 s".into()),
            (60, "1 min".into()),
            (120, "2 min".into()),
        ];
        let selects = vec![
            Select::new("sel-rest", "Length", lengths.clone(), 30).into_any_element(),
            Select::new("sel-focus", "Length", lengths.clone(), 60)
                .look(Look::Focus)
                .into_any_element(),
            Select::new("sel-open", "Length", lengths.clone(), 120)
                .open()
                .into_any_element(),
            Select::new("sel-disabled", "Mic device", lengths, 30)
                .disabled(true)
                .into_any_element(),
        ];
        let menus = vec![
            MenuButton::new(
                "more",
                "More",
                vec![
                    Some(MenuItem::new("Rename", |_, _| {}).hint("F2")),
                    Some(MenuItem::new("Copy", |_, _| {}).hint("Ctrl+C")),
                    None,
                    Some(MenuItem::new("Delete", |_, _| {}).hint("Del")),
                    Some(MenuItem::new("Folder", |_, _| {}).disabled(true)),
                ],
            )
            .into_any_element(),
        ];
        let sliders = vec![
            Slider::new("sl-rest", "Volume", 40).into_any_element(),
            Slider::new("sl-focus", "Quality", 80)
                .min(1)
                .look(Look::Focus)
                .into_any_element(),
            Slider::new("sl-small", "Gain", 65)
                .small()
                .into_any_element(),
            Slider::new("sl-disabled", "Volume", 25)
                .disabled(true)
                .into_any_element(),
        ];
        let inputs = vec![
            div()
                .w(px(240.0))
                .child(self.input.clone())
                .into_any_element(),
            div()
                .w(px(240.0))
                .child(self.filled.clone())
                .into_any_element(),
        ];
        let helps = vec![
            Help::new(
                "h-rest",
                "Desktop",
                "fn8 records the desktop while no game runs.",
            )
            .into_any_element(),
            Help::new("h-open", "Source", "Window shows only the game.")
                .open()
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
        let tabs = vec![
            div()
                .w(px(size::SIDEBAR_WIDTH))
                .child(
                    ListTabs::new(
                        "lists",
                        vec![
                            ("clips", "Clips".into(), "124".into()),
                            ("highlights", "Highlights".into(), "38".into()),
                        ],
                        "clips",
                    )
                    .look(Look::Focus),
                )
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
                        .action(Button::new("ib-retry", "Retry")),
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
        div().id("gallery").size_full().flex().flex_col().child(
            ScrollArea::new("gallery-scroll").child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(size::SPACE_4))
                    .p(px(size::SPACE_6))
                    .child(group("buttons", "Button", cx, buttons))
                    .child(group("icon-buttons", "Icon button", cx, icon_buttons))
                    .child(group("icons", "Icon", cx, icons))
                    .child(group("help", "Help", cx, helps))
                    .child(group("switches", "Switch", cx, switches))
                    .child(group("segmented", "Segmented", cx, segmented))
                    .child(group("selects", "Select", cx, selects))
                    .child(group("menus", "Menu", cx, menus))
                    .child(group("sliders", "Slider", cx, sliders))
                    .child(group("inputs", "Text input", cx, inputs))
                    .child(group("tabs", "List tabs", cx, tabs))
                    .child(group("bars", "Info bar", cx, bars))
                    .child(group("badges", "Size badge", cx, badges))
                    .child(group("marks", "Mark", cx, marks))
                    .child(group("keys", "Keys list", cx, keys))
                    .child(group("grid", "Grid", cx, grid)),
            ),
        )
    }
}
