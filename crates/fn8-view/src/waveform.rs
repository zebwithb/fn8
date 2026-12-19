//! The waveform of a sound lane (`design/v2/spec.md` section 6.13): the levels of each column,
//! the shape of steps, and the peak level of the kept parts. The Rust form of
//! `ui/src/lib/waveform.ts`.
//!
//! The levels of a track come from `Backend::track_levels` (`fn8_media::track_levels`), each
//! column `(peak_db, rms_db)`. The lowest level reading is `fn8_types::tracks::LEVEL_FLOOR_DB`.

use fn8_types::edit::KeptSegment;
use fn8_types::tracks::LEVEL_FLOOR_DB;
use fn8_ui::types::TrackAudio;

use crate::edits::round_half_up;

/// A level at or below this has no height in a lane: the center line.
pub const WAVE_FLOOR_DB: f64 = -48.0;
/// One waveform column for each 3 px of a lane.
pub const COLUMN_PX: u32 = 3;

/// The levels of `audio` in `columns` equal parts of `span_ms` from the clip time zero: for each
/// part the peak and the RMS over all channels in dB, not below `LEVEL_FLOOR_DB`.
///
/// A second copy of the private `levels` of `fn8_media::tracks`, which works on a decoded
/// track of a file (contract change request: make it public for samples in memory). The app
/// gets its levels from `Backend::track_levels` and does not need this function.
pub fn levels_of(audio: &TrackAudio, span_ms: f64, columns: usize) -> Vec<(f32, f32)> {
    if columns == 0 {
        return Vec::new();
    }
    let channels = usize::from(audio.channels.max(1));
    let rate = f64::from(audio.sample_rate);
    let span_frames = ((span_ms * rate / 1000.0).floor() as i64).max(1);
    let start_frame = (audio.start_ms * rate / 1000.0).trunc() as i64;
    let mut peak = vec![0f64; columns];
    let mut sum_sq = vec![0f64; columns];
    let mut count = vec![0u64; columns];
    for (f, frame) in audio.samples.chunks_exact(channels).enumerate() {
        let at = start_frame + f as i64;
        if at < 0 {
            continue;
        }
        let column =
            ((at as i128 * columns as i128 / i128::from(span_frames)) as usize).min(columns - 1);
        for &sample in frame {
            let sample = f64::from(sample);
            peak[column] = peak[column].max(sample.abs());
            sum_sq[column] += sample * sample;
        }
        count[column] += channels as u64;
    }
    let to_db = |linear: f64| {
        if linear > 0.0 {
            ((20.0 * linear.log10()) as f32).max(LEVEL_FLOOR_DB)
        } else {
            LEVEL_FLOOR_DB
        }
    };
    (0..columns)
        .map(|c| {
            let rms = if count[c] == 0 {
                0.0
            } else {
                (sum_sq[c] / count[c] as f64).sqrt()
            };
            (to_db(peak[c]), to_db(rms))
        })
        .collect()
}

