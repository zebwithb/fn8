// TypeScript port of fn8_types::budget and fn8_export::plan_source (the rules
// of fn8_ui::predict_export_budget). Only the browser mock backend predicts
// with it: the Tauri app asks Rust. The contract test checks it against
// predictions that Rust wrote. The editor uses `snapSegments` and `targetLimit`.

import { cropArea, isCutsOnly, type KeptSegment, keptSegments, outputMs, speedOutputMs, validateEdits } from "./edits";
import { COPY_NEEDS_REENCODE } from "./format";
import type { ClipEdits, EncodeProfile, ExportPrediction, ExportPredictionRequest, ExportTarget, OutputFormat, Segment, Status, VideoCodec } from "./types";

/** Discord free upload limit. 1 MB = 1,000,000 bytes. */
export const DISCORD_FREE_LIMIT_BYTES = 20_000_000;
/** Discord Nitro Basic upload limit. */
export const DISCORD_NITRO_BASIC_LIMIT_BYTES = 50_000_000;
const SIZE_MARGIN = 0.95;
/** Quality floors in bits per pixel (fn8_types::budget::min_bits_per_pixel). */
const MIN_BITS_PER_PIXEL: Record<VideoCodec, number> = { h264: 0.05, av1: 0.035 };
/** Part of `Status.encoder` when the GPU has no AV1 encoder (fn8_types::budget::NO_AV1_MARK). */
export const NO_AV1_MARK = "(no AV1)";
const HEIGHT_LADDER = [2160, 1440, 1080, 900, 720];
const U32_MAX = 4_294_967_295;
/** About 1 KB/s of MP4 overhead (fn8_export plan.rs). */
const MP4_OVERHEAD_BYTES_PER_SECOND = 1000;

// The export time model of fn8_export plan.rs (measured on an RTX 4070). Decode and encode
// run on 2 threads, so the slower of the 2 counts. The prediction does not know the source
// codec (decode as H.264) and uses the `Balanced` encoder speed.
const START_MS = 300;
const DECODE_MS_PER_MPIXEL = 0.45;
const ENCODE_MS_PER_MPIXEL: Record<VideoCodec, number> = { h264: 0.7, av1: 0.62 };
const TEXT_MS_PER_MPIXEL = 1.7;
const SMOOTH_MS_PER_MPIXEL = 78;
const SMOOTH_START_MS = 1700;
const COPY_MS_PER_SECOND = 10;
/** Output frames of one RIFE run (fn8_export smooth.rs CHUNK_FRAMES). */
const SMOOTH_CHUNK_FRAMES = 120;

/** fn8_types::budget::Encoding: the codec and the order of the output formats. */
export interface Encoding {
  codec: VideoCodec;
  /** `frame_rate`: every height at the highest frame rate first. `size`: the largest height first. */
  order: "frame_rate" | "size";
}

/** fn8_types::config::EncodeProfile::encoding. Without AV1, H.264 with the order of the profile. */
export function profileEncoding(profile: EncodeProfile, av1: boolean): Encoding {
  return {
    codec: profile === "classic" || !av1 ? "h264" : "av1",
    order: profile === "sharp" ? "size" : "frame_rate",
  };
}

/** False when the recorder reports that the GPU has no AV1 encoder. */
export function hasAv1(status: Status | null): boolean {
  return !(status?.encoder.includes(NO_AV1_MARK) ?? false);
}

/** Byte limit of a target. `null` for Original. */
export function targetLimit(target: ExportTarget): number | null {
  switch (target.kind) {
    case "original":
      return null;
    case "fit_20mb":
      return DISCORD_FREE_LIMIT_BYTES;
    case "fit_50mb":
      return DISCORD_NITRO_BASIC_LIMIT_BYTES;
    case "custom":
      return target.limit_bytes;
  }
}

function videoBitrate(limitBytes: number, clipSeconds: number, audioBitrate: number): number | null {
  if (clipSeconds === 0) return null;
  const video = (limitBytes * 8 * SIZE_MARGIN) / clipSeconds - audioBitrate;
  return video < 1 ? null : Math.floor(Math.min(video, U32_MAX));
}

function scaledWidth(sourceWidth: number, sourceHeight: number, height: number): number {
  const exact = (sourceWidth * height) / sourceHeight;
  return Math.max(Math.round(exact / 2) * 2, 2);
}

