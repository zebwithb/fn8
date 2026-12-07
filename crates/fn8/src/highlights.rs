//! Highlights in the recorder (WP-AC7, `docs/workplan/WP-AC7.md`, `design/v2/spec.md`
//! section 20): fn8 watches the kill feed of the game that records, saves a clip by itself at
//! a kill or a death of the player, replaces a clip that a newer clip covers, holds the list
//! `Highlights` under its cap, and says what it does in `Status.highlights`, the tray and the
//! log.
//!
//! The parts:
//!
//! - [`state`]: the state of the detection (`Status.highlights`) and the work of the thread.
//! - [`worker`]: the detection thread `fn8-highlights` (below normal priority): the samples of
//!   the region tap of the video thread, the detector and the clip rule of `fn8-highlights`,
//!   the plans of the automatic clips.
//! - [`auto`]: the automatic save on the save thread (background mode for the CPU and the
//!   disk). F8 comes first: [`crate::saver`].
//! - [`list`]: the replace and the cap after each automatic save, and the label of an F8
//!   clip, on the thread `fn8-highlights-list`.

pub mod auto;
pub mod list;
pub mod state;
pub mod worker;

use std::time::Duration;

use fn8_capture::Rect;
use fn8_highlights::{FEED_REGION, is_16_by_9};
use fn8_types::Ticks;

/// The ring of a buffer with `Save highlights` on keeps this much video more than the clip
/// length. A plan arrives up to 3 s after the end of its clip (the detector waits for a row
/// that it did not confirm yet), and its packets must still be in the ring then.
pub const RING_MARGIN: Ticks = Ticks::from_secs(5);

/// The game of the kill feed of the synthetic video (`--kill-feed`).
pub const KILL_FEED_GAME: &str = "VALORANT";

/// The longest wait of the main loop for the plans of the open groups at a stop or a change
/// of the buffer.
pub const FLUSH_WAIT: Duration = Duration::from_millis(500);

/// The rectangle that the region tap reads in frames of `width` x `height`: the kill feed
/// region of a 16:9 frame (`fn8_highlights::FEED_REGION`), or `None` for frames that are not
/// 16:9 (the tap then gives `NoRegion`, and the state is `Lost` with `picture_shape`).
pub fn feed_rect(width: u32, height: u32) -> Option<Rect> {
    if !is_16_by_9(width, height) {
        return None;
    }
    let region = FEED_REGION.pixels(width, height);
    Some(Rect {
        left: region.x,
        top: region.y,
        right: region.x + region.width,
        bottom: region.y + region.height,
    })
}

#[cfg(test)]
mod tests {
    use fn8_capture::SyntheticSource;
    use fn8_highlights::synthetic::Canvas;
    use fn8_highlights::{FeedPicture, KillFeedDetector};
    use fn8_types::highlight::HighlightKind;

    use super::*;

    /// The tap reads the region of the research document in 16:9 frames, and nothing in
    /// frames of another shape.
    #[test]
    fn the_tap_reads_the_kill_feed_of_16_by_9_frames_only() {
        let rect = feed_rect(2560, 1440).unwrap();
        assert_eq!(
            (rect.left, rect.top, rect.width(), rect.height()),
            (1740, 100, 819, 504)
        );
        let rect = feed_rect(1920, 1080).unwrap();
        assert_eq!(
            (rect.left, rect.top, rect.width(), rect.height()),
            (1305, 75, 614, 378)
        );
        assert!(rect.right <= 1920 && rect.bottom <= 1080);
        assert_eq!(feed_rect(1440, 1080), None);
        assert_eq!(feed_rect(1920, 1200), None);
        assert_eq!(feed_rect(0, 0), None);
    }

