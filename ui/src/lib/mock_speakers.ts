// The invented speaker data of the browser mock (WP-U12, design/v2/spec.md section 22.2): the clip
// `Team wipe` with 7 speakers, the old clip `Widow 4k` with 3 speakers of its `Mix` track, the
// lines of a clip with no `Discord` track, the voices that the mock remembers, and the voice
// split of the mock model. The user is Sam, the friends are invented.

import { spread } from "./mock_subtitles";
import { completeSpeakers, lineSpeaker, newSpeaker, type VoiceBook } from "./speakers";
import type { ClipMeta, FoundSpeaker, ModelState, Speaker, SpeakerSegment, SubtitleLine, Subtitles, Transcript, VoiceInfo, VoiceSplit, VoiceTrack } from "./types";
import speakersFixture from "./fixtures/speakers.json";

/** The voice model of the engine (WP-SB4, measured): the download and the size on the disk. */
export const VOICE_MODEL_DOWNLOAD_BYTES = 36_555_423;
export const VOICE_MODEL_DISK_BYTES = 35_589_892;
export const NO_VOICE_MODEL: ModelState = { state: "none", download_bytes: VOICE_MODEL_DOWNLOAD_BYTES, disk_bytes: VOICE_MODEL_DISK_BYTES };
export const VOICE_MODEL_READY: ModelState = { state: "ready", disk_bytes: VOICE_MODEL_DISK_BYTES };

/** The voices of the engine fixture: the owner, Jonas, Kai, Lena and Mira. */
export const MOCK_VOICES = speakersFixture.voices as VoiceInfo[];
const voiceId = (name: string) => MOCK_VOICES.find((v) => v.name === name)!.id;

/** A line of the mockups: start s, end s, words, speaker. */
type Spoken = [start: number, end: number, text: string, speaker: number];

/** The clip `Team wipe` (build.py TEAM_LINES): 22 lines of 7 speakers; lines of 2 speakers overlap 5 times. */
const TEAM_LINES: Spoken[] = [
  [0.8, 2.0, "they are coming left", 2],
  [2.4, 3.6, "I have ult ready", 3],
  [3.9, 4.9, "wait for my call", 1],
  [5.2, 6.3, "healer is behind us", 4],
  [5.9, 7.0, "turn around, turn around", 5],
  [7.6, 8.4, "go now", 1],
  [8.6, 10.2, "pull them in, pull them in", 2],
  [9.4, 10.6, "I am going in", 1],
  [10.9, 11.8, "tank is one shot", 6],
  [12.0, 12.8, "got one", 3],
  [12.6, 13.6, "two down", 7],
  [14.0, 15.1, "three, that is three", 2],
  [15.4, 16.2, "one more on point", 5],
  [16.5, 17.4, "four", 1],
  [17.2, 18.6, "he got four, he got four", 4],
  [19.0, 19.9, "last one is top", 6],
  [20.3, 21.2, "got him", 1],
  [21.4, 22.8, "team wipe, no way", 2],
  [22.3, 23.4, "that was all of them", 3],
  [24.0, 24.9, "nice pull", 7],
  [25.4, 26.3, "clip that", 5],
  [26.9, 27.8, "already did", 1],
];
/** The lines (1 to 22) whose speaker the mock split is not sure of. */
const TEAM_UNSURE = [11, 20];
/** `Speaker limit`: the split found 9 voices, and these lines went to the nearest voice. */
const TEAM_LIMIT = [4, 11, 15, 20];

/** The clip `Ninja defuse` (build.py SOLO_LINES): a `Game` and a `Mic` track. */
const SOLO_LINES: Spoken[] = [
  [2.1, 3.0, "one on site", 1],
  [6.4, 7.6, "he does not hear me", 1],
  [11.8, 12.6, "spike is down", 1],
  [17.5, 18.9, "stick it, stick it", 1],
  [24.2, 25.3, "ninja defuse, no way", 1],
];

/** The old clip `Widow 4k` (build.py WIDOW_LINES): one `Mix` track, 3 speakers. */
const WIDOW_LINES: Spoken[] = [
  [1.2, 2.4, "group up first", 2],
  [4.0, 6.2, "their Widow is top left", 3],
  [9.6, 13.4, "they have no shields left, push now, push with me on the left side", 2],
  [15.0, 15.8, "one", 1],
  [16.4, 17.2, "two", 1],
  [18.0, 19.5, "that is three", 1],
  [21.0, 23.2, "four, she got four of them", 2],
  [25.5, 27.0, "that goes in the clip", 1],
];

