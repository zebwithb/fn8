//! [`plan`] and [`export`]: probe, encode or copy, mux to `<out>.part`, size retry, rename.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fn8_media::mux_clip;
use fn8_types::Ticks;
use fn8_types::media::{ClipPackets, Packet, StreamInfo, VideoCodec, VideoStreamInfo};

use crate::audio::{self, AudioOut, Coder};
use crate::copy::copy_video;
use crate::plan::plan_with;
use crate::probe::{Source, probe};
use crate::reencode::{EncodeSettings, Gpu, Rate, VideoEdits, encode_video};
use crate::smooth::rife_dir;
use crate::text::SubtitleSpec;
use crate::timeline::{Span, spans};
use crate::{
    ExportError, ExportJob, ExportPlan, ExportResult, ExportTarget, crop_area, plan_source,
    retry_bitrate,
};

/// Encodes after the first one that a size limit may need.
pub const MAX_SIZE_RETRIES: u32 = 2;

/// The bitrates of one Smooth run with a size limit, as parts of the planned bitrate: the
/// first encode and the encodes of the 2 size retries. A retry of 10% covers an overshoot of
/// up to 7%, the second one of up to 17%.
const SMOOTH_RETRY_FACTORS: [f64; MAX_SIZE_RETRIES as usize + 1] = [1.0, 0.9, 0.8];

/// The video track of an export.
pub(crate) struct VideoOut {
    pub(crate) info: VideoStreamInfo,
    pub(crate) packets: Vec<Arc<Packet>>,
    pub(crate) frames_held: u64,
}

/// The plan of `job`: reads the source, writes nothing. A re-encode plan assumes that the GPU
/// has the encoder of the profile.
pub fn plan(job: &ExportJob) -> Result<ExportPlan, ExportError> {
    let source = probe(&job.source)?;
    plan_source(
        &source.info,
        &job.edits,
        job.target,
        job.mode,
        job.profile.encoding(true),
        &job.settings,
    )
}

/// Runs `job`. Writes `<out>.part`, then renames it to `out`.
///
/// `progress` gets the part of the current encode that is done, 0.0 to 1.0. A size retry
/// starts again at 0.0. When `cancel` becomes true, the export stops within one frame,
/// deletes `<out>.part` and returns [`ExportError::Cancelled`]. On any error, no
/// `<out>.part` remains and `out` is not written.
///
/// When the profile asks for AV1 and the AV1 encoder of the GPU does not open, the export
/// plans again with H.264 (`EncodeProfile::encoding(false)`) and encodes with the H.264
/// encoder of the same GPU. When a copy of the source in place of a re-encode
/// ([`ExportPlan::copies_source`]) ends up over the limit, the export re-encodes.
pub fn export(
    job: &ExportJob,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> Result<ExportResult, ExportError> {
    if job.out == job.source
        || std::fs::canonicalize(&job.out)
            .ok()
            .is_some_and(|out| std::fs::canonicalize(&job.source).ok() == Some(out))
    {
        return Err(ExportError::InvalidJob(
            "the output must not be the source".into(),
        ));
    }
    let part = part_path(&job.out)?;
    let source = probe(&job.source)?;
    // The GPU opens at the first re-encode, and stays open for the attempts after it.
    let mut gpu = None;
    let (mut av1, mut allow_copy) = (true, true);
    let outcome = loop {
        let encoding = job.profile.encoding(av1);
        let attempt = plan_with(
            &source.info,
            &job.edits,
            job.target,
            job.mode,
            encoding,
            &job.settings,
            allow_copy,
        )
        .and_then(|plan| {
            run(
                &source,
                job,
                &plan,
                encoding.codec,
                &part,
                &mut gpu,
                progress,
                cancel,
            )
        });
        match attempt {
            Err(ExportError::NoAv1Encoder(reason)) if av1 => {
                tracing::warn!("no AV1 encoder ({reason}); the export uses H.264");
                av1 = false;
            }
            Err(ExportError::CopyDoesNotFit {
                predicted_bytes,
                limit_bytes,
            }) if allow_copy && job.mode == crate::ExportMode::Reencode => {
                tracing::info!(
                    predicted_bytes,
                    limit_bytes,
                    "the copy of the source is over the limit; the export re-encodes"
                );
                allow_copy = false;
            }
            other => break other,
        }
    };
    match outcome {
        Ok(result) => {
            std::fs::rename(&part, &job.out).map_err(|err| {
                remove_part(&part);
                ExportError::Io {
                    path: job.out.clone(),
                    source: err,
                }
            })?;
            Ok(ExportResult {
                path: job.out.clone(),
                ..result
            })
        }
        Err(err) => {
            remove_part(&part);
            Err(err)
        }
    }
}

fn remove_part(part: &Path) {
    if let Err(err) = std::fs::remove_file(part)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("cannot delete {}: {err}", part.display());
    }
}

