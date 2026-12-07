<script lang="ts">
  import type { ClipList } from "../types";

  // The 2 lists of the library, Clips and Highlights (design/v2/spec.md section 20.5): 2 tabs at
  // the top of the sidebar, each with its count. One Tab stop; Left and Right change the tab, and
  // the key H of the library does the same.
  let { list, counts, onselect }: { list: ClipList; counts: Record<ClipList, number>; onselect: (list: ClipList) => void } = $props();

  const TABS: { value: ClipList; name: string }[] = [
    { value: "clips", name: "Clips" },
    { value: "highlights", name: "Highlights" },
  ];
  let box = $state<HTMLElement | null>(null);

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const next = list === "clips" ? "highlights" : "clips";
    onselect(next);
    requestAnimationFrame(() => box?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  }
</script>

<div class="list-tabs" role="tablist" aria-label="Lists" bind:this={box}>
  {#each TABS as tab (tab.value)}
    <button
      class="list-tab"
      type="button"
      role="tab"
      aria-selected={list === tab.value}
      tabindex={list === tab.value ? 0 : -1}
      title="{tab.name} (H)"
      onclick={() => onselect(tab.value)}
      {onkeydown}>{tab.name}<span class="nav-count" data-content>{counts[tab.value]}</span></button
    >
  {/each}
</div>
