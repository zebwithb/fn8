// TypeScript port of fn8_types::budget and fn8_export::plan_source (the rules
// of fn8_ui::predict_export_budget, with the planned source of the edits).
// Only the browser mock backend predicts with it: the Tauri app asks Rust. The
// contract test checks it against predictions that Rust wrote. The editor uses
// the segment helpers.

import { cropWidth, keptSegments, outputMs, validateEdits } from "./edits";
import type { EncodeProfile, ExportPrediction, ExportPredictionRequest, ExportTarget, OutputFormat, Segment, Status, VideoCodec } from "./types";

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

/** The error of fn8_export::validate_segments, or `null`. */
function segmentError(segments: Segment[], durationMs: number): string | null {
  if (segments.length === 0) return "no segment to keep";
  let previousEnd = 0;
  for (const s of segments) {
    if (s.end_ms <= s.start_ms) return "a segment ends before it starts";
    if (s.start_ms < previousEnd) return "segments overlap or are out of order";
    if (s.end_ms > durationMs) return "a segment ends after the clip";
    previousEnd = s.end_ms;
  }
  return null;
}

/** Summed length of the segments in milliseconds. */
export function keptMs(segments: Segment[]): number {
  return segments.reduce((sum, s) => sum + s.end_ms - s.start_ms, 0);
}

/**
 * fn8_ui::planned_source: the source and the kept ranges that the size rules get. With edits,
 * a part at another speed than 1x makes one range of the export length on a source with the
 * same bitrate, and the crop a source of the crop width with the same bits per pixel.
 */
function plannedSource(req: ExportPredictionRequest): { width: number; height: number; fps: number; durationMs: number; bytes: number; segments: Segment[] } {
  const source = { width: req.source_width, height: req.source_height, fps: req.source_fps, durationMs: req.source_duration_ms, bytes: req.source_bytes };
  const edits = req.edits;
  if (!edits) return { ...source, segments: req.segments };
  const invalid = validateEdits(edits, req.source_duration_ms);
  if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
  const width = edits.crop_9x16 === null ? req.source_width : cropWidth(req.source_width, req.source_height);
  const kept = keptSegments(edits);
  const atNormalSpeed = kept.every((s) => s.speed === "1x");
  const output = outputMs(edits);
  const durationMs = atNormalSpeed ? req.source_duration_ms : Math.max(req.source_duration_ms, output);
  const segments = atNormalSpeed ? kept.map(({ start_ms, end_ms }) => ({ start_ms, end_ms })) : [{ start_ms: 0, end_ms: output }];
  const scale = (durationMs / req.source_duration_ms) * (width / req.source_width);
  return { ...source, width, durationMs, bytes: Math.round(req.source_bytes * scale), segments };
}

/**
 * Predicted size and output format of a re-encode with `encoding`. Throws on
 * invalid input. Default: `Fluid` with AV1, the default profile of the config.
 */
export function predictExport(req: ExportPredictionRequest, encoding: Encoding = profileEncoding("fluid", true)): ExportPrediction {
  const source = plannedSource(req);
  if (source.width === 0 || source.height === 0 || source.fps === 0) {
    throw new Error("invalid input: source dimensions and fps must be greater than zero");
  }
  if (source.durationMs === 0) throw new Error("invalid input: source duration must be greater than zero");
  const invalid = segmentError(source.segments, source.durationMs);
  if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
  const limit = targetLimit(req.target);
  if (limit === 0) throw new Error("invalid input: size limit must be greater than zero");

  const durationMs = keptMs(source.segments);
  const seconds = durationMs / 1000;
  const [width, height, fps] = cappedSource(req.target, source.width, source.height, source.fps);
  const sourceTotalBps = (source.bytes * 8 * 1000) / source.durationMs;
  const sourceVideoBps = Math.trunc(Math.min(Math.max(sourceTotalBps - req.audio_bitrate, 0), U32_MAX));
  const sourceOutput: OutputFormat = { width, height, fps, below_quality_floor: false };
  const base = { target: req.target, duration_ms: durationMs, audio_bitrate: req.audio_bitrate };

  if (limit === null) {
    return {
      ...base,
      limit_bytes: null,
      predicted_bytes: Math.max(Math.round(source.bytes * (durationMs / source.durationMs)), 1),
      video_bitrate: sourceVideoBps,
      output: sourceOutput,
      fits_limit: true,
      keyframe_copy_only: true,
    };
  }

  const budget = videoBitrate(limit, Math.ceil(durationMs / 1000), req.audio_bitrate);
  if (budget === null) {
    return {
      ...base,
      limit_bytes: limit,
      predicted_bytes: Math.round((req.audio_bitrate * seconds) / 8),
      video_bitrate: null,
      output: pickOutput(width, height, 1, fps, encoding),
      fits_limit: false,
      keyframe_copy_only: false,
    };
  }
  const videoBps = sourceVideoBps > 0 ? Math.min(budget, sourceVideoBps) : budget;
  const output =
    videoBps < budget ? sourceOutput : pickOutput(width, height, videoBps, fps, encoding);
  const streamBytes = ((videoBps + req.audio_bitrate) * seconds) / 8;
  const predicted = Math.round(streamBytes + seconds * 1000);
  return {
    ...base,
    limit_bytes: limit,
    predicted_bytes: predicted,
    video_bitrate: videoBps,
    output,
    fits_limit: predicted <= limit,
    keyframe_copy_only: false,
  };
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
