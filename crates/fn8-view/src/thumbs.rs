//! Clip card thumbnails that arrive as `thumb_ready` events (WP-U14, `ui/src/lib/thumbs.ts`).
//!
//! A list answer can be older than an event: the library asks for its lists after a save,
//! `fn8-ui` makes the picture of the new clip, and the event arrives before the answer.
//! [`ReadyThumbs`] keeps the picture of each event until a list answer includes one for its clip.

use std::collections::HashMap;
use std::path::PathBuf;

use fn8_ui::LibraryClip;

/// Tracks thumbnail paths received from `UiEvent::ThumbReady` until a clip list refresh contains
/// a thumbnail for that clip.
#[derive(Clone, Debug, Default)]
pub struct ReadyThumbs {
    ready: HashMap<PathBuf, PathBuf>,
}

impl ReadyThumbs {
    /// Create an empty thumbnail cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a `thumb_ready` event: the clip at `path` now has thumbnail `thumb`.
    pub fn add(&mut self, path: PathBuf, thumb: PathBuf) {
        self.ready.insert(path, thumb);
    }

    /// Fill missing `thumb` fields across the list answers of one refresh.
    ///
    /// A clip without a `thumb` gets the thumbnail of another answer in the same refresh if
    /// present, otherwise the thumbnail of its `thumb_ready` event. Once any answer contains a
    /// thumbnail for a clip, its cached event entry is cleared so future backend answers win.
    pub fn fill(&mut self, lists: &mut [&mut [LibraryClip]]) {
        let mut answered: HashMap<PathBuf, PathBuf> = HashMap::new();
        for list in lists.iter() {
            for clip in list.iter() {
                if let Some(thumb) = &clip.thumb {
                    answered.insert(clip.meta.path.clone(), thumb.clone());
                }
            }
        }
        for list in lists.iter_mut() {
            for clip in list.iter_mut() {
                if clip.thumb.is_some() {
                    continue;
                }
                if let Some(thumb) = answered
                    .get(&clip.meta.path)
                    .or_else(|| self.ready.get(&clip.meta.path))
                {
                    clip.thumb = Some(thumb.clone());
                }
            }
        }
        for path in answered.keys() {
            self.ready.remove(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::clip::ClipMeta;

    use super::*;

    fn sample_clip(path: &str) -> LibraryClip {
        LibraryClip::from(ClipMeta {
            path: PathBuf::from(path),
            game: "Valorant".into(),
            created_unix_ms: 1_796_417_052_000,
            duration_ms: 30_000,
            bytes: 18_420_000,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        })
    }

    #[test]
    fn a_list_answer_that_is_older_than_the_event_gets_the_picture_of_the_event() {
        let first = sample_clip(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4");
        let second = sample_clip(r"C:\Users\Sam\Videos\fn8\Valorant\b.mp4");
        let mut ready = ReadyThumbs::new();
        ready.add(first.meta.path.clone(), PathBuf::from("a.jpg"));
        let mut found = vec![first.clone(), second];
        let mut everything = vec![first];
        ready.fill(&mut [&mut found, &mut everything]);
        assert_eq!(found[0].thumb, Some(PathBuf::from("a.jpg")));
        assert_eq!(found[1].thumb, None);
        assert_eq!(everything[0].thumb, Some(PathBuf::from("a.jpg")));
    }

    #[test]
    fn the_picture_of_a_list_answer_wins_also_for_the_other_answer_of_the_same_refresh() {
        let first = sample_clip(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4");
        let mut ready = ReadyThumbs::new();
        ready.add(first.meta.path.clone(), PathBuf::from("old.jpg"));
        let mut with_new = first.clone();
        with_new.thumb = Some(PathBuf::from("new.jpg"));
        let mut found = vec![first];
        let mut everything = vec![with_new];
        ready.fill(&mut [&mut found, &mut everything]);
        assert_eq!(found[0].thumb, Some(PathBuf::from("new.jpg")));
        assert_eq!(everything[0].thumb, Some(PathBuf::from("new.jpg")));
    }

    #[test]
    fn after_a_list_answer_with_a_picture_the_event_is_done() {
        let first = sample_clip(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4");
        let mut ready = ReadyThumbs::new();
        ready.add(first.meta.path.clone(), PathBuf::from("old.jpg"));
        let mut with_old = first.clone();
        with_old.thumb = Some(PathBuf::from("old.jpg"));
        let mut initial = vec![with_old];
        ready.fill(&mut [&mut initial]);

        // The file of the clip changed (an edited version): fn8-ui has no picture of it yet.
        let mut later = vec![first];
        ready.fill(&mut [&mut later]);
        assert_eq!(later[0].thumb, None);
    }
}
