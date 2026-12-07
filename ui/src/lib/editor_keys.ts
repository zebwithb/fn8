// The Keys list of the editor (design/v2/spec.md sections 6, 15.10, 16.12, 18.15 and 20.11): one
// row for each key and what it does. The keys of the subtitles follow the row of T.

/** The rows of the Keys list of the editor, in their order. */
export const EDITOR_KEYS: [string, string][] = [
  ["Space", "Play"],
  ["Left/Right", "1 s"],
  [",/.", "1 frame"],
  ["I/O", "Start/End"],
  ["S", "Split"],
  ["X", "Remove"],
  ["[/]", "Speed"],
  ["C", "Crop"],
  ["T", "Text"],
  ["U", "Subtitles"],
  ["Up/Down", "Line"],
  ["Enter", "Edit line"],
  ["Shift+Enter", "Split line"],
  ["J", "Join lines"],
  ["Shift+1-3", "Mute track"],
  ["M", "Mute player"],
  ["N", "Next highlight"],
  ["Shift+N", "Previous highlight"],
  ["K", "Keep"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Y", "Redo"],
  ["1-4", "Target"],
  ["Ctrl+S", "Save"],
  ["Ctrl+Shift+S", "Save as new"],
  ["Ctrl+C", "Copy"],
  ["Q", "Queue"],
  ["Esc", "Back"],
];

/**
 * The single keys of a row of the Keys list: `I/O` is I and O, `Shift+1-3` is Shift+1 to
 * Shift+3, `[/]` is [ and ], `Left/Right` is Left and Right. Letters are lower case.
 */
export function keysOf(label: string): string[] {
  const plus = label.lastIndexOf("+");
  const modifiers = plus > 0 ? `${label.slice(0, plus + 1)}` : "";
  const rest = plus > 0 ? label.slice(plus + 1) : label;
  const range = /^(\d)-(\d)$/.exec(rest);
  const parts = range ? Array.from({ length: Number(range[2]) - Number(range[1]) + 1 }, (_, i) => String(Number(range[1]) + i)) : rest.length > 1 && rest.includes("/") ? rest.split("/") : [rest];
  return parts.map((part) => `${modifiers}${part.length === 1 ? part.toLowerCase() : part}`);
}
