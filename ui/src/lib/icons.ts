// The symbols of design v2 (design/v2/build.py, ICONS). Each one is a path
// on a 16 x 16 grid with straight lines only (M, L, H, V, Z), filled with the
// even-odd rule. A symbol takes the text color.

function star(scale = 1): string {
  const points: string[] = [];
  for (let index = 0; index < 10; index += 1) {
    const radius = (index % 2 === 0 ? 7.2 : 3.0) * scale;
    const angle = Math.PI * (index / 5 - 0.5);
    points.push(`${(8 + radius * Math.cos(angle)).toFixed(2)} ${(8.6 + radius * Math.sin(angle)).toFixed(2)}`);
  }
  return `M${points.join(" L")} Z`;
}

export const ICONS = {
  check: "M1.5 8.5 L3.5 6.5 L6.5 9.5 L12.5 3.5 L14.5 5.5 L6.5 13.5 Z",
  cross: "M3.4 2 L8 6.6 L12.6 2 L14 3.4 L9.4 8 L14 12.6 L12.6 14 L8 9.4 L3.4 14 L2 12.6 L6.6 8 L2 3.4 Z",
  bang: "M7 2 H9 V10 H7 Z M7 12 H9 V14 H7 Z",
  info: "M7 2 H9 V4 H7 Z M7 6 H9 V14 H7 Z",
  more: "M2 6.5 H5 V9.5 H2 Z M6.5 6.5 H9.5 V9.5 H6.5 Z M11 6.5 H14 V9.5 H11 Z",
  /** A cancelled job of the export queue (design/v2/build.py `minus`). */
  minus: "M3 7 H13 V9 H3 Z",
  star: star(),
  "star-off": `${star()} ${star(0.58)}`,
  play: "M4 2 L13 8 L4 14 Z",
  pause: "M3 2 H7 V14 H3 Z M9 2 H13 V14 H9 Z",
  back: "M7 3 L2 8 L7 13 L8.4 11.6 L5.8 9 H14 V7 H5.8 L8.4 4.4 Z",
  down: "M3 6 H13 L8 11 Z",
  plus: "M7 2 H9 V7 H14 V9 H9 V14 H7 V9 H2 V7 H7 Z",
  bin: "M2 3 H6 V1.5 H10 V3 H14 V5 H2 Z M3 6 H13 V14.5 H3 Z M5.5 8 V12.5 H7 V8 Z M9 8 V12.5 H10.5 V8 Z",
  volume: "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.5 5 H12 V11 H10.5 Z M13.5 3 H15 V13 H13.5 Z",
  muted: "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10 5.4 L11.1 4.3 L12.8 6 L14.5 4.3 L15.6 5.4 L13.9 7.1 L15.6 8.8 L14.5 9.9 L12.8 8.2 L11.1 9.9 L10 8.8 L11.7 7.1 Z",
  /** The crossed speaker of a muted lane (design/v2/build.py `mute`). */
  mute: "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.25 6.5 L11.25 5.5 L12.75 7 L14.25 5.5 L15.25 6.5 L13.75 8 L15.25 9.5 L14.25 10.5 L12.75 9 L11.25 10.5 L10.25 9.5 L11.75 8 Z",
  /** The edited version of a clip (design/v2/build.py `edit`): a pencil on a size badge and in the Copy button of the editor. */
  edit: "M11.5 1.5 L14.5 4.5 L13 6 L10 3 Z M9 4 L12 7 L5.5 13.5 L1.5 14.5 L2.5 10.5 Z",
  "state-off": "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z",
  /** fn8 waits for a game: the 4 corners of the frame of `state-off` (design/v2/build.py `state-auto`). */
  "state-auto": "M1 1 H6 V3 H3 V6 H1 Z M10 1 H15 V6 H13 V3 H10 Z M13 10 H15 V15 H10 V13 H13 Z M1 10 H3 V13 H6 V15 H1 Z",
  "state-buffering": "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z M5 5 H11 V11 H5 Z",
  "state-saving": "M1 1 H15 V15 H1 Z M7 4 V8 H4 L8 12 L12 8 H9 V4 Z",
  "state-error": "M8 1 L15.5 14.5 H0.5 Z M7 6 V10 H9 V6 Z M7 11.5 V13.5 H9 V11.5 Z",
  /** A highlight: a kill, an ace, a clutch (design/v2/build.py `highlight`): a solid diamond. */
  highlight: "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z",
  /** A death of the player (design/v2/build.py `highlight-off`): a diamond that is a frame. */
  "highlight-off": "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z M8 4.5 L4.5 8 L8 11.5 L11.5 8 Z",
  /** A folded lane (design/v2/build.py `fold`): a triangle to the right. */
  fold: "M5 3 L11 8 L5 13 Z",
  /** An unfolded lane: a triangle down. */
  unfold: "M3 5 H13 L8 11 Z",
  /** A voice that fn8 recognized: 4 bars. */
  voice: "M1 6 H3 V10 H1 Z M5 2.5 H7 V13.5 H5 Z M9 5 H11 V11 H9 Z M13 7 H15 V9 H13 Z",
  /** The lines of a speaker show on the video: a picture with a line of text. */
  subs: "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M5 8.5 H11 V10.5 H5 Z",
  /** A hidden speaker: the picture with a slash. */
  "subs-off": "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M4.5 10.5 L10.5 4.5 L11.5 5.5 L5.5 11.5 Z",
} as const;

export type IconName = keyof typeof ICONS;
