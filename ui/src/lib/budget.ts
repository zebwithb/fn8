// TypeScript port of fn8_types::budget, fn8_types::config::Config::clip_encode and
// fn8_export::plan_source (the rules of fn8_ui::predict_export_budget). Only the browser
// mock backend predicts with it: the Tauri app asks Rust. The contract test checks it
// against predictions that Rust wrote (also with a fixed resolution and Advanced settings).
// The editor and the settings use `snapSegments`, `targetLimit` and `clipEncode`.

import { cropArea, isCutsOnly, type KeptSegment, keptSegments, outputMs, speedOutputMs, validateEdits } from "./edits";
import { COPY_NEEDS_REENCODE } from "./format";
import type {
  AdvancedConfig,
  ClipEdits,
  Config,
  EncodeProfile,
  EncoderSpeed,
  ExportPrediction,
  ExportPredictionRequest,
  ExportTarget,
  OutputFormat,
  Resolution,
  Segment,
  Status,
  VideoCodec,
} from "./types";

/** Discord free upload limit. 1 MB = 1,000,000 bytes. */
export const DISCORD_FREE_LIMIT_BYTES = 20_000_000;
/** Discord Nitro Basic upload limit. */
export const DISCORD_NITRO_BASIC_LIMIT_BYTES = 50_000_000;
/** The highest limit without Advanced mode (fn8_types::config::NORMAL_MAX_LIMIT_BYTES). */
export const NORMAL_MAX_LIMIT_BYTES = DISCORD_NITRO_BASIC_LIMIT_BYTES;
/** The highest frame rate without Advanced mode. */
export const NORMAL_MAX_FPS = 60;
/** The highest frame rate fn8 records or exports. */
export const MAX_FPS = 240;
/** The audio bitrate without Advanced mode, and the default of `audio.bitrate` (fn8_types::budget::DEFAULT_AUDIO_BITRATE). */
export const DEFAULT_AUDIO_BITRATE = 256_000;
/** The most bits per pixel of the `Limit` size mode (fn8_types::budget::MAX_BITS_PER_PIXEL). */
export const MAX_BITS_PER_PIXEL = 0.2;
const SIZE_MARGIN = 0.95;
/** Quality floors in bits per pixel (fn8_types::budget::min_bits_per_pixel). */
export const MIN_BITS_PER_PIXEL: Record<VideoCodec, number> = { h264: 0.05, av1: 0.035 };
/** Part of `Status.encoder` when the GPU has no AV1 encoder (fn8_types::budget::NO_AV1_MARK). */
export const NO_AV1_MARK = "(no AV1)";
const HEIGHT_LADDER = [2160, 1440, 1080, 900, 720];
const U32_MAX = 4_294_967_295;
/** About 1 KB/s of MP4 overhead (fn8_export plan.rs). */
const MP4_OVERHEAD_BYTES_PER_SECOND = 1000;
/** A lower audio bitrate re-encodes the sound only below this part of the source bitrate. */
const AUDIO_KEEP_FACTOR = 0.9;
/** The constant quality estimate of fn8_export: bits per pixel at quality 80, and the points that double it. */
const QUALITY_BPP_AT_80 = 0.1;
const QUALITY_POINTS_PER_DOUBLE = 6 / 0.35;

// The export time model of fn8_export plan.rs (measured on an RTX 4070). Decode and encode
// run on 2 threads, so the slower of the 2 counts. The prediction does not know the source
// codec (decode as H.264).
const START_MS = 300;
const DECODE_MS_PER_MPIXEL = 0.45;
const ENCODE_MS_PER_MPIXEL: Record<VideoCodec, Record<EncoderSpeed, number>> = {
  h264: { fast: 0.5, balanced: 0.7, slow: 1.5 },
  av1: { fast: 0.45, balanced: 0.62, slow: 1.35 },
};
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

/** fn8_types::budget::OutputRule */
export interface OutputRule {
  max_fps: number;
  resolution: Resolution;
  /** `null`: the floor of the codec. */
  min_bits_per_pixel: number | null;
}

/** fn8_types::config::SizeRule */
export type SizeRule = { kind: "limit"; bytes: number } | { kind: "bitrate"; bps: number } | { kind: "quality"; quality: number };

/** fn8_types::config::ClipEncode, the settings in effect after the Advanced rule. */
export interface ClipEncode {
  size: SizeRule;
  rule: OutputRule;
  audio_bitrate: number;
  speed: EncoderSpeed;
  gpu: string | null;
}

