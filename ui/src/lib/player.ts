// The player of the editor (design/v2/spec.md section 6.8 rule 8): the video
// and the sound follow the edits. It skips a removed part, plays each part at its
// speed, and plays the mix of the lanes.
//
// A clip with tracks: the tracks play through Web Audio on the time line of the
// export, and that sound is the clock; the video is muted and follows it.
// An old clip: the video plays its own sound through the `Mix` gain, and the video
// is the clock.
//
// The AudioContext starts on the first Play, never before: no sound stream exists
// until the user plays.

import { StretchCache, limiter, startMix, type MixGraph, type MixLane } from "./audio";
import { SPEED_FACTOR, clipToOutput, isKept, keptSegments, outputMs, outputToClip, partIndexAt } from "./edits";
import type { ClipEdits } from "./types";

/** The video seeks again when it is this far from the sound. */
const DRIFT_MS = 120;
/** Sources start this much after the call, so the first samples are not late. */
const LEAD_S = 0.05;

/** The lanes of a clip: tracks with decoded sound, or the `Mix` lane of an old clip. */
export type PlayerLanes = { kind: "tracks"; lanes: MixLane[] } | { kind: "mix"; gainDb: number; muted: boolean };

export class Player {
  private context: AudioContext | null = null;
  private master: GainNode | null = null;
  private input: AudioNode | null = null;
  private mediaGain: GainNode | null = null;
  private graph: MixGraph | null = null;
  private cache = new StretchCache();
  private frame = 0;
  private outStartMs = 0;
  private contextStart = 0;
  private volume = 0.7;
  private silent = false;
  private lastEmitAt = -Infinity;
  private lastEmitMs = Number.NaN;
  private readonly frameIntervalMs: number;
  playing = false;

  constructor(
    private readonly video: HTMLVideoElement,
    private edits: ClipEdits,
    private lanes: PlayerLanes,
    /** The playhead moved while playing. */
    private readonly onTime: (ms: number) => void,
    /** Play started or stopped. */
    private readonly onPlaying: (playing: boolean) => void,
    private readonly makeContext: () => AudioContext = () => new AudioContext(),
    /** Video frame rate used to cap UI playhead/clock updates (at most 1 per video frame). */
    fps = 60,
  ) {
    this.frameIntervalMs = 1000 / Math.max(fps || 60, 1);
  }

  private onVisibility = () => {
    if (typeof document !== "undefined" && document.hidden) this.pause();
  };

  private emitTime(ms: number, now: number, force = false) {
    if (!force) {
      if (now - this.lastEmitAt < this.frameIntervalMs * 0.9) return;
      if (Math.abs(ms - this.lastEmitMs) < 0.5) return;
    }
    this.lastEmitAt = now;
    this.lastEmitMs = ms;
    this.onTime(ms);
  }

