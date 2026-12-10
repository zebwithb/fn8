<script lang="ts">
  import type { Snippet } from "svelte";

  import { app, toggleQueue } from "../app.svelte";
  import Icon from "./Icon.svelte";
  import Queue from "./Queue.svelte";

  // The line at the bottom of each screen: the screen name, one data item, the Queue button
  // (design/v2/spec.md section 15.8) and the Keys button. The first run has neither.
  let { mode, keys = true, children }: { mode: string; keys?: boolean; children?: Snippet } = $props();

  let queueButton = $state<HTMLButtonElement | null>(null);

  /** The state of the Queue button: what runs or waits, else the failed or the done jobs. */
  const queue = $derived.by(() => {
    const running = app.jobs.filter((job) => job.state.kind === "running");
    const queued = app.jobs.filter((job) => job.state.kind === "queued").length;
    const failed = app.jobs.filter((job) => job.state.kind === "failed").length;
    const done = app.jobs.filter((job) => job.state.kind === "done" || job.state.kind === "transcribed").length;
    const state = running[0]?.state;
    const percent = state?.kind === "running" && state.total_ms > 0 ? Math.round((state.done_ms / state.total_ms) * 100) : 0;
    const status = app.status;
    const game = status && (status.state === "buffering" || status.state === "saving") ? status.game : null;
    const waiting = running.length === 0 && queued > 0 && (app.config?.ui.wait_for_game ?? false) && game !== null;
    if (waiting) return { kind: "waiting" as const, count: queued, percent, name: `${queued} queued, waiting for the game` };
    if (running.length + queued > 0) {
      return { kind: "todo" as const, count: running.length + queued, percent, name: `${running.length} running, ${queued} queued, ${percent}%` };
    }
    if (failed > 0) return { kind: "failed" as const, count: failed, percent, name: `${failed} failed` };
    if (done > 0) return { kind: "done" as const, count: done, percent, name: `${done} done` };
    return { kind: "none" as const, count: 0, percent, name: "no exports" };
  });
</script>

<footer class="statusbar">
  <span class="statusbar-mode">{mode}</span>
  {@render children?.()}
  {#if keys}
    <span class="statusbar-end"
      ><button
        class="btn queue-btn"
        class:btn--primary={queue.kind === "failed"}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={app.queueOpen}
        aria-label="Queue: {queue.name}"
        title="Queue (Q)"
        bind:this={queueButton}
        onclick={() => toggleQueue()}
        >Queue{#if queue.kind === "todo"}<span class="queue-count" data-content>{queue.count}</span><span class="queue-meter" aria-hidden="true"
              ><span class="queue-meter-fill" style:--progress={queue.percent / 100}></span></span
            ><span data-content>{queue.percent}%</span>{:else if queue.kind === "waiting"}<span class="queue-count" data-content>{queue.count}</span><Icon
              name="more"
            />{:else if queue.kind === "failed"}<Icon name="cross" /><span data-content>{queue.count}</span>{:else if queue.kind === "done"}<Icon
              name="check"
            /><span data-content>{queue.count}</span>{/if}<span class="hint">Q</span></button
      ><button
        class="btn"
        type="button"
        aria-haspopup="true"
        aria-expanded={app.keysOpen}
        onclick={() => {
          app.keysOpen = !app.keysOpen;
          if (app.keysOpen) toggleQueue(false);
        }}>Keys<span class="hint">?</span></button
      ></span
    >
  {/if}
</footer>
{#if keys && app.queueOpen}<Queue opener={queueButton} />{/if}