/** The lines of `spoken` on the track of each speaker (`mix` for an old clip). */
function linesOf(spoken: Spoken[], mix: boolean): SubtitleLine[] {
  return spoken.map(([start, end, text, speaker]) => {
    const track: VoiceTrack = mix ? "mix" : speaker === 1 ? "mic" : "discord";
    const line = spread(Math.round(start * 1000), Math.round(end * 1000), text, track);
    return track === "mic" ? { ...line, speaker } : { ...line, speaker, share: 100 };
  });
}

/** The lines `numbers` (1-based) are not sure, for `why`. */
function unsure(lines: SubtitleLine[], numbers: number[], why: "share" | "limit"): SubtitleLine[] {
  return lines.map((line, index) => (numbers.includes(index + 1) ? { ...line, unsure: why, share: why === "share" ? 60 : line.share } : line));
}

/** A speaker of the split with its voice: `voice` is the name of a stored voice that the split recognized. */
function speaker(number: number, source: VoiceTrack, name?: string, recognized = false): Speaker {
  const made: Speaker = { ...newSpeaker(number, source), found: [number] };
  if (name === undefined) return made;
  const id = voiceId(name);
  return { ...made, name, voice: id, recognized, color: recognized ? MOCK_VOICES.find((v) => v.id === id)!.color : made.color };
}

/** The voice split that gave `lines` with `speakers`: the speech segments of each speaker (each line ends 0.3 s after its last word). */
function splitOf(lines: SubtitleLine[], speakers: Speaker[], voicesFound: number): VoiceSplit {
  const segments: SpeakerSegment[] = lines.map((line) => ({ start_ms: line.start_ms, end_ms: Math.max(line.start_ms + 200, line.end_ms - 300), speaker: lineSpeaker(line) }));
  const found: FoundSpeaker[] = speakers.map((s) => {
    const speech_ms = segments.filter((seg) => seg.speaker === s.number).reduce((sum, seg) => sum + seg.end_ms - seg.start_ms, 0);
    const recognized = s.recognized && s.voice !== undefined ? MOCK_VOICES.find((v) => v.id === s.voice) : undefined;
    const print = Array.from({ length: 16 }, (_, i) => (i === s.number ? 1 : 0));
    return recognized
      ? { number: s.number, track: s.source, speech_ms, print, voice: { id: recognized.id, name: recognized.name, color: recognized.color, similarity: 82 } }
      : { number: s.number, track: s.source, speech_ms, print };
  });
  return { voices_found: voicesFound, speakers: found, segments };
}

/** The subtitles and the transcript of one clip of a scenario. */
export interface SpeakerSeed {
  subtitles: Subtitles;
  transcript: Transcript;
}

const STYLE = { kind: "line", size: "m", font: "Cascadia Mono", color: "#FFFFFF", highlight: "#FFE600", position: null } as const;

/** `Team wipe` with its 7 speakers. `limit`: the split found 9 voices. `pop`: the style Word pop with Impact. */
export function teamSeed(limit: boolean, pop: boolean): SpeakerSeed {
  const speakers = [speaker(1, "mic"), speaker(2, "discord", "Mira", true), speaker(3, "discord", "Jonas", true), speaker(4, "discord"), speaker(5, "discord", "Kai"), speaker(6, "discord"), speaker(7, "discord")];
  const lines = limit ? unsure(linesOf(TEAM_LINES, false), TEAM_LIMIT, "limit") : unsure(linesOf(TEAM_LINES, false), TEAM_UNSURE, "share");
  const style = pop ? { ...STYLE, kind: "pop" as const, font: "Impact" } : { ...STYLE };
  return { subtitles: { style, lines, speakers }, transcript: { lines, tracks: ["mic", "discord"], split: splitOf(lines, speakers, limit ? 9 : 6) } };
}

/** `Ninja defuse`: 1 speaker, the owner of the `Mic` track. */
export function soloSeed(): SpeakerSeed {
  const lines = linesOf(SOLO_LINES, false);
  const speakers = [speaker(1, "mic")];
  return { subtitles: { style: { ...STYLE }, lines, speakers }, transcript: { lines, tracks: ["mic"], split: splitOf(lines, speakers, 0) } };
}

