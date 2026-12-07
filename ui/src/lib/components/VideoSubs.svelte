<script lang="ts">
  import { blockPosition, currentWord, isDark, pieceAt, pieces, placeBlock, shownLineAt, SUB_HEIGHT, WIDTH_LIMIT } from "../subtitles";
  import type { ClipEdits, SubtitlePosition } from "../types";

  // The subtitles on the picture (design/v2/spec.md section 18.7): the line at the playhead as
  // the export draws it. `Line`: 1 or 2 rows; `Word pop`: a group of 1 to 3 words with the
  // current word in the highlight color. A click selects the line, a double-click starts the
  // typing, a drag or the arrow keys move the position. The colors are content of the video.

  let {
    edits,
    playheadMs,
    pictureW,
    pictureH,
    frame,
    previewFont,
    onselect,
    onedit,
    onposition,
  }: {
    edits: ClipEdits;
    playheadMs: number;
    /** The size of the picture box in px. */
    pictureW: number;
    pictureH: number;
    /** The 9:16 crop frame as parts of the picture width, or `null`: the export picture is the whole picture. */
    frame: { left: number; width: number } | null;
    /** The font with the pointer in the open font list: the picture shows it at once. */
    previewFont: string | null;
    onselect: (index: number) => void;
    onedit: (index: number) => void;
    onposition: (position: SubtitlePosition, key: string) => void;
  } = $props();

  const style = $derived(edits.subtitles?.style);
  const index = $derived(edits.subtitles ? shownLineAt(edits, playheadMs) : null);
  const canvas = document.createElement("canvas");
  const line = $derived(index === null ? null : (edits.subtitles?.lines[index] ?? null));
  const font = $derived(previewFont ?? style?.font ?? "");
  const emPx = $derived(style ? SUB_HEIGHT[style.kind][style.size] * pictureH : 0);
  const exportW = $derived(frame ? frame.width * pictureW : pictureW);
  const family = $derived(`"${font}", "Cascadia Mono", monospace`);

  /** The rows of the piece at the playhead, measured with the font of the style. */
  const rows = $derived.by((): number[][] => {
    if (!line || !style || emPx <= 0) return [];
    const context = canvas.getContext("2d");
    if (!context) return [line.words.map((_, i) => i)];
    context.font = `700 ${emPx}px ${family}`;
    const space = context.measureText(" ").width;
    const list = pieces(style.kind, line.words.length, (i) => context.measureText(line.words[i].text).width, space, WIDTH_LIMIT * exportW);
    return pieceAt(line, list, playheadMs);
  });
  const now = $derived(line && style?.kind === "pop" ? currentWord(line, playheadMs) : -1);
  const position = $derived(style ? blockPosition(style) : { x: 0.5, y: 0.5 });
  const left = $derived((frame ? frame.left + position.x * frame.width : position.x) * 100);

  let drag = $state<{ x: number; y: number; start: SubtitlePosition } | null>(null);

  function onpointermove(event: PointerEvent) {
    if (!drag || exportW === 0 || pictureH === 0) return;
    onposition(placeBlock(drag.start.x + (event.clientX - drag.x) / exportW, drag.start.y + (event.clientY - drag.y) / pictureH), "sub-move");
  }

  function onkeydown(event: KeyboardEvent) {
    const moves: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    if (!(event.key in moves)) return;
    event.preventDefault();
    event.stopPropagation();
    const step = event.shiftKey ? 0.1 : 0.01;
    const [dx, dy] = moves[event.key];
    onposition(placeBlock(position.x + dx * step, position.y + dy * step), "sub-move");
  }
</script>

<svelte:window {onpointermove} onpointerup={() => (drag = null)} />

{#if line && style && index !== null}
  {@const lineIndex = index}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="video-subs"
    class:is-selected={drag !== null}
    class:is-dark={isDark(style.color)}
    data-style={style.kind}
    data-size={style.size.toUpperCase()}
    role="group"
    tabindex="0"
    aria-label="Subtitles on the picture"
    title="Drag to move"
    data-content
    style:left="{left}%"
    style:top="{position.y * 100}%"
    style:font-size="{emPx}px"
    style:font-family={family}
    style:max-width="{WIDTH_LIMIT * exportW}px"
    style:--sub-color={style.color}
    style:--sub-highlight={style.highlight}
    onpointerdown={(event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      (event.currentTarget as HTMLElement).focus();
      onselect(lineIndex);
      drag = { x: event.clientX, y: event.clientY, start: position };
    }}
    ondblclick={() => onedit(lineIndex)}
    {onkeydown}
  >
    {#each rows as row, r (r)}{#if r > 0}<br />{/if}{#each row as w, i (w)}{#if i > 0}{" "}{/if}<span class:is-now={w === now}>{line.words[w].text}</span>{/each}{/each}
  </div>
{/if}
