// The invented subtitle data of the browser mock (WP-U9): the lines of the mockups of
// design/v2/spec.md section 18.2, the transcript of each other clip, and the font list.

import { voicesOf } from "./subtitles";
import type { ClipMeta, FontFamily, SubtitleLine, Transcript, VoiceTrack } from "./types";

/** The model files of Parakeet TDT 0.6B v3 int8 (fn8_subtitles::ModelStore): the download and the size on the disk. */
export const MODEL_DOWNLOAD_BYTES = 487_855_297;
export const MODEL_DISK_BYTES = 671_220_638;

/** The 10 lines of the clip of the mockups (design/v2/build.py): [start s, end s, words, track]. Line 4 has the word times of the mockup: `one` starts at 0:10.05. */
const MOCKUP_LINES: [number, number, string, VoiceTrack][] = [
  [1.5, 2.7, "two pushing B main", "discord"],
  [4.5, 5.4, "one more heaven", "mic"],
  [8.2, 8.8, "on my way", "discord"],
  [9.0, 10.8, "he is low, he is one shot", "mic"],
  [12.3, 13.3, "last one on site", "discord"],
  [18.8, 20.2, "wait wait I got this", "mic"],
  [20.3, 21.8, "no way, no way", "discord"],
  [23.4, 24.6, "that was insane", "mic"],
  [24.9, 25.6, "nice flick", "discord"],
  [27.6, 28.5, "clip that", "mic"],
];
/** The word starts of line 4 in ms. */
const LINE_4_STARTS = [9_000, 9_200, 9_400, 9_700, 9_850, 10_050, 10_350];

/** A line of `text` from `startMs` to `endMs`: the words share the time, each ends 50 ms before the next starts. */
export function spread(startMs: number, endMs: number, text: string, track: VoiceTrack, starts?: number[]): SubtitleLine {
  const texts = text.split(" ");
  const step = (endMs - 200 - startMs) / texts.length;
  const at = starts ?? texts.map((_, i) => Math.round(startMs + i * step));
  const words = texts.map((word, i) => ({ text: word, start_ms: at[i], end_ms: Math.min(i + 1 < texts.length ? at[i + 1] - 50 : endMs - 100, endMs) }));
  return { start_ms: startMs, end_ms: endMs, words, track };
}

/** The lines of the mockups on `voices` (a clip with tracks: `Discord` and `Mic`; an old clip: `Mix`). */
export function mockupLines(voices: VoiceTrack[]): SubtitleLine[] {
  return MOCKUP_LINES.map(([start, end, text, track], i) => {
    const voice = voices.includes(track) ? track : voices[0];
    return spread(Math.round(start * 1000), Math.round(end * 1000), text, voice, i === 3 ? LINE_4_STARTS : undefined);
  });
}

/** The transcript that the mock model finds: the lines of the mockups for a clip of 30 s, else 1 line for each 3 s of the clip on the voices in turn (the Rust MockBackend). */
export function mockTranscript(clip: ClipMeta): Transcript {
  const voices = voicesOf(clip);
  if (clip.duration_ms === 30_000) return { lines: mockupLines(voices), tracks: voices };
  const said = ["nice", "shot", "he", "is", "low", "push", "now."];
  const lines: SubtitleLine[] = [];
  for (let n = 0, start = 1_000; start < clip.duration_ms - 1_000; n += 1, start += 3_000) {
    const words = said.slice(0, 2 + (n % 4)).map((text, i) => ({ text, start_ms: start + 300 * i, end_ms: start + 300 * i + 250 }));
    lines.push({ start_ms: start, end_ms: words.at(-1)!.end_ms + 300, words, track: voices[n % voices.length] });
  }
  return { lines, tracks: voices };
}

/** The font families of the mock PC, A to Z: fonts that each Windows PC has. */
export const MOCK_FONTS: FontFamily[] = [
  "Arial",
  "Bahnschrift",
  "Calibri",
  "Cambria",
  "Cascadia Mono",
  "Comic Sans MS",
  "Consolas",
  "Courier New",
  "Georgia",
  "Impact",
  "Segoe UI",
  "Tahoma",
  "Times New Roman",
  "Trebuchet MS",
  "Verdana",
].map((name) => ({ name, bold: true }));
