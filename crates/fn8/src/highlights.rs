//! Highlights in the recorder (WP-AC7, `docs/workplan/WP-AC7.md`, `design/v2/spec.md`
//! section 20; Overwatch 2 and the detector of the game that records: WP-AC19): fn8 watches the
//! parts of the picture of the game that records, saves a clip by itself at a kill or a death
//! of the player, replaces a clip that a newer clip covers, holds the list `Highlights` under
//! its cap, and says what it does in `Status.highlights`, the tray and the log.
//!
//! The parts:
//!
//! - [`state`]: the state of the detection (`Status.highlights`) and the work of the thread.
//! - [`worker`]: the detection thread `fn8-highlights` (below normal priority): the samples of
//!   the region tap of the video thread, the detector of the game (`fn8_highlights::GameWatch`)
//!   and the clip rule of `fn8-highlights`, the plans of the automatic clips.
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
use fn8_encode::TapRects;
use fn8_highlights::{GameDetector, is_16_by_9};
use fn8_types::Ticks;

/// The ring of a buffer with `Save highlights` on keeps this much video more than the clip
/// length. A plan arrives up to 3 s after the end of its clip (the detector waits for a sign
/// that it did not confirm yet), and its packets must still be in the ring then.
pub const RING_MARGIN: Ticks = Ticks::from_secs(5);

/// The game of the kill feed of the synthetic video (`--kill-feed`).
pub const KILL_FEED_GAME: &str = "VALORANT";

/// The game of the 2 parts of Overwatch 2 of the synthetic video (`--overwatch`).
pub const OVERWATCH_GAME: &str = "Overwatch";

/// The longest wait of the main loop for the plans of the open groups at a stop or a change
/// of the buffer.
pub const FLUSH_WAIT: Duration = Duration::from_millis(500);

/// The rectangles that the region tap reads in frames of `width` x `height` for `game`: the
/// parts of the picture of its detector ([`GameDetector::parts`]), in their order, or `None`
/// for frames that are not 16:9 (the tap then gives `NoRegion`, and the state is `Lost` with
/// `picture_shape`).
pub fn game_rects(game: &GameDetector, width: u32, height: u32) -> Option<TapRects> {
    if !is_16_by_9(width, height) {
        return None;
    }
    let mut rects = [Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    }; fn8_highlights::MAX_PARTS];
    for (rect, part) in rects.iter_mut().zip(game.parts) {
        let p = part.pixels(width, height);
        *rect = Rect {
            left: p.x,
            top: p.y,
            right: p.x + p.width,
            bottom: p.y + p.height,
        };
    }
    TapRects::new(&rects[..game.parts.len()])
}