  /** Play from clip time `fromMs`. Outside the export, play starts at the first kept part. */
  async play(fromMs: number) {
    const context = (this.context ??= this.makeContext());
    this.connectOutput(context);
    await context.resume();
    const total = outputMs(this.edits);
    let outMs = clipToOutput(this.edits, fromMs);
    if (outMs >= total - 50 || !keptSegments(this.edits).some((s) => fromMs < s.end_ms)) outMs = 0;
    const position = outputToClip(this.edits, outMs);
    if (!position) return;
    this.stopSound();
    this.outStartMs = outMs;
    this.contextStart = context.currentTime + LEAD_S;
    if (this.lanes.kind === "tracks") {
      this.graph = startMix(context, this.lanes.lanes, this.edits, outMs, this.contextStart, this.input!, this.cache);
      this.video.muted = true;
    } else {
      this.connectMedia(context);
      this.video.muted = false;
    }
    this.video.currentTime = position.ms / 1000;
    this.video.playbackRate = SPEED_FACTOR[position.speed];
    this.playing = true;
    this.lastEmitAt = -Infinity;
    this.lastEmitMs = Number.NaN;
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", this.onVisibility);
      document.addEventListener("visibilitychange", this.onVisibility);
    }
    this.onPlaying(true);
    await this.video.play().catch(() => {});
    if (!this.playing) return;
    cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame(this.follow);
  }

  /** Stop the video and the sound. The playhead stays. */
  pause() {
    if (!this.playing) return;
    this.playing = false;
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", this.onVisibility);
    }
    cancelAnimationFrame(this.frame);
    this.stopSound();
    this.video.pause();
    this.onPlaying(false);
  }

  /** New edits. While playing, a change of the time line starts the sound again at the playhead. */
  setEdits(edits: ClipEdits) {
    const timeline = (e: ClipEdits) => JSON.stringify([e.start_ms, e.end_ms, e.parts]);
    const moved = timeline(this.edits) !== timeline(edits);
    this.edits = edits;
    if (this.playing && moved) void this.play(this.video.currentTime * 1000);
  }

  /** New volumes or mutes of the lanes. They apply at once. */
  setLanes(lanes: PlayerLanes) {
    const before = this.lanes;
    const sameBuffers =
      lanes.kind === "tracks" &&
      before.kind === "tracks" &&
      lanes.lanes.length === before.lanes.length &&
      lanes.lanes.every((lane, i) => lane.buffer === before.lanes[i].buffer);
    this.lanes = lanes;
    if (lanes.kind === "tracks") {
      if (!sameBuffers) {
        if (this.playing) void this.play(this.video.currentTime * 1000);
        return;
      }
      lanes.lanes.forEach((lane, index) => this.graph?.setLane(index, lane));
    } else if (this.mediaGain && this.context) {
      this.mediaGain.gain.setValueAtTime(lanes.muted ? 0 : 10 ** (lanes.gainDb / 20), this.context.currentTime);
    }
  }

  /** The volume and the mute of the player itself (the transport row): not the export. */
  setVolume(volume: number, muted: boolean) {
    this.volume = volume;
    this.silent = muted;
    if (this.master && this.context) this.master.gain.setValueAtTime(muted ? 0 : volume, this.context.currentTime);
  }

  /** Stop and close the sound. */
  destroy() {
    this.pause();
    void this.context?.close();
    this.context = null;
  }

  private connectOutput(context: AudioContext) {
    if (this.master) return;
    this.master = new GainNode(context, { gain: this.silent ? 0 : this.volume });
    this.master.connect(context.destination);
    this.input = limiter(context, this.master);
  }

  private connectMedia(context: AudioContext) {
    if (this.mediaGain || this.lanes.kind !== "mix") return;
    this.mediaGain = new GainNode(context, { gain: this.lanes.muted ? 0 : 10 ** (this.lanes.gainDb / 20) });
    this.mediaGain.connect(this.input!);
    context.createMediaElementSource(this.video).connect(this.mediaGain);
  }

  private stopSound() {
    this.graph?.stop();
    this.graph = null;
  }

  private follow = (now: number = performance.now()) => {
    if (!this.playing) return;
    if (this.lanes.kind === "tracks" && this.context) {
      const outMs = this.outStartMs + Math.max(this.context.currentTime - this.contextStart, 0) * 1000;
      const position = outputToClip(this.edits, outMs);
      if (!position) {
        void this.play(this.edits.start_ms);
        return;
      }
      const rate = SPEED_FACTOR[position.speed];
      if (this.video.playbackRate !== rate) this.video.playbackRate = rate;
      if (Math.abs(this.video.currentTime * 1000 - position.ms) > DRIFT_MS) this.video.currentTime = position.ms / 1000;
      this.emitTime(position.ms, now);
    } else {
      const ms = this.video.currentTime * 1000;
      if (!isKept(this.edits, ms)) {
        const next = outputToClip(this.edits, clipToOutput(this.edits, ms));
        if (!next || ms >= this.edits.end_ms) {
          void this.play(this.edits.start_ms);
          return;
        }
        this.video.currentTime = next.ms / 1000;
      }
      const rate = SPEED_FACTOR[this.edits.parts[partIndexAt(this.edits, ms)].speed];
      if (this.video.playbackRate !== rate) this.video.playbackRate = rate;
      this.emitTime(ms, now);
    }
    this.frame = requestAnimationFrame(this.follow);
  };
}