fn part_path(out: &Path) -> Result<PathBuf, ExportError> {
    let name = out
        .file_name()
        .filter(|n| !n.is_empty())
        .ok_or_else(|| ExportError::InvalidJob(format!("no file name in {}", out.display())))?;
    let mut part = name.to_os_string();
    part.push(".part");
    Ok(out.with_file_name(part))
}

/// The audio of a re-encode over `spans` at `bitrate`.
fn reencode_audio(
    source: &Source,
    job: &ExportJob,
    spans: &[Span],
    bitrate: u32,
    cancel: &AtomicBool,
) -> Result<Option<AudioOut>, ExportError> {
    if audio::sound_unchanged(&job.edits) {
        let ranges: Vec<(f64, f64)> = spans
            .iter()
            .map(|s| (f64::from(s.start_ms) / 1000.0, f64::from(s.end_ms) / 1000.0))
            .collect();
        audio::build(source, &ranges, Coder::Quality, bitrate, cancel)
    } else {
        audio::build_edited(source, spans, &job.edits, bitrate, cancel)
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    source: &Source,
    job: &ExportJob,
    plan: &ExportPlan,
    codec: VideoCodec,
    part: &Path,
    gpu: &mut Option<Gpu>,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> Result<ExportResult, ExportError> {
    progress(0.0);
    let result =
        |bytes: u64, duration_ms: u32, video: &VideoOut, audio: Option<&AudioOut>| ExportResult {
            path: part.to_path_buf(),
            bytes,
            duration_ms,
            width: video.info.width,
            height: video.info.height,
            fps: plan.fps,
            codec: video.info.codec,
            video_bitrate: None,
            retries: 0,
            frames_held: video.frames_held,
            audio_copied: audio.is_some_and(|a| a.copied),
        };
    if plan.copies_source {
        if let Some(limit_bytes) = plan.limit_bytes.filter(|_| !plan.fits_limit) {
            return Err(ExportError::CopyDoesNotFit {
                predicted_bytes: plan.predicted_bytes,
                limit_bytes,
            });
        }
        let bitrate = plan.video_bitrate.unwrap_or(0);
        let (video, ranges) = copy_video(source, &plan.segments, bitrate, cancel)?;
        let audio = audio::build(source, &ranges, Coder::Fast, plan.audio_bitrate, cancel)?;
        let (bytes, duration_ms) = write(&video, audio.as_ref(), part, cancel)?;
        if let Some(limit_bytes) = plan.limit_bytes.filter(|&l| bytes > l) {
            return Err(ExportError::CopyDoesNotFit {
                predicted_bytes: bytes,
                limit_bytes,
            });
        }
        progress(1.0);
        return Ok(result(bytes, duration_ms, &video, audio.as_ref()));
    }

    let mut bitrate = plan.video_bitrate.ok_or(ExportError::NoVideoBudget)?;
    let quality = match job.target {
        ExportTarget::Quality { quality } => Some(quality),
        _ => None,
    };
    let smooth = if job.edits.smooth {
        Some(rife_dir().ok_or_else(|| {
            ExportError::SmoothUnavailable(
                "rife-ncnn-vulkan.exe, vcomp140.dll or the rife-v4.6 model is missing".into(),
            )
        })?)
    } else {
        None
    };
    let gpu = match gpu {
        Some(gpu) => gpu,
        None => gpu.insert(Gpu::open(job.settings.gpu.as_deref())?),
    };
    let spans = spans(&plan.segments, plan.fps);
    let edits = VideoEdits {
        spans: &spans,
        crop: job
            .edits
            .crop_9x16
            .map(|p| crop_area(source.info.width, source.info.height, p)),
        texts: &job.edits.texts,
        subtitles: SubtitleSpec::of(&job.edits),
        smooth: smooth.as_deref(),
    };
    let mut audio: Option<Option<AudioOut>> = None;
    let mut retries = 0;
    loop {
        // Smooth takes minutes: one Smooth run feeds the bitrate and the lower bitrates of the
        // size retries at once, so a retry does not run RIFE again.
        let rates: Vec<Rate> = match quality {
            Some(quality) => vec![Rate::Quality(quality)],
            None if smooth.is_some() && plan.limit_bytes.is_some() => SMOOTH_RETRY_FACTORS
                .iter()
                .take((MAX_SIZE_RETRIES - retries) as usize + 1)
                .map(|f| Rate::Bitrate(((f64::from(bitrate) * f).round() as u32).max(1)))
                .collect(),
            None => vec![Rate::Bitrate(bitrate)],
        };
        let settings: Vec<EncodeSettings> = rates
            .iter()
            .map(|&rate| EncodeSettings {
                codec,
                width: plan.width,
                height: plan.height,
                fps: plan.fps,
                rate,
                guard: plan.limit_bytes.is_some(),
                speed: job.settings.speed,
            })
            .collect();
        let videos = match &audio {
            Some(_) => encode_video(source, &edits, &settings, gpu, progress, cancel)?,
            None => {
                // The first encode builds the audio on a second thread at the same time.
                let (built, videos) = std::thread::scope(|scope| {
                    let worker = std::thread::Builder::new()
                        .name("fn8-export-audio".into())
                        .spawn_scoped(scope, || {
                            set_below_normal("fn8-export-audio");
                            reencode_audio(source, job, &spans, plan.audio_bitrate, cancel)
                        });
                    let videos = encode_video(source, &edits, &settings, gpu, progress, cancel);
                    let built = match worker {
                        Ok(worker) => worker.join().unwrap_or_else(|_| {
                            Err(ExportError::InvalidJob("the audio thread panicked".into()))
                        }),
                        Err(_) => reencode_audio(source, job, &spans, plan.audio_bitrate, cancel),
                    };
                    (built, videos)
                });
                let videos = videos?;
                audio = Some(built?);
                videos
            }
        };
        let audio = audio.as_ref().and_then(Option::as_ref);
        let mut over = None;
        for (video, rate) in videos.iter().zip(&rates) {
            let (bytes, duration_ms) = write(video, audio, part, cancel)?;
            let tried = match *rate {
                Rate::Bitrate(tried) => tried,
                Rate::Quality(_) => average_bitrate(&video.packets, duration_ms),
            };
            match plan.limit_bytes {
                Some(limit_bytes) if bytes > limit_bytes => {
                    if retries == MAX_SIZE_RETRIES {
                        return Err(ExportError::OverLimit {
                            bytes,
                            limit_bytes,
                            retries,
                        });
                    }
                    retries += 1;
                    over = Some((tried, bytes, limit_bytes));
                }
                _ => {
                    return Ok(ExportResult {
                        video_bitrate: Some(tried),
                        retries,
                        ..result(bytes, duration_ms, video, audio)
                    });
                }
            }
        }
        let (tried, bytes, limit_bytes) = over.expect("each video was over the limit");
        bitrate = retry_bitrate(tried, bytes, limit_bytes);
        tracing::info!(
            bytes,
            limit_bytes,
            tried,
            bitrate,
            "export over the limit, retry"
        );
    }
}

/// The average bitrate of `packets` over `duration_ms`, in bits per second.
fn average_bitrate(packets: &[Arc<Packet>], duration_ms: u32) -> u32 {
    let bits: u64 = packets.iter().map(|p| p.data.len() as u64 * 8).sum();
    (bits * 1000 / u64::from(duration_ms.max(1))).min(u64::from(u32::MAX)) as u32
}

/// Muxes the tracks to `part`. Returns the size in bytes and the video length in ms.
fn write(
    video: &VideoOut,
    audio: Option<&AudioOut>,
    part: &Path,
    cancel: &AtomicBool,
) -> Result<(u64, u32), ExportError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    let clip = ClipPackets {
        info: StreamInfo {
            video: video.info.clone(),
            audio: audio.map(|a| a.info.clone()),
        },
        video: video.packets.clone(),
        audio: audio.map_or_else(Vec::new, |a| a.packets.clone()),
    };
    let stats = mux_clip(&clip, part)?;
    let duration_ms = (stats.duration.0 * 1000 / Ticks::PER_SECOND).clamp(0, i64::from(u32::MAX));
    Ok((stats.bytes, duration_ms as u32))
}

/// Lower the calling thread to below-normal Windows priority so export helpers stay behind a
/// running game on CPU scheduling.
pub(crate) fn set_below_normal(name: &str) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };

    // SAFETY: `GetCurrentThread` returns the pseudo-handle of the calling thread, which needs no close.
    let result = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    if let Err(err) = result {
        tracing::warn!("cannot lower the priority of {name}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };

    use super::*;

    #[test]
    fn helper_threads_run_below_normal_priority() {
        for name in ["fn8-export-decode", "fn8-export-audio"] {
            let priority = std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    set_below_normal(name);
                    // SAFETY: `GetCurrentThread` returns the calling thread pseudo-handle.
                    unsafe { GetThreadPriority(GetCurrentThread()) }
                })
                .unwrap()
                .join()
                .unwrap();
            assert_eq!(
                priority, THREAD_PRIORITY_BELOW_NORMAL.0,
                "{name} priority was {priority}"
            );
        }
    }
}