    /// The pixels that the tap reads from frame `frame` of the kill feed of the synthetic
    /// video at `width` x `height`: the fills of the source, drawn on the CPU the way
    /// `ClearView` draws them, cut to the rectangle of [`feed_rect`] (BGRA, alpha 255).
    fn tap_picture(width: u32, height: u32, frame: u64) -> (Vec<u8>, u32, u32) {
        let rect = feed_rect(width, height).unwrap();
        let (w, h) = (rect.width(), rect.height());
        let mut bgra = vec![255u8; (w * h * 4) as usize];
        let mut fills = Vec::new();
        SyntheticSource::kill_feed_fills(width, height, frame, &mut fills);
        for ([left, top, right, bottom], [r, g, b]) in fills {
            let x0 = (left - rect.left as i32).clamp(0, w as i32) as usize;
            let x1 = (right - rect.left as i32).clamp(0, w as i32) as usize;
            let y0 = (top - rect.top as i32).clamp(0, h as i32) as usize;
            let y1 = (bottom - rect.top as i32).clamp(0, h as i32) as usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let at = (y * w as usize + x) * 4;
                    bgra[at..at + 3].copy_from_slice(&[b, g, r]);
                }
            }
        }
        (bgra, w, h)
    }

    /// The first frame of the period at which row `index` of the script shows.
    fn row_frame(index: usize) -> u64 {
        SyntheticSource::KILL_FEED_SCRIPT[index].0
    }

    /// WP-AC7, part 8.1: the kill feed of the synthetic video has the rows of
    /// `fn8_highlights::synthetic::Canvas`, pixel for pixel, in the rectangle that the tap
    /// reads, at 1080p and 1440p.
    #[test]
    fn the_kill_feed_of_the_synthetic_video_is_the_canvas_of_the_detector() {
        for (width, height) in [(1920, 1080), (2560, 1440)] {
            for (index, &(_, _, slot, kind)) in SyntheticSource::KILL_FEED_SCRIPT.iter().enumerate()
            {
                let (bgra, w, h) = tap_picture(width, height, row_frame(index));
                let mut canvas = Canvas::new(w, h);
                // The rows that show at this frame, in the order of the script.
                for &(from, to, slot_k, kind_k) in SyntheticSource::KILL_FEED_SCRIPT {
                    if (from..to).contains(&row_frame(index)) {
                        match kind_k {
                            Some(HighlightKind::Death) => canvas.death_row(slot_k),
                            Some(_) => canvas.kill_row(slot_k),
                            None => canvas.other_row(slot_k),
                        }
                    }
                }
                assert!(
                    bgra == canvas.bgra(),
                    "{width}x{height}, row {index} ({kind:?} at row place {slot})"
                );
            }
            // A frame with no row: the flat background, no black bar at the right edge.
            let (bgra, w, h) = tap_picture(width, height, 0);
            assert!(bgra == Canvas::new(w, h).bgra());
        }
    }

    /// WP-AC7, part 8.1: the detector finds the own rows of the script and no other row, each
    /// at the time of its first frame, in 2 periods sampled 2 times each second. The black bar
    /// test does not fire.
    #[test]
    fn the_detector_finds_the_rows_of_the_script_at_their_times() {
        let fps = u64::from(SyntheticSource::KILL_FEED_FPS);
        let period = SyntheticSource::KILL_FEED_PERIOD;
        let mut detector = KillFeedDetector::default();
        let mut found = Vec::new();
        let step = fps / 2;
        for frame in (0..2 * period).step_by(step as usize) {
            let (bgra, w, h) = tap_picture(1920, 1080, frame);
            let at = Ticks(frame as i64 * Ticks::PER_SECOND / fps as i64);
            let picture = FeedPicture {
                bgra: &bgra,
                width: w,
                height: h,
                stride: w as usize * 4,
                at,
            };
            found.extend(detector.sample(&picture).unwrap());
            assert!(!detector.no_detection(), "black bars at frame {frame}");
        }
        let want: Vec<(HighlightKind, Ticks)> = (0..2)
            .flat_map(|p| {
                SyntheticSource::KILL_FEED_SCRIPT
                    .iter()
                    .filter_map(move |&(from, _, _, kind)| {
                        let frame = from + p * period;
                        kind.map(|k| (k, Ticks(frame as i64 * Ticks::PER_SECOND / fps as i64)))
                    })
            })
            .collect();
        let got: Vec<(HighlightKind, Ticks)> = found.iter().map(|h| (h.kind, h.at)).collect();
        assert_eq!(got, want);
        // 2 own kills 9 s apart in each period.
        let kills: Vec<Ticks> = want
            .iter()
            .filter(|(k, _)| *k == HighlightKind::Kill)
            .map(|(_, at)| *at)
            .collect();
        assert_eq!(kills[1] - kills[0], Ticks::from_secs(9));
    }
}