/** `Widow 4k`: the split ran on the `Mix` track and recognized the voice of the owner (speaker 1). */
export function widowSeed(): SpeakerSeed {
  const lines = unsure(linesOf(WIDOW_LINES, true), [2], "share");
  const owner: Speaker = { ...newSpeaker(1, "mix"), name: "You", voice: "own", recognized: true, found: [1] };
  const speakers = [owner, speaker(2, "mix"), speaker(3, "mix")];
  return { subtitles: { style: { ...STYLE }, lines, speakers }, transcript: { lines, tracks: ["mix"], split: splitOf(lines, speakers, 3) } };
}

/**
 * The voice split of the mock model (fn8_subtitles::split_clip, as the mock answers it): each
 * line of the `Mic` track is the owner, and the `Discord` (or `Mix`) track has 1 voice. The
 * owner of the edits keeps its name, its color and its hidden state.
 */
export function mockSplit(subtitles: Subtitles, tracks: VoiceTrack[]): { subtitles: Subtitles; split: VoiceSplit } {
  const voice = tracks.includes("discord") ? 2 : 1;
  const lines = subtitles.lines.map((line) => {
    const { unsure: _unsure, ...rest } = line;
    return line.track === "mic" ? { ...rest, speaker: 1 } : { ...rest, speaker: voice, share: 100 };
  });
  const owner = subtitles.speakers?.find((s) => s.number === 1 && s.source === "mic");
  const speakers: Speaker[] = [];
  if (lines.some((l) => l.track === "mic")) speakers.push(owner ? { ...owner, found: [1] } : speaker(1, "mic"));
  if (lines.some((l) => l.track !== "mic")) speakers.push(speaker(voice, tracks.includes("discord") ? "discord" : "mix"));
  const next = completeSpeakers({ ...subtitles, lines, speakers });
  return { subtitles: next, split: splitOf(next.lines, speakers, lines.some((l) => l.track !== "mic") ? 1 : 0) };
}

/** A clip of a scenario: `Team wipe` (Overwatch 2, 30 s, 18.6 MB) in the folder `root`. */
export function teamClip(root: string): ClipMeta {
  return {
    path: `${root}\\Overwatch 2\\Overwatch 2 2026-12-05 21-14-08.mp4`,
    game: "Overwatch 2",
    created_unix_ms: Date.UTC(2026, 11, 5, 20, 14, 8),
    duration_ms: 30_000,
    bytes: 18_600_000,
    limit_bytes: 20_000_000,
    width: 1600,
    height: 900,
    fps: 60,
    favorite: false,
    title: "Team wipe",
    tracks: [
      { id: "game", title: "Game", channels: 2 },
      { id: "discord", title: "Discord", channels: 2 },
      { id: "mic", title: "Mic", channels: 1 },
    ],
    bookmarks: [],
    edited: null,
    last_target: null,
  };
}

/** A voice ID as the engine makes it from a name: `v` and 12 hex digits (the mock hashes with FNV-1a, not SHA-256). */
function newVoiceId(name: string): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(name.trim().toLowerCase())) hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
  return `v${hash.toString(16).padStart(16, "0").slice(0, 12)}`;
}

/**
 * The voices of the mock for `applySpeakerChange` (fn8_subtitles::VoiceStore): `voices` is the
 * list that a new voice joins; `transcript` has the voice prints of the clip; `owner` gets a
 * rename of the owner.
 */
export function mockVoiceBook(voices: VoiceInfo[], transcript: Transcript | null, remember: boolean, owner: (name: string) => void): VoiceBook {
  return {
    remember,
    voiceFor(name, color) {
      const found = voices.find((v) => !v.own && v.name.toLowerCase() === name.trim().toLowerCase());
      if (found) return found.id;
      const base = newVoiceId(name);
      let id = base;
      for (let n = 2; voices.some((v) => v.id === id); n += 1) id = `${base}-${n}`;
      voices.push({ id, name: name.trim(), color, own: false, clips: 0, last_unix_ms: 0 });
      return id;
    },
    nameOf: (id) => voices.find((v) => v.id === id)?.name,
    hasPrint: (found) => (transcript?.split?.speakers ?? []).some((f) => found.includes(f.number) && (f.print?.length ?? 0) > 0),
    renameOwner: owner,
  };
}
