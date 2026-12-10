// The sound of the player (design/v2/spec.md section 13.4 rule 10): the tracks
// of a clip play through Web Audio with the volume and mute of each lane, on the
// time line of the export (removed parts skipped, each part at its speed with its
// pitch kept). The same graph renders in an OfflineAudioContext for the tests.

import { SPEED_FACTOR, outputSegments, type OutputSegment } from "./edits";
import type { ClipEdits, TrackAudio } from "./types";

const LITTLE_ENDIAN = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;

/**
 * Reads the bytes of the command `decode_track` (fn8_ui::TrackAudio::to_bytes). `gainDb` is the gain
 * of this track in the saved mix (`fn8_gain_db`): the gain of the mix, and with `Balance` also the gain of the track.
 */
export function parseTrackAudio(bytes: ArrayBuffer): TrackAudio {
  const view = new DataView(bytes);
  const header = 24;
  const count = Math.max(0, Math.floor((bytes.byteLength - header) / 4));
  let samples: Float32Array;
  if (LITTLE_ENDIAN) {
    // `header` is 24 (4-byte aligned), so a zero-copy view reads the little-endian f32 payload directly.
    samples = new Float32Array(bytes, header, count);
  } else {
    samples = new Float32Array(count);
    for (let i = 0; i < count; i += 1) samples[i] = view.getFloat32(header + i * 4, true);
  }
  return {
    sampleRate: view.getUint32(0, true),
    channels: view.getUint32(4, true),
    startMs: view.getFloat64(8, true),
    gainDb: view.getFloat64(16, true),
    samples,
  };
}

/** The samples of `audio` as one array for each channel. */
export function deinterleave(audio: TrackAudio): Float32Array<ArrayBuffer>[] {
  const frames = Math.floor(audio.samples.length / audio.channels);
  const out = Array.from({ length: audio.channels }, () => new Float32Array(frames));
  for (let frame = 0; frame < frames; frame += 1) {
    for (let c = 0; c < audio.channels; c += 1) out[c][frame] = audio.samples[frame * audio.channels + c];
  }
  return out;
}

/**
 * Plays `channels` at `speed` with the same pitch (WSOLA: overlap-add of 40 ms windows, each
 * shifted up to 10 ms to fit the window before it). The result is `length / speed` long.
 */
export function stretch(channels: Float32Array[], speed: number, sampleRate: number): Float32Array<ArrayBuffer>[] {
  const length = channels[0]?.length ?? 0;
  const outLength = Math.round(length / speed);
  if (speed === 1 || length === 0) return channels.map((c) => c.slice());
  const window = Math.max(2 * Math.round(sampleRate * 0.02), 8);
  const hop = window / 2;
  const tolerance = Math.round(sampleRate * 0.01);
  const weights = Float32Array.from({ length: window }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / window));
  const mono = new Float32Array(length);
  for (const channel of channels) for (let i = 0; i < length; i += 1) mono[i] += channel[i] / channels.length;
  const out = channels.map(() => new Float32Array(outLength + window));
  const norm = new Float32Array(outLength + window);
  let previous = 0;
  for (let k = 0; k * hop < outLength; k += 1) {
    const nominal = Math.round(k * hop * speed);
    let position = Math.min(nominal, Math.max(length - window, 0));
    if (k > 0) {
      // The window that continues the previous one best: the highest correlation with the
      // samples that follow it.
      const follow = previous + hop;
      let best = -Infinity;
      for (let shift = -tolerance; shift <= tolerance; shift += 2) {
        const at = nominal + shift;
        if (at < 0 || at + window > length || follow + hop > length) continue;
        let score = 0;
        for (let i = 0; i < hop; i += 4) score += mono[at + i] * mono[follow + i];
        if (score > best) {
          best = score;
          position = at;
        }
      }
    }
    const outAt = k * hop;
    for (let i = 0; i < window && position + i < length; i += 1) {
      const weight = weights[i];
      for (let c = 0; c < channels.length; c += 1) out[c][outAt + i] += channels[c][position + i] * weight;
      norm[outAt + i] += weight;
    }
    previous = position;
  }
  return out.map((channel) => {
    for (let i = 0; i < outLength; i += 1) if (norm[i] > 1e-3) channel[i] /= norm[i];
    return channel.subarray(0, outLength);
  });
}

/** One lane of the mix: the sound of a track and its volume. */
export interface MixLane {
  /** The decoded track. */
  buffer: AudioBuffer;
  /** The clip time of the first sample of `buffer`. */
  startMs: number;
  /** The gain of this track in the saved mix (`fn8_gain_db`): the gain of the mix, and with `Balance` also the gain of the track. Applied first. */
  fileGainDb: number;
  gainDb: number;
  muted: boolean;
}

/** An AudioBuffer with the samples of `audio`. */
export function audioBuffer(audio: TrackAudio): AudioBuffer {
  const channels = deinterleave(audio);
  const buffer = new AudioBuffer({ length: Math.max(channels[0]?.length ?? 0, 1), numberOfChannels: audio.channels, sampleRate: audio.sampleRate });
  channels.forEach((data, c) => buffer.copyToChannel(data, c));
  return buffer;
}

