//! The output timeline of a re-encode: where each kept range lands in the export, which
//! output frames it fills, and the source time that each output frame shows.

use fn8_types::edit::{KeptSegment, Speed};

/// One kept range of the source in the export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    /// First kept source millisecond.
    pub(crate) start_ms: u32,
    /// End of the range in the source (exclusive).
    pub(crate) end_ms: u32,
    pub(crate) speed: Speed,
    /// Start of the range in the export, in milliseconds.
    pub(crate) out_start_ms: u64,
    /// End of the range in the export, in milliseconds (exclusive).
    pub(crate) out_end_ms: u64,
    /// First output frame of the range.
    pub(crate) k_start: u64,
    /// End of the output frames of the range (exclusive).
    pub(crate) k_end: u64,
}

impl Span {
    /// The source time in seconds that output frame `k` shows (`k_start <= k < k_end`).
    pub(crate) fn source_seconds(&self, k: u64, fps: u32) -> f64 {
        let out_seconds = k as f64 / f64::from(fps) - self.out_start_ms as f64 / 1000.0;
        f64::from(self.start_ms) / 1000.0 + out_seconds * self.speed.factor()
    }
}

/// The spans of `segments` at `fps` output frames per second. Output frame `k` is at
/// `k / fps` seconds and belongs to the span with `out_start <= k / fps < out_end`. Each span
/// lasts `Speed::output_ms` of its length, so the export lasts `ClipEdits::output_ms`.
pub(crate) fn spans(segments: &[KeptSegment], fps: u32) -> Vec<Span> {
    let fps = u64::from(fps);
    let mut out_ms = 0u64;
    segments
        .iter()
        .map(|s| {
            let out_start_ms = out_ms;
            out_ms += u64::from(s.speed.output_ms(s.end_ms - s.start_ms));
            Span {
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                speed: s.speed,
                out_start_ms,
                out_end_ms: out_ms,
                k_start: (out_start_ms * fps).div_ceil(1000),
                k_end: (out_ms * fps).div_ceil(1000),
            }
        })
        .collect()
}

/// The number of output frames of `spans`.
pub(crate) fn total_frames(spans: &[Span]) -> u64 {
    spans.last().map_or(0, |s| s.k_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start_ms: u32, end_ms: u32, speed: Speed) -> KeptSegment {
        KeptSegment {
            start_ms,
            end_ms,
            speed,
        }
    }

    #[test]
    fn speed_parts_fill_their_output_length_without_gaps() {
        // 10 s at 1x, 10 s at 2x, 10 s at 0.5x: 10 + 5 + 20 s.
        let spans = spans(
            &[
                seg(0, 10_000, Speed::Normal),
                seg(10_000, 20_000, Speed::Double),
                seg(20_000, 30_000, Speed::Half),
            ],
            60,
        );
        assert_eq!(
            spans
                .iter()
                .map(|s| (s.out_start_ms, s.out_end_ms, s.k_start, s.k_end))
                .collect::<Vec<_>>(),
            vec![
                (0, 10_000, 0, 600),
                (10_000, 15_000, 600, 900),
                (15_000, 35_000, 900, 2100)
            ]
        );
        assert_eq!(total_frames(&spans), 2100);
        // A 2x part drops every second frame; a 0.5x part shows each frame twice.
        assert!((spans[1].source_seconds(601, 60) - (10.0 + 2.0 / 60.0)).abs() < 1e-9);
        assert!((spans[2].source_seconds(902, 60) - (20.0 + 1.0 / 60.0)).abs() < 1e-9);
        assert!((spans[2].source_seconds(903, 60) - (20.0 + 1.5 / 60.0)).abs() < 1e-9);
        // The last frame of each span stays inside its source range.
        for span in &spans {
            assert!(span.source_seconds(span.k_end - 1, 60) < f64::from(span.end_ms) / 1000.0);
        }
    }

    #[test]
    fn frame_ownership_follows_cuts_at_odd_millisecond_borders() {
        let spans = spans(
            &[
                seg(0, 7_300, Speed::Normal),
                seg(11_150, 19_620, Speed::Normal),
            ],
            60,
        );
        // 7.3 s ends between frame 437 (7.2833 s) and 438 (7.3 s): 438 starts the next span.
        assert_eq!((spans[0].k_end, spans[1].k_start), (438, 438));
        assert!((spans[1].source_seconds(438, 60) - 11.15).abs() < 1e-9);
    }
}
