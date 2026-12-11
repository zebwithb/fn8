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

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use fn8_capture::Rect;
use fn8_encode::TapRects;
use fn8_highlights::{GameDetector, Place, PlaceStatus};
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
/// rectangles of its place ([`GameDetector::place`]: the parts of its detector, in their order,
/// then the 2 strips of the bar test above and below for a frame that is not 16:9), or `None`
/// for a frame of a shape that the game has no place for (the tap then gives `NoRegion`, and
/// the state is `Lost` with `picture_shape`).
pub fn game_rects(game: &GameDetector, width: u32, height: u32) -> Option<TapRects> {
    let place = game.place(width, height)?;
    let mut rects = [Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    }; fn8_highlights::MAX_PARTS];
    for (rect, p) in rects.iter_mut().zip(place.rects()) {
        *rect = Rect {
            left: p.x,
            top: p.y,
            right: p.x + p.width,
            bottom: p.y + p.height,
        };
    }
    TapRects::new(&rects[..place.rects().len()])
}

/// The content size of the frames of the last call of the region function of the tap
/// ([`game_rects`]), for the detection thread: it gives the place of the pictures that the tap
/// copies after that call. The video thread writes it, the detection thread reads it.
#[derive(Debug, Default)]
pub struct FrameSize(AtomicU64);

impl FrameSize {
    /// The frames are `width` x `height`.
    pub fn set(&self, width: u32, height: u32) {
        self.0.store(
            (u64::from(width) << 32) | u64::from(height),
            Ordering::Release,
        );
    }

    /// The size of [`FrameSize::set`], or `None` before the first call (or for a size of 0).
    pub fn get(&self) -> Option<(u32, u32)> {
        let value = self.0.load(Ordering::Acquire);
        let (width, height) = ((value >> 32) as u32, value as u32);
        (width > 0 && height > 0).then_some((width, height))
    }
}

