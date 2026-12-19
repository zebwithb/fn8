// The Keys list of the editor (design/v2/spec.md sections 6, 15.10, 16.12, 18.15, 20.11 and 24):
// one row for each key and what it does. The keys of the subtitles follow the row of T. B and
// Shift+B (the marks of the mark key, WP-MD6) follow N and Shift+N: M is Mute player.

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
  ["B", "Next mark"],
  ["Shift+B", "Previous mark"],
  ["K", "Keep"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Y", "Redo"],
  ["1-4", "Target"],
  ["Ctrl+S", "Save"],
  ["Ctrl+Shift+S", "Save as new"],
  ["Ctrl+C", "Copy"],
  ["Q", "Queue"],
  ["PageUp/PageDown", "Prev/Next"],
  ["Esc", "Back"],
];

/**
 * The Keys list of the workspace `Subtitles` (design/v2/spec.md section 22.14): the row `1-7`
 * `Speaker` replaces the row `1-4` `Target`, and H and Shift+H follow the row of J.
 */
export const WORKSPACE_KEYS: [string, string][] = EDITOR_KEYS.flatMap(([key, label]): [string, string][] => {
  if (key === "1-4") return [["1-7", "Speaker"]];
  if (key === "J")
    return [
      [key, label],
      ["H", "Hide speaker"],
      ["Shift+H", "Show only"],
    ];
  return [[key, label]];
});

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
