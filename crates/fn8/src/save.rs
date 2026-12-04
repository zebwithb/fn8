//! One save: ring to MP4 under the size limit, then the library index.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use fn8_capture::qpc_now;
use fn8_library::{Library, clip_path};
use fn8_media::save_within_limit;
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::clip::ClipMeta;

use crate::win::local_stamp;

/// The longest wait for a video packet after the key press (`docs/PLAN.md` section 5.7).
pub const PACKET_WAIT: Duration = Duration::from_secs(1);

/// Where and how a clip is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveTarget {
    /// Clip folder. The clip goes into `<out_dir>\<game_name>\`.
    pub out_dir: PathBuf,
    /// Game name for the folder and the file name, or `Desktop`.
    pub game_name: String,
    /// Clip length in seconds.
    pub seconds: u32,
    /// Size limit in bytes.
    pub limit_bytes: u64,
}

/// A clip on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedClip {
    /// The MP4 file.
    pub path: PathBuf,
    /// File size in bytes.
    pub bytes: u64,
    /// The size limit in bytes.
    pub limit_bytes: u64,
    /// Video duration.
    pub duration: Ticks,
    /// Oldest GOPs removed to fit the limit.
    pub gops_dropped: u32,
    /// The file is still larger than the limit.
    pub over_limit: bool,
    /// Audio packets in the clip.
    pub audio_packets: usize,
    /// From the key press to the renamed file on disk.
    pub save_time: Duration,
}

impl SavedClip {
    /// The console line for this clip: path, size against the limit, duration, GOPs dropped
    /// and the save time.
    pub fn summary(&self) -> String {
        format!(
            "Saved {} | {:.2} / {} MB{} | {:.2} s | {} GOPs dropped | saved in {} ms",
            self.path.display(),
            self.bytes as f64 / 1e6,
            format_mb(self.limit_bytes),
            if self.over_limit {
                " OVER THE LIMIT"
            } else {
                ""
            },
            self.duration.as_secs_f64(),
            self.gops_dropped,
            self.save_time.as_millis()
        )
    }
}

/// `20000000` gives `20`, `12500000` gives `12.5`.
fn format_mb(bytes: u64) -> String {
    let text = format!("{:.2}", bytes as f64 / 1e6);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Saves the `seconds` before `press` from `ring` as an MP4 and adds it to `library`.
///
/// Steps (`docs/PLAN.md` section 5.7): wait at most 1 s for a video packet after the
/// press, copy the packet references, mux with the size check, add the index row.
pub fn save_clip(
    ring: &PacketRing,
    library: &Library,
    target: &SaveTarget,
    press: Ticks,
) -> anyhow::Result<SavedClip> {
    if !ring.wait_for(press, PACKET_WAIT) {
        tracing::warn!("no video packet after the key press within 1 s; the clip ends earlier");
    }
    let clip = ring
        .clip(press, Ticks::from_secs(i64::from(target.seconds)))
        .context("the buffer has no clip yet")?;
    let video = clip.info.video.clone();
    let audio_packets = clip.audio.len();
    let path = clip_path(&target.out_dir, &target.game_name, local_stamp());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot make the folder {}", dir.display()))?;
    }
    let outcome = save_within_limit(clip, &path, target.limit_bytes)
        .with_context(|| format!("cannot write {}", path.display()))?;
    let save_time = Duration::from_nanos((qpc_now() - press).0.max(0) as u64 * 100);
    let created_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let fps = if video.fps.den > 0 {
        (video.fps.num / video.fps.den).max(0) as u32
    } else {
        0
    };
    library
        .add(&ClipMeta {
            path: path.clone(),
            game: target.game_name.clone(),
            created_unix_ms,
            duration_ms: outcome.duration.as_millis().clamp(0, i64::from(u32::MAX)) as u32,
            bytes: outcome.bytes,
            limit_bytes: Some(target.limit_bytes),
            width: video.width,
            height: video.height,
            fps,
            favorite: false,
            title: None,
        })
        .context("the clip is saved, but the library index failed")?;
    Ok(SavedClip {
        path,
        bytes: outcome.bytes,
        limit_bytes: target.limit_bytes,
        duration: outcome.duration,
        gops_dropped: outcome.gops_dropped,
        over_limit: outcome.over_limit,
        audio_packets,
        save_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_prints_in_decimal_megabytes() {
        assert_eq!(format_mb(20_000_000), "20");
        assert_eq!(format_mb(50_000_000), "50");
        assert_eq!(format_mb(12_500_000), "12.5");
    }
}