/** fn8_export::ExportSettings: the part of `ClipEncode` that an export uses. */
export interface ExportSettings {
  rule: OutputRule;
  audio_bitrate: number;
  speed: EncoderSpeed;
}

/** fn8_types::config::AdvancedConfig::default. */
export const DEFAULT_ADVANCED: AdvancedConfig = {
  enabled: false,
  size_mode: "limit",
  video_bitrate: 20_000_000,
  quality: 80,
  min_bits_per_pixel: null,
  encoder_speed: "balanced",
  gpu: null,
};

/** The settings of the default config. */
export const DEFAULT_SETTINGS: ExportSettings = {
  rule: { max_fps: NORMAL_MAX_FPS, resolution: "auto", min_bits_per_pixel: null },
  audio_bitrate: DEFAULT_AUDIO_BITRATE,
  speed: "balanced",
};

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);

/**
 * fn8_types::config::Config::clip_encode. With Advanced off, each advanced field has its
 * default, the limit is at most 50 MB, the frame rate at most 60 and the audio 256 kbps.
 */
export function clipEncode(config: Config): ClipEncode {
  const on = config.advanced.enabled;
  const advanced = on ? config.advanced : DEFAULT_ADVANCED;
  const size: SizeRule =
    advanced.size_mode === "bitrate"
      ? { kind: "bitrate", bps: Math.max(advanced.video_bitrate, 1) }
      : advanced.size_mode === "quality"
        ? { kind: "quality", quality: clamp(advanced.quality, 1, 100) }
        : { kind: "limit", bytes: clamp(config.clip.limit_bytes, 1, on ? Number.MAX_SAFE_INTEGER : NORMAL_MAX_LIMIT_BYTES) };
  return {
    size,
    rule: {
      max_fps: clamp(config.capture.max_fps, 1, on ? MAX_FPS : NORMAL_MAX_FPS),
      resolution: config.clip.resolution,
      min_bits_per_pixel: advanced.min_bits_per_pixel,
    },
    audio_bitrate: on ? config.audio.bitrate : DEFAULT_AUDIO_BITRATE,
    speed: advanced.encoder_speed,
    gpu: advanced.gpu,
  };
}

