//! The editor of 1 clip (`Editor.svelte`, `design/v2/spec.md` sections 5, 18 and 24). The
//! screen holds the clip ([`EditorClip`]) and its parts, each a view in its own file: the
//! player and the timeline ([`timeline`], WP-GP6), the export panel ([`panel`], WP-GP7), the
//! save of a version ([`save`], WP-GP7), the subtitles ([`subtitles`], WP-GP8) and the speakers
//! ([`speakers`], WP-GP8). The layout of this file belongs to WP-GP6; a part package fills only
//! its own files.

pub mod panel;
pub mod save;
pub mod speakers;
pub mod subtitles;
pub mod timeline;

use std::path::PathBuf;

use fn8_view::editor_keys::EDITOR_KEYS;
use gpui::{
    AnyView, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};

use crate::model::AppModel;
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId};

/// The entry of the editor in [`crate::shell::SCREENS`]: no tab.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<EditorView>(ScreenId::Editor, None, None, "Editor", &EDITOR_KEYS);

/// The clip of the editor: each part observes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorClip {
    /// The path of the open clip (`None` before the first route).
    pub path: Option<PathBuf>,
}

/// A part of the editor: a view with its own state, built once with the screen.
pub trait EditorPart: gpui::Render + Sized {
    /// The view of the part.
    fn new(
        model: Entity<AppModel>,
        clip: Entity<EditorClip>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;
}

fn part<V: EditorPart>(
    model: &Entity<AppModel>,
    clip: &Entity<EditorClip>,
    window: &mut Window,
    cx: &mut Context<EditorView>,
) -> AnyView {
    let (model, clip) = (model.clone(), clip.clone());
    cx.new(|cx| V::new(model, clip, window, cx)).into()
}

/// The editor screen.
pub struct EditorView {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    clip: Entity<EditorClip>,
    parts: Vec<AnyView>,
}

impl Screen for EditorView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let clip = cx.new(|_| EditorClip::default());
        let parts = vec![
            part::<timeline::TimelinePart>(&model, &clip, window, cx),
            part::<panel::PanelPart>(&model, &clip, window, cx),
            part::<save::SavePart>(&model, &clip, window, cx),
            part::<subtitles::SubtitlesPart>(&model, &clip, window, cx),
            part::<speakers::SpeakersPart>(&model, &clip, window, cx),
        ];
        Self {
            _model: model,
            _app: app,
            clip,
            parts,
        }
    }

    fn open(&mut self, route: &Route, _window: &mut Window, cx: &mut Context<Self>) {
        if let Route::Editor { path } = route {
            let clip = EditorClip {
                path: Some(path.clone()),
            };
            self.clip.update(cx, |current, cx| {
                if *current != clip {
                    *current = clip;
                    cx.notify();
                }
            });
        }
    }
}

impl Render for EditorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("editor")
            .size_full()
            .flex()
            .flex_col()
            .child(super::slot_title("editor", "Editor", cx))
            .children(self.parts.iter().cloned())
    }
}