/// The log line of the parts that the tap reads for `game` in frames of `width` x `height`,
/// for example `Highlights: fn8 reads 2 parts of the 1920x1080 picture, 4 times each second:
/// 422x198 at (749, 729), 540x49 at (1267, 108).`
pub fn parts_line(game: &GameDetector, width: u32, height: u32) -> String {
    let Some(rects) = game_rects(game, width, height) else {
        return format!(
            "Highlights: the picture is {width}x{height}, not 16:9: fn8 reads no part of it."
        );
    };
    let rects = rects.as_slice();
    let list: Vec<String> = rects
        .iter()
        .map(|r| format!("{}x{} at ({}, {})", r.width(), r.height(), r.left, r.top))
        .collect();
    let rate = Ticks::PER_SECOND / game.interval.0.max(1);
    format!(
        "Highlights: fn8 reads {} {} of the {width}x{height} picture, {rate} times each second: {}.",
        rects.len(),
        if rects.len() == 1 { "part" } else { "parts" },
        list.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use fn8_capture::{OverwatchSign, SyntheticSource};
    use fn8_highlights::synthetic::Canvas;
    use fn8_highlights::synthetic::overwatch::{PartCanvas, death_box, edge, level_line};
    use fn8_highlights::{FeedPicture, KillFeedDetector, OverwatchDetector, detector_for};
    use fn8_types::highlight::HighlightKind;

    use super::*;

    fn valorant() -> &'static GameDetector {
        detector_for(KILL_FEED_GAME).unwrap()
    }

    fn overwatch() -> &'static GameDetector {
        detector_for(OVERWATCH_GAME).unwrap()
    }

    /// The tap reads the region of the research document in 16:9 frames, and nothing in
    /// frames of another shape.
    #[test]
    fn the_tap_reads_the_kill_feed_of_16_by_9_frames_only() {
        let feed_rect = |w, h| game_rects(valorant(), w, h).map(|r| r.as_slice()[0]);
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
        assert_eq!(
            game_rects(valorant(), 1920, 1080).unwrap().as_slice().len(),
            1
        );
        assert_eq!(feed_rect(1440, 1080), None);
        assert_eq!(feed_rect(1920, 1200), None);
        assert_eq!(feed_rect(0, 0), None);
    }

    /// WP-AC19, part C: the tap reads the 2 parts of Overwatch 2 with the yes of the owner in
    /// 16:9 frames (nothing else), and the log line names each rectangle and the rate.
    #[test]
    fn the_tap_reads_the_2_parts_of_overwatch() {
        let rects = |w, h| {
            game_rects(overwatch(), w, h).map(|r| {
                r.as_slice()
                    .iter()
                    .map(|r| (r.width(), r.height(), r.left, r.top))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            rects(1920, 1080).unwrap(),
            [(422, 198, 749, 729), (540, 49, 1267, 108)]
        );
        assert_eq!(
            rects(2560, 1440).unwrap(),
            [(564, 264, 998, 972), (719, 65, 1690, 144)]
        );
        assert_eq!(rects(1920, 1200), None);
        assert_eq!(
            parts_line(overwatch(), 1920, 1080),
            "Highlights: fn8 reads 2 parts of the 1920x1080 picture, 4 times each second: 422x198 at (749, 729), 540x49 at (1267, 108)."
        );
        assert_eq!(
            parts_line(valorant(), 2560, 1440),
            "Highlights: fn8 reads 1 part of the 2560x1440 picture, 2 times each second: 819x504 at (1740, 100)."
        );
        assert_eq!(
            parts_line(overwatch(), 1920, 1200),
            "Highlights: the picture is 1920x1200, not 16:9: fn8 reads no part of it."
        );
    }

    /// The pixels that the tap reads from a frame drawn with `fills` at `width` x `height`:
    /// the fills drawn on the CPU the way `ClearView` draws them, cut to each rectangle of the
    /// parts of `game` (BGRA, alpha 255).
    fn tap_pictures(
        game: &GameDetector,
        width: u32,
        height: u32,
        fills: &[([i32; 4], [u8; 3])],
    ) -> Vec<(Vec<u8>, u32, u32)> {
        let rects = game_rects(game, width, height).unwrap();
        rects
            .as_slice()
            .iter()
            .map(|rect| {
                let (w, h) = (rect.width(), rect.height());
                let mut bgra = vec![255u8; (w * h * 4) as usize];
                for &([left, top, right, bottom], [r, g, b]) in fills {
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
            })
            .collect()
    }

    /// The pixels that the tap reads from frame `frame` of the kill feed of the synthetic
    /// video at `width` x `height`.
    fn tap_picture(width: u32, height: u32, frame: u64) -> (Vec<u8>, u32, u32) {
        let mut fills = Vec::new();
        SyntheticSource::kill_feed_fills(width, height, frame, &mut fills);
        tap_pictures(valorant(), width, height, &fills).remove(0)
    }

    /// The pictures of the 2 parts that the tap reads from frame `frame` of the synthetic
    /// video of Overwatch 2 at `width` x `height`.
    fn overwatch_pictures(width: u32, height: u32, frame: u64) -> Vec<(Vec<u8>, u32, u32)> {
        let mut fills = Vec::new();
        SyntheticSource::overwatch_fills(width, height, frame, &mut fills);
        tap_pictures(overwatch(), width, height, &fills)
    }

    /// WP-AC19, test 15: the 2 parts of the synthetic video of Overwatch 2 are the drawings of
    /// `fn8_highlights::synthetic::overwatch`, pixel for pixel, at 1080p and 1440p, at the
    /// first frame of each sign of the script and at a frame with no sign.
    #[test]
    fn the_parts_of_the_synthetic_video_are_the_drawings_of_the_detector() {
        for (width, height) in [(1920, 1080), (2560, 1440)] {
            let mut frames: Vec<u64> = SyntheticSource::OVERWATCH_SCRIPT
                .iter()
                .map(|&(from, _, _)| from)
                .collect();
            frames.push(0);
            for frame in frames {
                let pictures = overwatch_pictures(width, height, frame);
                let (nw, nh) = (pictures[0].1, pictures[0].2);
                let (bw, bh) = (pictures[1].1, pictures[1].2);
                let mut notice = PartCanvas::notice(nw, nh);
                let mut band = PartCanvas::band(bw, bh);
                for &(from, to, sign) in SyntheticSource::OVERWATCH_SCRIPT {
                    if (from..to).contains(&frame) {
                        match sign {
                            OverwatchSign::Line(level) => notice.draw(&level_line(level)),
                            OverwatchSign::DeathBox => notice.draw(&death_box()),
                            OverwatchSign::View => band.draw(&edge()),
                        }
                    }
                }
                assert!(
                    pictures[0].0 == notice.bgra(),
                    "{width}x{height}: the notice part of frame {frame}"
                );
                assert!(
                    pictures[1].0 == band.bgra(),
                    "{width}x{height}: the band part of frame {frame}"
                );
            }
        }
    }

    /// WP-AC19, test 15: the detector finds the script of the synthetic video of Overwatch 2 at
    /// its times, in 2 periods sampled 4 times each second at 1080p and 1440p: 3 kills of the
    /// line (2 at its first sample, 1 at the first sample of level 3), 1 death, and 1 line in
    /// the view that the rule stops.
    #[test]
    fn the_detector_finds_the_signs_of_the_overwatch_script_at_their_times() {
        let fps = u64::from(SyntheticSource::KILL_FEED_FPS);
        let period = SyntheticSource::OVERWATCH_PERIOD;
        let seconds = |frame: u64| Ticks(frame as i64 * Ticks::PER_SECOND / fps as i64);
        for (width, height) in [(1920, 1080), (2560, 1440)] {
            let mut detector = OverwatchDetector::default();
            let mut found = Vec::new();
            let mut stopped = Vec::new();
            for frame in (0..2 * period).step_by((fps / 4) as usize) {
                let pictures = overwatch_pictures(width, height, frame);
                let at = seconds(frame);
                let picture = |part: usize| FeedPicture {
                    bgra: &pictures[part].0,
                    width: pictures[part].1,
                    height: pictures[part].2,
                    stride: pictures[part].1 as usize * 4,
                    at,
                };
                let out = detector.sample(&picture(0), &picture(1)).unwrap();
                found.extend(out.iter().map(|h| (h.kind, h.at)));
                stopped.extend(detector.stopped().iter().map(|s| (s.kind, s.level)));
            }
            let mut want = Vec::new();
            for p in 0..2 {
                let base = p * period;
                want.push((HighlightKind::Kill, seconds(base + 420)));
                want.push((HighlightKind::Kill, seconds(base + 420)));
                want.push((HighlightKind::Kill, seconds(base + 510)));
                want.push((HighlightKind::Death, seconds(base + 840)));
            }
            assert_eq!(found, want, "{width}x{height}");
            assert_eq!(
                stopped,
                [(fn8_highlights::StopKind::MultiKillInView, 2); 2],
                "{width}x{height}"
            );
        }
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