/** The linear gain of a lane: the file gain, then the lane volume. 0 when muted. */
export function laneGain(lane: Pick<MixLane, "fileGainDb" | "gainDb" | "muted">): number {
  return lane.muted ? 0 : 10 ** ((lane.fileGainDb + lane.gainDb) / 20);
}

/**
 * Stretched copies of the parts at a speed other than 1x, kept for each lane, so a new start
 * of the player does not compute them again.
 */
export class StretchCache {
  private parts = new WeakMap<AudioBuffer, Map<string, AudioBuffer>>();

  /** The sound of `lane` from clip time `segment.start_ms` to `segment.end_ms` at its speed. */
  get(lane: MixLane, segment: OutputSegment): AudioBuffer {
    const key = `${segment.start_ms} ${segment.end_ms} ${segment.speed}`;
    let parts = this.parts.get(lane.buffer);
    if (!parts) this.parts.set(lane.buffer, (parts = new Map()));
    const known = parts.get(key);
    if (known) return known;
    const { buffer } = lane;
    const rate = buffer.sampleRate;
    const first = Math.round(((segment.start_ms - lane.startMs) * rate) / 1000);
    const length = Math.max(Math.round(((segment.end_ms - segment.start_ms) * rate) / 1000), 1);
    const slices = Array.from({ length: buffer.numberOfChannels }, (_, c) => {
      const slice = new Float32Array(length);
      const data = buffer.getChannelData(c);
      for (let i = 0; i < length; i += 1) {
        const at = first + i;
        if (at >= 0 && at < data.length) slice[i] = data[at];
      }
      return slice;
    });
    const stretched = stretch(slices, SPEED_FACTOR[segment.speed], rate);
    const part = new AudioBuffer({ length: Math.max(stretched[0].length, 1), numberOfChannels: stretched.length, sampleRate: rate });
    stretched.forEach((data, c) => part.copyToChannel(data, c));
    parts.set(key, part);
    return part;
  }
}

/** The running sources of a mix. */
export interface MixGraph {
  /** Stop every source. */
  stop(): void;
  /** Change the volume or the mute of lane `index` at once. */
  setLane(index: number, lane: Pick<MixLane, "fileGainDb" | "gainDb" | "muted">): void;
}

/**
 * The limiter of the export (spec section 13.4 rule 6): the mix stays at or below -1 dBFS.
 * `output` gets the limited mix.
 */
export function limiter(context: BaseAudioContext, output: AudioNode): DynamicsCompressorNode {
  const node = new DynamicsCompressorNode(context, { threshold: -1, knee: 0, ratio: 20, attack: 0.001, release: 0.05 });
  node.connect(output);
  return node;
}

/**
 * Start the lanes on the time line of the export of `edits`, from export time `fromMs`, at
 * context time `when`, into `output`. A part at 1x plays from the track; a part at another
 * speed plays its stretched copy.
 */
export function startMix(
  context: BaseAudioContext,
  lanes: MixLane[],
  edits: ClipEdits,
  fromMs: number,
  when: number,
  output: AudioNode,
  cache: StretchCache,
): MixGraph {
  const sources: AudioBufferSourceNode[] = [];
  const gains = lanes.map((lane) => {
    const gain = new GainNode(context, { gain: laneGain(lane) });
    gain.connect(output);
    return gain;
  });
  const segments = outputSegments(edits).filter((s) => s.out_end_ms > fromMs);
  lanes.forEach((lane, index) => {
    for (const segment of segments) {
      const skipMs = Math.max(fromMs - segment.out_start_ms, 0);
      let at = when + Math.max(segment.out_start_ms - fromMs, 0) / 1000;
      let buffer: AudioBuffer;
      let offset: number;
      let duration: number;
      if (segment.speed === "1x") {
        buffer = lane.buffer;
        offset = (segment.start_ms + skipMs - lane.startMs) / 1000;
        duration = (segment.end_ms - segment.start_ms - skipMs) / 1000;
        if (offset < 0) {
          at -= offset;
          duration += offset;
          offset = 0;
        }
      } else {
        buffer = cache.get(lane, segment);
        offset = skipMs / 1000;
        duration = (segment.out_end_ms - segment.out_start_ms - skipMs) / 1000;
      }
      if (duration <= 0 || offset >= buffer.duration) continue;
      const source = new AudioBufferSourceNode(context, { buffer });
      source.connect(gains[index]);
      source.start(at, offset, Math.min(duration, buffer.duration - offset));
      sources.push(source);
    }
  });
  return {
    stop() {
      for (const source of sources) {
        try {
          source.stop();
        } catch {
          // A source that never started cannot stop. Nothing plays from it.
        }
        source.disconnect();
      }
      for (const gain of gains) gain.disconnect();
    },
    setLane(index, lane) {
      const gain = gains[index];
      if (gain) gain.gain.setValueAtTime(laneGain(lane), context.currentTime);
    },
  };
}
