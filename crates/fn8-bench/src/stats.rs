//! Frame-time statistics with the definitions of `scripts/perf-ab.ps1`.
//!
//! - Average FPS: 1000 / mean frame time (ms). This is frames / time.
//! - 1% low FPS: 1000 / the 99th percentile frame time. The percentile is the sorted value at
//!   index `min(n - 1, floor(0.99 * n))`.
//! - Frame times of 0 or less are ignored.

use serde::Serialize;

/// Statistics of a list of frame times.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FrameStats {
    /// Frame times used.
    pub frames: usize,
    /// 1000 / mean frame time.
    pub avg_fps: f64,
    /// 1000 / the 99th percentile frame time.
    pub low1_fps: f64,
    /// Mean frame time in milliseconds.
    pub mean_ms: f64,
    /// Median frame time in milliseconds.
    pub p50_ms: f64,
    /// 90th percentile frame time in milliseconds.
    pub p90_ms: f64,
    /// 95th percentile frame time in milliseconds.
    pub p95_ms: f64,
    /// 99th percentile frame time in milliseconds.
    pub p99_ms: f64,
    /// 99.9th percentile frame time in milliseconds.
    pub p99_9_ms: f64,
    /// Longest frame time in milliseconds.
    pub max_ms: f64,
}

/// The sorted value at index `min(n - 1, floor(q * n))`, as in `perf-ab.ps1`.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    let index = ((q * sorted.len() as f64).floor() as usize).min(sorted.len() - 1);
    sorted[index]
}

impl FrameStats {
    /// The statistics of `times_ms`, or `None` when no frame time is above 0.
    pub fn from_frame_times_ms(times_ms: &[f64]) -> Option<FrameStats> {
        let mut sorted: Vec<f64> = times_ms.iter().copied().filter(|t| *t > 0.0).collect();
        if sorted.is_empty() {
            return None;
        }
        sorted.sort_by(f64::total_cmp);
        let mean_ms = sorted.iter().sum::<f64>() / sorted.len() as f64;
        let p99_ms = percentile(&sorted, 0.99);
        Some(FrameStats {
            frames: sorted.len(),
            avg_fps: 1000.0 / mean_ms,
            low1_fps: 1000.0 / p99_ms,
            mean_ms,
            p50_ms: percentile(&sorted, 0.50),
            p90_ms: percentile(&sorted, 0.90),
            p95_ms: percentile(&sorted, 0.95),
            p99_ms,
            p99_9_ms: percentile(&sorted, 0.999),
            max_ms: sorted[sorted.len() - 1],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn matches_the_perf_ab_definitions() {
        // 990 frames at 7 ms and 10 at 20 ms: index floor(0.99 * 1000) = 990 is the first slow frame.
        let mut times = vec![7.0; 990];
        times.extend([20.0; 10]);
        let s = FrameStats::from_frame_times_ms(&times).unwrap();
        assert_eq!(s.frames, 1000);
        assert!(close(s.mean_ms, (990.0 * 7.0 + 200.0) / 1000.0));
        assert!(close(s.avg_fps, 1000.0 / s.mean_ms));
        assert!(close(s.p99_ms, 20.0));
        assert!(close(s.low1_fps, 50.0));
        assert!(close(s.p50_ms, 7.0));
        assert!(close(s.max_ms, 20.0));
    }

    #[test]
    fn nine_slow_frames_in_a_thousand_do_not_move_the_1_percent_low() {
        let mut times = vec![7.0; 991];
        times.extend([20.0; 9]);
        let s = FrameStats::from_frame_times_ms(&times).unwrap();
        assert!(close(s.p99_ms, 7.0));
    }

    #[test]
    fn ignores_non_positive_times_and_order() {
        let s = FrameStats::from_frame_times_ms(&[4.0, 0.0, 2.0, -1.0]).unwrap();
        assert_eq!(s.frames, 2);
        assert!(close(s.avg_fps, 1000.0 / 3.0));
        assert!(close(s.max_ms, 4.0));
        assert!(FrameStats::from_frame_times_ms(&[0.0]).is_none());
    }
}