function pickOutput(sourceWidth: number, sourceHeight: number, bitrate: number, maxFps: number, encoding: Encoding): OutputFormat {
  const heights = HEIGHT_LADDER.filter((h) => h <= sourceHeight);
  if (heights.length === 0 || sourceHeight > heights[0]) heights.unshift(sourceHeight);
  const rates = maxFps > 30 ? [maxFps, 30] : [maxFps];
  const candidates: [number, number][] =
    encoding.order === "frame_rate"
      ? rates.flatMap((fps) => heights.map((height): [number, number] => [height, fps]))
      : heights.flatMap((height) => rates.map((fps): [number, number] => [height, fps]));
  const floor = MIN_BITS_PER_PIXEL[encoding.codec];
  for (const [height, fps] of candidates) {
    const width = scaledWidth(sourceWidth, sourceHeight, height);
    if (bitrate / (width * height * fps) >= floor) {
      return { width, height, fps, below_quality_floor: false };
    }
  }
  const height = heights[heights.length - 1];
  return {
    width: scaledWidth(sourceWidth, sourceHeight, height),
    height,
    fps: rates[rates.length - 1],
    below_quality_floor: true,
  };
}

/** The source format that a target permits: Custom can lower the height and the frame rate. */
export function cappedSource(target: ExportTarget, width: number, height: number, fps: number): [number, number, number] {
  if (target.kind !== "custom") return [width, height, fps];
  const cappedFps = target.max_fps === null ? fps : Math.min(fps, Math.max(target.max_fps, 1));
  if (target.max_height !== null && target.max_height > 0 && target.max_height < height) {
    return [scaledWidth(width, height, target.max_height), target.max_height, cappedFps];
  }
  return [width, height, cappedFps];
}

/** Summed length of the segments in milliseconds (fn8_export::kept_ms). */
export function keptMs(segments: Segment[]): number {
  return segments.reduce((sum, s) => sum + s.end_ms - s.start_ms, 0);
}

/** fn8_export estimate_ms: the export time of a re-encode in ms. */
function estimateMs(req: ExportPredictionRequest, edits: ClipEdits, kept: KeptSegment[], output: OutputFormat, exportMs: number, codec: VideoCodec): number {
  const mpixel = (w: number, h: number) => (w * h) / 1e6;
  const decodedFrames = (keptMs(kept) / 1000) * req.source_fps;
  const outFrames = Math.ceil((exportMs * output.fps) / 1000);
  const outMpixel = mpixel(output.width, output.height);
  const textMs = edits.texts.reduce(
    (sum, t) => sum + kept.reduce((inner, s) => inner + speedOutputMs(s.speed, Math.max(Math.min(t.end_ms, s.end_ms) - Math.max(t.start_ms, s.start_ms), 0)), 0),
    0,
  );
  const textFrames = (textMs / 1000) * output.fps;
  const decode = decodedFrames * mpixel(req.source_width, req.source_height) * DECODE_MS_PER_MPIXEL;
  const encode = outFrames * outMpixel * ENCODE_MS_PER_MPIXEL[codec] + textFrames * outMpixel * TEXT_MS_PER_MPIXEL;
  let total = START_MS + Math.max(decode, encode);
  if (edits.smooth) {
    const chunks = kept.reduce((sum, s) => {
      const frames = Math.floor((speedOutputMs(s.speed, s.end_ms - s.start_ms) * output.fps) / 1000);
      return sum + Math.max(Math.ceil(frames / SMOOTH_CHUNK_FRAMES), 1);
    }, 0);
    total += outFrames * outMpixel * SMOOTH_MS_PER_MPIXEL + chunks * SMOOTH_START_MS;
  }
  return Math.min(Math.max(Math.round(total), 0), U32_MAX);
}

/**
 * fn8_export::plan_source with `encoding`: the predicted size, output format, export length
 * and export time of the edits of `req`. Throws on invalid input, and with
 * `COPY_NEEDS_REENCODE` for a keyframe copy of edits that need a re-encode. Default
 * encoding: `Fluid` with AV1, the default profile of the config.
 */
