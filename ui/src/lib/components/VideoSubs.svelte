<script lang="ts">
  import { untrack } from "svelte";

  import { keptSegments } from "../edits";
  import { lineSpeaker, placedLines, shownAt, SLOT_GAP_EM } from "../speakers";
  import { blockPosition, isDark, pieceAt, pieces, placeBlock, SUB_HEIGHT, WIDTH_LIMIT } from "../subtitles";
  import type { ClipEdits, SubtitlePosition } from "../types";

  // The subtitles on the picture (design/v2/spec.md sections 18.7 and 22.8): the lines at the
  // playhead as the export draws them, 2 at most, each in its slot and in the color of its
  // speaker. The lower slot is at the position of the style, the upper slot 1.6 text heights
  // above it (below it when the block has no room above). `Line`: 1 or 2 rows (1 row for a line
  // that shares its time); `Word pop`: a group of 1 to 3 words with the current word in the
  // highlight color. A click selects the line, a double-click starts the typing, a drag or the
  // arrow keys move the position of both slots. The colors are content of the video.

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

  const subtitles = $derived(edits.subtitles);
  const style = $derived(subtitles?.style);
  const canvas = document.createElement("canvas");
  /** Computed only when `edits` changes, never per playback frame. */
  const kept = $derived(keptSegments(edits));
  const placed = $derived(subtitles ? placedLines(edits) : []);
  /** The placed lines have 2 or more speakers: a group of 1 word in Word pop keeps the color of its speaker (section 22.8 rule 8). */
  const several = $derived(subtitles ? new Set(placed.map((p) => lineSpeaker(subtitles.lines[p.line]))).size > 1 : false);
  const font = $derived(previewFont ?? style?.font ?? "");
  const emPx = $derived(style ? SUB_HEIGHT[style.kind][style.size] * pictureH : 0);
  const exportW = $derived(frame ? frame.width * pictureW : pictureW);
  const family = $derived(`"${font}", "Cascadia Mono", monospace`);
  const position = $derived(style ? blockPosition(style) : { x: 0.5, y: 0.5 });
  const left = $derived((frame ? frame.left + position.x * frame.width : position.x) * 100);

  /** Cached line wrapping per placed line: re-measures only when edits, font, or picture size change. */
  const measured = $derived.by(() => {
    const map = new Map<number, number[][][]>();
    if (!subtitles || !style || emPx <= 0 || placed.length === 0) return map;
    const context = canvas.getContext("2d");
    if (context) context.font = `700 ${emPx}px ${family}`;
    const width = (text: string) => context?.measureText(text).width ?? text.length * emPx * 0.6;
    const space = width(" ");
    const maxW = WIDTH_LIMIT * exportW;
    for (const entry of placed) {
      const line = subtitles.lines[entry.line];
      map.set(entry.line, pieces(style.kind, line.words.length, (i) => width(line.words[i].text), space, maxW, entry.shared ? 1 : 2));
    }
    return map;
  });

  /** Compact primitive signature of the active lines/words at `playheadMs`, so `blocks` stays untouched between word changes. */
  const activeKey = $derived.by(() => {
    if (!subtitles || !style || emPx <= 0) return "";
    const list = shownAt(edits, playheadMs, placed, kept);
    if (list.length === 0) return "";
    return list
      .map((entry) => {
        const line = subtitles.lines[entry.line];
        const rows = pieceAt(line, measured.get(entry.line) ?? [], playheadMs);
        const firstWord = rows[0]?.[0] ?? -1;
        return `${entry.line}:${entry.slot}:${entry.shared ? 1 : 0}:${entry.color}:${entry.current_word ?? -1}:${entry.word_color ?? ""}:${firstWord}:${rows.length}`;
      })
      .join("|");
  });

  /** Each line at the playhead with the rows of its piece, measured with the font of the style, and its place. */
  const blocks = $derived.by(() => {
    if (!subtitles || !style || emPx <= 0 || !activeKey) return [];
    const ms = untrack(() => playheadMs);
    const shown = shownAt(edits, ms, placed, kept);
    const gap = SLOT_GAP_EM * emPx;
    const bottom = position.y * pictureH;
    return shown.map((entry) => {
      const line = subtitles.lines[entry.line];
      const list = measured.get(entry.line) ?? [];
      const rows = pieceAt(line, list, ms);
      const words = rows.flat();
      // A group of 1 word with 2 or more speakers keeps the color of its speaker: it has no second word to differ from.
      const highlight = several && words.length === 1 ? entry.color : (entry.word_color ?? style.highlight);
      const now = style.kind === "pop" && entry.current_word !== null ? entry.current_word : -1;
      const high = rows.length * 1.2 * emPx;
      const top = entry.slot === "lower" ? bottom : bottom - gap - high >= 0 ? bottom - gap : bottom + gap;
      return { placed: entry, line, rows, now, highlight, top: (top / pictureH) * 100, slot: entry.shared ? entry.slot : "single" };
    });
  });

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

{#if style}
  {#each blocks as block (block.placed.line)}
    {@const index = block.placed.line}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="video-subs"
      class:is-selected={drag !== null}
      class:is-dark={isDark(block.placed.color)}
      data-style={style.kind}
      data-size={style.size.toUpperCase()}
      data-slot={block.slot}
      data-speaker={lineSpeaker(block.line)}
      data-line={index + 1}
      role="group"
      tabindex="0"
      aria-label="Subtitles on the picture"
      title="Drag to move"
      data-content
      style:left="{left}%"
      style:top="{block.top}%"
      style:font-size="{emPx}px"
      style:font-family={family}
      style:max-width="{WIDTH_LIMIT * exportW}px"
      style:--sub-color={block.placed.color}
      style:--sub-highlight={block.highlight}
      onpointerdown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.stopPropagation();
        (event.currentTarget as HTMLElement).focus();
        onselect(index);
        drag = { x: event.clientX, y: event.clientY, start: position };
      }}
      ondblclick={() => onedit(index)}
      {onkeydown}
    >
      {#each block.rows as row, r (r)}{#if r > 0}<br />{/if}{#each row as w, i (w)}{#if i > 0}{" "}{/if}<span class:is-now={w === block.now}>{block.line.words[w].text}</span
          >{/each}{/each}
    </div>
  {/each}
{/if}