/** fn8_export::ExportSettings::from(&config.clip_encode()). */
export function exportSettings(config: Config): ExportSettings {
  const { rule, audio_bitrate, speed } = clipEncode(config);
  return { rule, audio_bitrate, speed };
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

/** fn8_types::budget::Resolution::height: the fixed output height, or `null` for Auto. */
export function resolutionHeight(resolution: Resolution): number | null {
  return resolution === "auto" ? null : Number(resolution.slice(0, -1));
}

/** The resolution of the field `Resolution` (`max_height` of a Custom target). */
function fixedResolution(height: number | null): Resolution {
  return height === 720 || height === 1080 || height === 1440 || height === 2160 ? (`${height}p` as Resolution) : "auto";
}

/** Byte limit of a target. `null` for a target without one: Original, Bitrate, Quality. */
export function targetLimit(target: ExportTarget): number | null {
  switch (target.kind) {
    case "original":
    case "bitrate":
    case "quality":
      return null;
    case "fit_20mb":
      return DISCORD_FREE_LIMIT_BYTES;
    case "fit_50mb":
      return DISCORD_NITRO_BASIC_LIMIT_BYTES;
    case "custom":
      return target.limit_bytes;
  }
}

/** The target of the engine (fn8_ui::ExportTarget::to_export). */
type EngineTarget =
  | { kind: "original" }
  | { kind: "fit"; limit: number; max_height: number | null; max_fps: number | null }
  | { kind: "bitrate"; bps: number }
  | { kind: "quality"; quality: number };

/**
 * fn8_ui::ExportTarget::to_export: the target of the engine, and the settings with the fields
 * `Resolution` and `FPS` of a Custom, Bitrate or Quality target.
 */
function toEngine(target: ExportTarget, settings: ExportSettings): [EngineTarget, ExportSettings] {
  const fit = (limit: number, max_height: number | null = null, max_fps: number | null = null): EngineTarget => ({ kind: "fit", limit, max_height, max_fps });
  switch (target.kind) {
    case "original":
      return [{ kind: "original" }, settings];
    case "fit_20mb":
      return [fit(DISCORD_FREE_LIMIT_BYTES), settings];
    case "fit_50mb":
      return [fit(DISCORD_NITRO_BASIC_LIMIT_BYTES), settings];
  }
  const rule: OutputRule = {
    ...settings.rule,
    resolution: fixedResolution(target.max_height),
    max_fps: target.max_fps === null ? settings.rule.max_fps : clamp(target.max_fps, 1, MAX_FPS),
  };
  const fields = { ...settings, rule };
  switch (target.kind) {
    case "custom":
      return [fit(target.limit_bytes, target.max_height, target.max_fps), fields];
    case "bitrate":
      return [{ kind: "bitrate", bps: target.video_bitrate }, fields];
    case "quality":
      return [{ kind: "quality", quality: target.quality }, fields];
  }
}

/** fn8_types::budget::video_bitrate: the video bitrate that fits `limitBytes` for `clipSeconds`, or `null`. */
export function videoBitrate(limitBytes: number, clipSeconds: number, audioBitrate: number): number | null {
  if (clipSeconds === 0) return null;
  const video = (limitBytes * 8 * SIZE_MARGIN) / clipSeconds - audioBitrate;
  return video < 1 ? null : Math.floor(Math.min(video, U32_MAX));
}

function scaledWidth(sourceWidth: number, sourceHeight: number, height: number): number {
  const exact = (sourceWidth * height) / sourceHeight;
  return Math.max(Math.round(exact / 2) * 2, 2);
}

/** fn8_types::budget::pick_output. A bitrate of `U32_MAX`: constant quality. */
export function pickOutput(sourceWidth: number, sourceHeight: number, bitrate: number, rule: OutputRule, encoding: Encoding): OutputFormat {
  const floor = rule.min_bits_per_pixel ?? MIN_BITS_PER_PIXEL[encoding.codec];
  const maxFps = Math.max(rule.max_fps, 1);
  const fixed = resolutionHeight(rule.resolution);
  if (fixed !== null) {
    const height = Math.min(fixed, sourceHeight);
    const width = scaledWidth(sourceWidth, sourceHeight, height);
    return { width, height, fps: maxFps, below_quality_floor: bitrate / (width * height * maxFps) < floor };
  }
  const heights = HEIGHT_LADDER.filter((h) => h <= sourceHeight);
  if (heights.length === 0 || sourceHeight > heights[0]) heights.unshift(sourceHeight);
  const rates = maxFps > 30 ? [maxFps, 30] : [maxFps];
  const candidates: [number, number][] =
    encoding.order === "frame_rate"
      ? rates.flatMap((fps) => heights.map((height): [number, number] => [height, fps]))
      : heights.flatMap((height) => rates.map((fps): [number, number] => [height, fps]));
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

/** fn8_types::budget::capped_bitrate: at most 0.2 bits per pixel of `output`. */
export function cappedBitrate(bitrate: number, output: OutputFormat): number {
  return Math.min(bitrate, Math.floor(Math.min(MAX_BITS_PER_PIXEL * output.width * output.height * output.fps, U32_MAX)));
}

/** fn8_export quality_bitrate: the average bitrate of constant quality `quality` at `output`. */
function qualityBitrate(quality: number, output: OutputFormat): number {
  const bpp = QUALITY_BPP_AT_80 * 2 ** ((quality - 80) / QUALITY_POINTS_PER_DOUBLE);
  return clamp(Math.round(bpp * output.width * output.height * output.fps), 1, U32_MAX);
}

/** fn8_export audio_bitrate: never above the source, lower only when clearly lower. */
function audioBitrate(sourceBps: number, wanted: number): number {
  return sourceBps === 0 || wanted >= sourceBps * AUDIO_KEEP_FACTOR ? sourceBps : Math.max(wanted, 1);
}

/** The source format that a Fit target permits: a Custom target can lower the height and the frame rate. */
function cappedSource(target: EngineTarget, width: number, height: number, fps: number): [number, number, number] {
  if (target.kind !== "fit") return [width, height, fps];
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
function estimateMs(req: ExportPredictionRequest, edits: ClipEdits, kept: KeptSegment[], output: OutputFormat, exportMs: number, codec: VideoCodec, speed: EncoderSpeed): number {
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
  const encode = outFrames * outMpixel * ENCODE_MS_PER_MPIXEL[codec][speed] + textFrames * outMpixel * TEXT_MS_PER_MPIXEL;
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
 * fn8_export::plan_source with `encoding` and `settings` (the settings of the config,
 * `exportSettings`): the predicted size, output format, export length and export time of the
 * edits of `req`. Throws on invalid input, and with `COPY_NEEDS_REENCODE` for a keyframe copy
 * of edits that need a re-encode. Default: `Fluid` with AV1 and the default settings.
 */
export function predictExport(req: ExportPredictionRequest, encoding: Encoding = profileEncoding("fluid", true), settings: ExportSettings = DEFAULT_SETTINGS): ExportPrediction {
  if (req.source_width === 0 || req.source_height === 0 || req.source_fps === 0) {
    throw new Error("invalid input: source dimensions and fps must be greater than zero");
  }
  if (req.source_duration_ms === 0) throw new Error("invalid input: source duration must be greater than zero");
  const invalid = validateEdits(req.edits, req.source_duration_ms);
  if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
  const [target, fields] = toEngine(req.target, settings);
  if (target.kind === "fit" && target.limit === 0) throw new Error("invalid input: size limit must be greater than zero");
  if (target.kind === "bitrate" && target.bps === 0) throw new Error("invalid input: video bitrate must be greater than zero");
  if (target.kind === "quality" && !(target.quality >= 1 && target.quality <= 100)) throw new Error("invalid input: quality must be 1 to 100");
  if (req.keyframe_copy && !isCutsOnly(req.edits)) throw new Error(COPY_NEEDS_REENCODE);
  const limit = target.kind === "fit" ? target.limit : null;

  const kept = keptSegments(req.edits);
  const keptTotal = keptMs(req.keyframe_copy ? snapSegments(kept, req.source_duration_ms) : kept);
  const exportMs = req.keyframe_copy ? keptTotal : outputMs(req.edits);
  const seconds = exportMs / 1000;
  const sourceTotalBps = (req.source_bytes * 8 * 1000) / req.source_duration_ms;
  const sourceVideoBps = clamp(sourceTotalBps - req.audio_bitrate, 0, U32_MAX);
  const audioBps = req.keyframe_copy ? req.audio_bitrate : audioBitrate(req.audio_bitrate, fields.audio_bitrate);
  const plan = (output: OutputFormat, video: number | null, predicted: number): ExportPrediction => ({
    target: req.target,
    output_ms: exportMs,
    limit_bytes: limit,
    predicted_bytes: predicted,
    video_bitrate: video,
    audio_bitrate: audioBps,
    output,
    fits_limit: limit === null || predicted <= limit,
    estimated_ms: req.keyframe_copy
      ? Math.round(START_MS + seconds * COPY_MS_PER_SECOND)
      : estimateMs(req, req.edits, kept, output, exportMs, encoding.codec, fields.speed),
  });

  if (req.keyframe_copy) {
    const predicted = Math.max(Math.round(req.source_bytes * (keptTotal / req.source_duration_ms)), 1);
    const source: OutputFormat = { width: req.source_width, height: req.source_height, fps: req.source_fps, below_quality_floor: false };
    return plan(source, Math.trunc(sourceVideoBps), predicted);
  }

  const cropWidthPx = req.edits.crop_9x16 === null ? req.source_width : cropArea(req.source_width, req.source_height, req.edits.crop_9x16).width;
  const keptVideoBps = Math.round((sourceVideoBps * cropWidthPx) / req.source_width);
  const [width, height, fps] = cappedSource(target, cropWidthPx, req.source_height, req.source_fps);
  const rule: OutputRule = { ...fields.rule, max_fps: Math.min(fps, Math.max(fields.rule.max_fps, 1)) };
  const sourceOutput: OutputFormat = { width, height, fps: rule.max_fps, below_quality_floor: false };
  const predict = (videoBps: number) => Math.max(Math.round(((videoBps + audioBps) * seconds) / 8 + seconds * MP4_OVERHEAD_BYTES_PER_SECOND), 1);

  switch (target.kind) {
    case "original":
      return plan({ ...sourceOutput, fps }, keptVideoBps, predict(keptVideoBps));
    case "bitrate":
      return plan(pickOutput(width, height, target.bps, rule, encoding), target.bps, predict(target.bps));
    case "quality": {
      const output = pickOutput(width, height, U32_MAX, rule, encoding);
      const estimate = qualityBitrate(target.quality, output);
      return plan(output, estimate, predict(estimate));
    }
    case "fit": {
      const budget = videoBitrate(target.limit, Math.ceil(exportMs / 1000), audioBps);
      if (budget === null) {
        return plan(pickOutput(width, height, 1, rule, encoding), null, Math.round((audioBps * seconds) / 8));
      }
      const fitted = keptVideoBps > 0 ? Math.min(budget, keptVideoBps) : budget;
      const output = rule.resolution === "auto" && fitted < budget ? sourceOutput : pickOutput(width, height, fitted, rule, encoding);
      const videoBps = target.limit > NORMAL_MAX_LIMIT_BYTES ? cappedBitrate(fitted, output) : fitted;
      return plan(output, videoBps, predict(videoBps));
    }
  }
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