export function predictExport(req: ExportPredictionRequest, encoding: Encoding = profileEncoding("fluid", true)): ExportPrediction {
  if (req.source_width === 0 || req.source_height === 0 || req.source_fps === 0) {
    throw new Error("invalid input: source dimensions and fps must be greater than zero");
  }
  if (req.source_duration_ms === 0) throw new Error("invalid input: source duration must be greater than zero");
  const invalid = validateEdits(req.edits, req.source_duration_ms);
  if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
  const limit = targetLimit(req.target);
  if (limit === 0) throw new Error("invalid input: size limit must be greater than zero");
  if (req.keyframe_copy && !isCutsOnly(req.edits)) throw new Error(COPY_NEEDS_REENCODE);

  const kept = keptSegments(req.edits);
  const keptTotal = keptMs(req.keyframe_copy ? snapSegments(kept, req.source_duration_ms) : kept);
  const exportMs = req.keyframe_copy ? keptTotal : outputMs(req.edits);
  const seconds = exportMs / 1000;
  const sourceTotalBps = (req.source_bytes * 8 * 1000) / req.source_duration_ms;
  const sourceVideoBps = Math.min(Math.max(sourceTotalBps - req.audio_bitrate, 0), U32_MAX);
  const plan = (output: OutputFormat, video: number | null, predicted: number): ExportPrediction => ({
    target: req.target,
    output_ms: exportMs,
    limit_bytes: limit,
    predicted_bytes: predicted,
    video_bitrate: video,
    audio_bitrate: req.audio_bitrate,
    output,
    fits_limit: limit === null || predicted <= limit,
    estimated_ms: req.keyframe_copy ? Math.round(START_MS + seconds * COPY_MS_PER_SECOND) : estimateMs(req, req.edits, kept, output, exportMs, encoding.codec),
  });

  if (req.keyframe_copy) {
    const predicted = Math.max(Math.round(req.source_bytes * (keptTotal / req.source_duration_ms)), 1);
    const source: OutputFormat = { width: req.source_width, height: req.source_height, fps: req.source_fps, below_quality_floor: false };
    return plan(source, Math.trunc(sourceVideoBps), predicted);
  }

  const cropWidthPx = req.edits.crop_9x16 === null ? req.source_width : cropArea(req.source_width, req.source_height, req.edits.crop_9x16).width;
  const keptVideoBps = Math.min(Math.round((sourceVideoBps * cropWidthPx) / req.source_width), U32_MAX);
  const [width, height, fps] = cappedSource(req.target, cropWidthPx, req.source_height, req.source_fps);
  const sourceOutput: OutputFormat = { width, height, fps, below_quality_floor: false };

  if (limit === null) {
    const streamBytes = ((keptVideoBps + req.audio_bitrate) * seconds) / 8;
    const predicted = Math.round(streamBytes + seconds * MP4_OVERHEAD_BYTES_PER_SECOND);
    return plan(sourceOutput, keptVideoBps, Math.max(predicted, 1));
  }

  const budget = videoBitrate(limit, Math.ceil(exportMs / 1000), req.audio_bitrate);
  if (budget === null) {
    return plan(pickOutput(width, height, 1, fps, encoding), null, Math.round((req.audio_bitrate * seconds) / 8));
  }
  const videoBps = keptVideoBps > 0 ? Math.min(budget, keptVideoBps) : budget;
  const output = videoBps < budget ? sourceOutput : pickOutput(width, height, videoBps, fps, encoding);
  const streamBytes = ((videoBps + req.audio_bitrate) * seconds) / 8;
  return plan(output, videoBps, Math.round(streamBytes + seconds * MP4_OVERHEAD_BYTES_PER_SECOND));
}

/**
 * Cut points of a keyframe copy (fn8_export::snap_segments with the 1 s GOP of
 * fn8 clips): each start moves down and each end moves up to whole seconds,
 * the last end stays inside the clip, and segments that then touch join.
 */
export function snapSegments(segments: Segment[], durationMs: number): Segment[] {
  const snapped: Segment[] = [];
  for (const s of segments) {
    const start = Math.min(Math.floor(s.start_ms / 1000) * 1000, durationMs);
    const end = Math.min(Math.ceil(s.end_ms / 1000) * 1000, durationMs);
    const last = snapped[snapped.length - 1];
    if (last && start <= last.end_ms) last.end_ms = Math.max(last.end_ms, end);
    else snapped.push({ start_ms: start, end_ms: end });
  }
  return snapped;
}
