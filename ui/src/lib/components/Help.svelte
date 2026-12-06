<script lang="ts" module>
  let nextId = 1;
</script>

<script lang="ts">
  // A help glyph and its tooltip: the only place for an explanation
  // (design/v2/spec.md section 3.6). The tooltip shows on hover and on focus.
  // Esc hides it and keeps the focus. Near the right or the bottom edge of
  // the window, the tooltip opens to the left or upward. `lines`: a tooltip
  // of data lines (for example the notes of an update) instead of `text`.
  // `center`: the glyph is in the middle of a row, so the tooltip is centered on it.
  let {
    subject,
    text = "",
    lines = [],
    end = false,
    up = false,
    center = false,
  }: { subject: string; text?: string; lines?: string[]; end?: boolean; up?: boolean; center?: boolean } = $props();

  const id = `tip-${nextId++}`;
  let closed = $state(false);
  let flipEnd = $state(false);
  let flipUp = $state(false);
  let tip = $state<HTMLElement | null>(null);

  /** Flip the tooltip when it would leave the window. */
  function place() {
    closed = false;
    flipEnd = false;
    flipUp = false;
    requestAnimationFrame(() => {
      if (!tip) return;
      const box = tip.getBoundingClientRect();
      if (box.width === 0) return;
      if (box.right > window.innerWidth - 4) flipEnd = true;
      if (box.bottom > window.innerHeight - 4) flipUp = true;
    });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !closed) {
      closed = true;
      event.stopPropagation();
      event.preventDefault();
    }
  }
</script>

<span
  class="help"
  class:help--end={end || flipEnd}
  class:help--center={center && !flipEnd}
  class:help--up={up || flipUp}
  class:is-closed={closed}
  role="none"
  onmouseenter={place}
  onmouseleave={() => (closed = false)}
>
  <button
    class="help-glyph"
    type="button"
    aria-label="Help: {subject}"
    aria-describedby={id}
    onfocus={place}
    onblur={() => (closed = false)}
    {onkeydown}>?</button
  ><span class="tip" role="tooltip" {id} bind:this={tip}
    >{#if lines.length > 0}{#each lines as line, index (index)}<span class="tip-line" data-content>{line}</span>{/each}{:else}{text}{/if}</span
  >
</span>