/// The shape of steps for levels in dB, mirrored around the center line of a box of
/// `levels.len()` x 100 units: the edge is 0 dB, the center [`WAVE_FLOOR_DB`]. The corners of a
/// polygon of straight lines (the SVG path of `wavePath`), each `[x, y]`, `y` rounded to 0.1.
pub fn wave_shape(levels: &[f32]) -> Vec<[f64; 2]> {
    let half =
        |level: f32| ((f64::from(level) - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0) * 48.0;
    let round = |value: f64| round_half_up(value * 10.0) / 10.0;
    let mut points = Vec::with_capacity(4 * levels.len() + 2);
    points.push([0.0, 50.0]);
    for (index, &level) in levels.iter().enumerate() {
        let y = round(50.0 - half(level));
        points.push([index as f64, y]);
        points.push([(index + 1) as f64, y]);
    }
    points.push([levels.len() as f64, 50.0]);
    for (index, &level) in levels.iter().enumerate().rev() {
        let y = round(50.0 + half(level));
        points.push([(index + 1) as f64, y]);
        points.push([index as f64, y]);
    }
    points
}

/// The peak level of the kept parts (spec section 6.13 rule 5): the highest column peak whose
/// center is in a kept segment, plus `gain_db`. `None` when no column is kept.
pub fn kept_peak_db(
    levels: &[(f32, f32)],
    duration_ms: u32,
    kept: &[KeptSegment],
    gain_db: f64,
) -> Option<f64> {
    let columns = levels.len() as f64;
    levels
        .iter()
        .enumerate()
        .filter(|&(index, &(peak, _))| {
            let at = (index as f64 + 0.5) / columns * f64::from(duration_ms);
            peak > LEVEL_FLOOR_DB
                && kept
                    .iter()
                    .any(|s| at >= f64::from(s.start_ms) && at < f64::from(s.end_ms))
        })
        .map(|(_, &(peak, _))| f64::from(peak) + gain_db)
        .reduce(f64::max)
}

/// A level with a sign and 1 decimal: `-3.1 dB`, `+2.9 dB`.
pub fn db_text(db: f64) -> String {
    let rounded = round_half_up(db * 10.0) / 10.0;
    let sign = if rounded >= 0.0 { '+' } else { '-' };
    format!("{sign}{:.1} dB", rounded.abs())
}

/// A volume in whole dB with a sign: `+0 dB`, `-6 dB`.
pub fn gain_text(gain_db: i8) -> String {
    let sign = if gain_db >= 0 { '+' } else { '-' };
    format!("{sign}{} dB", gain_db.unsigned_abs())
}

#[cfg(test)]
pub(crate) mod tests {
    use fn8_types::edit::Speed;
    use fn8_types::tracks::TrackId;

    use super::*;

    pub(crate) const RATE: u32 = 8_000;

    /// The fights of the mock game track as parts of its length: (center, width, strength).
    const GAME_FIGHTS: [(f64, f64, f64); 4] = [
        (0.27, 0.06, 0.8),
        (0.5, 0.065, 0.9),
        (0.635, 0.04, 1.15),
        (0.87, 0.05, 0.45),
    ];
    /// (start, end, average level in dB) of each time that the owner speaks on the mock
    /// microphone.
    const MIC_SPEECH: [(f64, f64, f64); 4] = [
        (0.275, 0.29, -22.0),
        (0.625, 0.675, -11.0),
        (0.69, 0.71, -16.0),
        (0.83, 0.85, -24.0),
    ];

    /// The mock track of the Svelte app (`mockTrackAudio` of `ui/src/lib/mock.ts`, for `game`
    /// and `mic`): fights and speech as a tone with noise, the same on each run.
    pub(crate) fn mock_track_audio(id: TrackId, duration_ms: u32) -> TrackAudio {
        let channels: u16 = if id == TrackId::Mic { 1 } else { 2 };
        let frames = (u64::from(duration_ms) * u64::from(RATE) / 1000) as usize;
        let mut samples = Vec::with_capacity(frames * usize::from(channels));
        let mut seed: u32 = if id == TrackId::Mic { 37 } else { 11 };
        let mut random = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f64::from(seed) / 4_294_967_296.0
        };
        let tone_hz = if id == TrackId::Mic { 880.0 } else { 220.0 };
        let block = (RATE / 8) as usize;
        let mut level = 0.0;
        for frame in 0..frames {
            if frame % block == 0 {
                let at = frame as f64 / frames as f64;
                let db = if id == TrackId::Mic {
                    let speech = MIC_SPEECH.iter().find(|s| at >= s.0 && at < s.1);
                    match speech {
                        Some(s) if random() >= 0.16 => Some(s.2 - random() * 9.0),
                        _ => None,
                    }
                } else {
                    let fight = GAME_FIGHTS
                        .iter()
                        .map(|(c, w, s)| s * (-((at - c) / w).powi(2)).exp())
                        .fold(f64::NEG_INFINITY, f64::max);
                    Some(
                        -40.0
                            + 23.0 * fight
                            + 2.0 * (frame as f64 * 0.0005).sin()
                            + (random() - 0.5) * 4.0,
                    )
                };
                level = db.map_or(0.0, |db| 10f64.powf(db / 20.0));
            }
            let tone =
                (2.0 * std::f64::consts::PI * tone_hz * frame as f64 / f64::from(RATE)).sin();
            let value = (level * (0.8 * tone + 0.6 * (random() * 2.0 - 1.0))) as f32;
            samples.extend(std::iter::repeat_n(value, usize::from(channels)));
        }
        TrackAudio {
            sample_rate: RATE,
            channels,
            start_ms: 0.0,
            gain_db: 0.0,
            samples,
        }
    }

    #[test]
    fn levels_split_the_span_into_columns_from_time_zero() {
        // 1 s mono at half level that starts 0.5 s after time zero, in a 2 s span.
        let mut samples = vec![0f32; RATE as usize];
        samples[..RATE as usize / 2].fill(0.5);
        let audio = TrackAudio {
            sample_rate: RATE,
            channels: 1,
            start_ms: 500.0,
            gain_db: 0.0,
            samples,
        };
        let columns = levels_of(&audio, 2_000.0, 4);
        let half = 20.0 * 0.5f32.log10();
        assert_eq!(columns[0], (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB));
        assert!((columns[1].0 - half).abs() < 1e-4);
        assert!((columns[1].1 - half).abs() < 1e-4);
        assert_eq!(columns[2], (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB));
    }

    #[test]
    fn the_shape_is_steps_of_straight_lines_around_the_center() {
        // The path M0 50V2H1V50H2V26H3V50V74H2V50H1V98H0Z: 0 dB at the edge, -48 dB at the
        // center.
        assert_eq!(
            wave_shape(&[0.0, -48.0, -24.0]),
            [
                [0.0, 50.0],
                [0.0, 2.0],
                [1.0, 2.0],
                [1.0, 50.0],
                [2.0, 50.0],
                [2.0, 26.0],
                [3.0, 26.0],
                [3.0, 50.0],
                [3.0, 74.0],
                [2.0, 74.0],
                [2.0, 50.0],
                [1.0, 50.0],
                [1.0, 98.0],
                [0.0, 98.0],
            ]
        );
    }

    #[test]
    // -3.14 dB is the input of the Bun test, not the number pi.
    #[allow(clippy::approx_constant)]
    fn the_peak_level_counts_only_the_kept_parts_after_the_volume() {
        let columns = [
            (-3.0, -9.0),
            (-1.0, -6.0),
            (-20.0, -30.0),
            (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB),
        ];
        let kept = |start_ms, end_ms| {
            [KeptSegment {
                start_ms,
                end_ms,
                speed: Speed::Normal,
            }]
        };
        assert_eq!(
            kept_peak_db(&columns, 40_000, &kept(20_000, 40_000), 0.0),
            Some(-20.0)
        );
        assert_eq!(
            kept_peak_db(&columns, 40_000, &kept(0, 40_000), 6.0),
            Some(5.0)
        );
        assert_eq!(
            kept_peak_db(&columns, 40_000, &kept(30_000, 40_000), 0.0),
            None
        );
        assert_eq!(
            [db_text(-3.14), db_text(2.94), gain_text(0), gain_text(-6)],
            ["-3.1 dB", "+2.9 dB", "+0 dB", "-6 dB"]
        );
    }

    #[test]
    fn the_mock_tracks_are_loud_in_the_fights_and_silent_between_the_words() {
        let game = levels_of(&mock_track_audio(TrackId::Game, 60_000), 60_000.0, 240);
        let mic = levels_of(&mock_track_audio(TrackId::Mic, 60_000), 60_000.0, 240);
        let at = |part: f64| round_half_up(part * 240.0) as usize;
        assert!(game[at(0.635)].1 > game[at(0.1)].1 + 12.0);
        assert_eq!(mic[at(0.1)].0, LEVEL_FLOOR_DB);
        assert!(mic[at(0.65)].1 > -30.0);
    }

    #[test]
    fn a_level_near_zero_shows_plus_and_gain_text_takes_the_lowest_gain() {
        assert_eq!(db_text(-0.04), "+0.0 dB");
        assert_eq!(db_text(-0.05), "+0.0 dB");
        assert_eq!(gain_text(i8::MIN), "-128 dB");
    }
}
