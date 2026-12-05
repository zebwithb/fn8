//! Clip thumbnails: one decoded frame per clip, kept in memory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cpui::{Bitmap, Waker};

use crate::media;

/// Thumbnail size in pixels: a 240 px card at a display scale of 1.5.
pub const THUMB_SIZE: (u32, u32) = (384, 216);

/// Seconds into the clip of the frame that a thumbnail shows.
const THUMB_AT: f64 = 1.0;

/// Thumbnails by clip path.
#[derive(Clone, Default)]
pub struct Thumbs {
    map: Arc<Mutex<HashMap<PathBuf, Bitmap>>>,
}

impl Thumbs {
    /// The thumbnail of `path`, once decoded.
    pub fn get(&self, path: &Path) -> Option<Bitmap> {
        self.lock().get(path).cloned()
    }

    /// Stores the thumbnail of `path`.
    pub fn insert(&self, path: PathBuf, bitmap: Bitmap) {
        self.lock().insert(path, bitmap);
    }

    /// Bytes of pixels held.
    pub fn bytes(&self) -> usize {
        self.lock()
            .values()
            .map(|b| {
                let (w, h) = b.size();
                w as usize * h as usize * 4
            })
            .sum()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Bitmap>> {
        self.map.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Decodes the thumbnails of `paths` on one background thread, newest first, and wakes
    /// the window after each one.
    pub fn load(&self, paths: Vec<PathBuf>, waker: Waker) {
        let this = self.clone();
        std::thread::spawn(move || {
            for path in paths {
                if let Some(bitmap) = decode(&path) {
                    this.insert(path, bitmap);
                    waker.wake();
                }
            }
        });
    }

    /// Decodes the thumbnails of `paths` on this thread.
    pub fn load_now(&self, paths: &[PathBuf]) {
        for path in paths {
            if let Some(bitmap) = decode(path) {
                self.insert(path.clone(), bitmap);
            }
        }
    }
}

fn decode(path: &Path) -> Option<Bitmap> {
    match media::thumbnail(path, THUMB_AT, THUMB_SIZE.0, THUMB_SIZE.1) {
        Ok(image) => Bitmap::from_rgba(image.width(), image.height(), image.pixels().to_vec()),
        Err(e) => {
            eprintln!("fn8-native: no thumbnail for {}: {e}", path.display());
            None
        }
    }
}