/// The log line of a place, 1 time for each capture size (numbers only), for example
/// `Highlights: picture 1440x1080 (1.333), place fill (measured, proxy): fn8 reads 1 part, 2
/// times each second: 614x378 at (825, 75). The bar test above and below reads 2 strips:
/// 1440x8 at (0, 63), 1440x8 at (0, 1008).` A place with the status `guess` says so in a
/// second sentence, so that the first live match at that shape checks it.
pub fn parts_line(place: &Place, interval: Ticks) -> String {
    let list = |rects: &[fn8_highlights::PixelRect]| {
        rects
            .iter()
            .map(|r| format!("{}x{} at ({}, {})", r.width, r.height, r.x, r.y))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let parts = place.parts();
    let rate = Ticks::PER_SECOND / interval.0.max(1);
    let mut line = format!(
        "Highlights: picture {}x{} ({:.3}), place {} ({}): fn8 reads {} {}, {rate} times each second: {}.",
        place.width,
        place.height,
        place.aspect(),
        place.shape.place,
        place.shape.status,
        parts.len(),
        if parts.len() == 1 { "part" } else { "parts" },
        list(parts)
    );
    let strips = place.strips();
    if !strips.is_empty() {
        line.push_str(&format!(
            " The bar test above and below reads {} strips: {}.",
            strips.len(),
            list(strips)
        ));
    }
    if place.shape.status == PlaceStatus::Guess {
        line.push_str(" The place is a guess: no match at this shape proves it yet.");
    }
    line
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

    /// The rectangles of a game at a frame size: (width, height, left, top) of each.
    fn rects(game: &GameDetector, w: u32, h: u32) -> Option<Vec<(u32, u32, u32, u32)>> {
        game_rects(game, w, h).map(|r| {
            r.as_slice()
                .iter()
                .map(|r| (r.width(), r.height(), r.left, r.top))
                .collect()
        })
    }

    /// WP-AC21: the tap reads the kill feed region of a 16:9 frame as before, the place `fill`
    /// of a 4:3 and of a 16:10 frame with the 2 strips of the bar test above and below, and
    /// nothing in a frame of another shape (21:9, 5:4).
    #[test]
    fn the_tap_reads_the_place_of_each_shape_of_valorant() {
        assert_eq!(
            rects(valorant(), 2560, 1440).unwrap(),
            [(819, 504, 1740, 100)]
        );
        assert_eq!(
            rects(valorant(), 1920, 1080).unwrap(),
            [(614, 378, 1305, 75)]
        );
        assert_eq!(
            rects(valorant(), 1440, 1080).unwrap(),
            [(614, 378, 825, 75), (1440, 8, 0, 63), (1440, 8, 0, 1008)]
        );
        assert_eq!(
            rects(valorant(), 1920, 1200).unwrap(),
            [(682, 420, 1237, 84), (1920, 8, 0, 26), (1920, 8, 0, 1166)]
        );
        assert_eq!(rects(valorant(), 2560, 1080), None);
        assert_eq!(rects(valorant(), 1280, 1024), None);
        assert_eq!(rects(valorant(), 0, 0), None);
    }

    /// WP-AC19, part C, and WP-AC21: the tap reads the 2 parts of Overwatch 2 with the yes of
    /// the owner at their fractions of a 16:9 frame, at the place `16:10` of a 16:10 frame
    /// with the 2 strips, and nothing in a 4:3 frame. The log line names the size, the place,
    /// its status, each rectangle and the rate.
    #[test]
    fn the_tap_reads_the_2_parts_of_overwatch() {
        assert_eq!(
            rects(overwatch(), 1920, 1080).unwrap(),
            [(422, 198, 749, 729), (540, 49, 1267, 108)]
        );
        assert_eq!(
            rects(overwatch(), 2560, 1440).unwrap(),
            [(564, 264, 998, 972), (719, 65, 1690, 144)]
        );
        assert_eq!(
            rects(overwatch(), 1920, 1200).unwrap(),
            [
                (422, 198, 749, 849),
                (540, 49, 1267, 108),
                (1920, 8, 0, 26),
                (1920, 8, 0, 1166)
            ]
        );
        assert_eq!(rects(overwatch(), 1440, 1080), None);
        assert_eq!(rects(overwatch(), 2560, 1080), None);
        let line =
            |game: &GameDetector, w, h| parts_line(&game.place(w, h).unwrap(), game.interval);
        assert_eq!(
            line(overwatch(), 1920, 1080),
            "Highlights: picture 1920x1080 (1.778), place 16:9 (measured): fn8 reads 2 parts, 4 times each second: 422x198 at (749, 729), 540x49 at (1267, 108)."
        );
        assert_eq!(
            line(valorant(), 2560, 1440),
            "Highlights: picture 2560x1440 (1.778), place 16:9 (measured): fn8 reads 1 part, 2 times each second: 819x504 at (1740, 100)."
        );
        assert_eq!(
            line(valorant(), 1440, 1080),
            "Highlights: picture 1440x1080 (1.333), place fill (measured, proxy): fn8 reads 1 part, 2 times each second: 614x378 at (825, 75). The bar test above and below reads 2 strips: 1440x8 at (0, 63), 1440x8 at (0, 1008)."
        );
        assert_eq!(
            line(overwatch(), 1920, 1200),
            "Highlights: picture 1920x1200 (1.600), place 16:10 (guess): fn8 reads 2 parts, 4 times each second: 422x198 at (749, 849), 540x49 at (1267, 108). The bar test above and below reads 2 strips: 1920x8 at (0, 26), 1920x8 at (0, 1166). The place is a guess: no match at this shape proves it yet."
        );
        assert!(line(valorant(), 1920, 1200).contains("place fill (guess)"));
    }

    /// The frame size goes from the video thread to the detection thread whole.
    #[test]
    fn the_frame_size_keeps_both_numbers() {
        let size = FrameSize::default();
        assert_eq!(size.get(), None);
        size.set(1920, 1200);
        assert_eq!(size.get(), Some((1920, 1200)));
        size.set(u32::MAX, 1);
        assert_eq!(size.get(), Some((u32::MAX, 1)));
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

    /// WP-AC21, the CPU twin of the GPU test `gpu_a_4_by_3_picture_gives_the_highlights_of_16_by_9_at_the_place_fill`:
    /// the synthetic video at 1440x1080 (its kill feed at the fractions of a 16:9 frame,
    /// 460x378 at (979, 75), inside the place `fill` 614x378 at (825, 75)), cut to the 3
    /// rectangles of the tap, gives the own rows of the script at their times in 2 periods, as
    /// at 1920x1080. The bar tests do not fire.
    #[test]
    fn the_synthetic_video_at_4_by_3_gives_the_rows_of_the_script_at_the_place_fill() {
        let fps = u64::from(SyntheticSource::KILL_FEED_FPS);
        let period = SyntheticSource::KILL_FEED_PERIOD;
        let (width, height) = (1440, 1080);
        let mut watch = fn8_highlights::GameWatch::new(valorant());
        watch.set_place(valorant().place(width, height));
        let mut fills = Vec::new();
        let mut got = Vec::new();
        for frame in (0..2 * period).step_by((fps / 2) as usize) {
            SyntheticSource::kill_feed_fills(width, height, frame, &mut fills);
            let pictures = tap_pictures(valorant(), width, height, &fills);
            assert_eq!(pictures.len(), 3);
            let at = Ticks(frame as i64 * Ticks::PER_SECOND / fps as i64);
            let pictures: Vec<FeedPicture> = pictures
                .iter()
                .map(|(bgra, w, h)| FeedPicture {
                    bgra,
                    width: *w,
                    height: *h,
                    stride: *w as usize * 4,
                    at,
                })
                .collect();
            let found = watch.sample(&pictures).unwrap();
            got.extend(found.iter().map(|(h, _)| (h.kind, h.at)));
            assert!(!watch.no_detection(), "black bars at frame {frame}");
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
        assert_eq!(got, want);
    }
}
