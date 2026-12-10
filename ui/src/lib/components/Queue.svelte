<script lang="ts">
  import { flip } from "svelte/animate";
  import { onMount, tick } from "svelte";

  import { app, CONFIRM_MS, errorText, jobName, saveConfig, showSnack, toggleQueue } from "../app.svelte";
  import { backend } from "../backend";
  import { exportFailure, targetText } from "../format";
  import { easeOut, isMotionEnabled, motionDuration, queueRowIn, queueRowOut, shutter } from "../motion";
  import { SUBTITLES_FAILED } from "../subtitles";
  import type { QueuedExport } from "../types";
  import Help from "./Help.svelte";
  import Icon from "./Icon.svelte";
  import InfoBar from "./InfoBar.svelte";
  import Mark from "./Mark.svelte";
  import SizeBadge from "./SizeBadge.svelte";
  import Switch from "./Switch.svelte";

  // The list of the export queue (design/v2/spec.md section 15.8): it opens above the status
  // bar. The job that runs, the jobs that wait in their order, then the finished jobs, newest
  // first. The list is one Tab stop: Up and Down move, and the keys of section 15.10 act on
  // the job with the focus. Esc, Q and a click outside close the list.
  let { opener }: { opener: HTMLElement | null } = $props();

  let root = $state<HTMLElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  /** The id of the job with the focus of the list. */
  let active = $state<number | null>(null);
  /** The done job whose Copy button shows `Copied`. */
  let copiedId = $state<number | null>(null);
  let copiedTimer: number | undefined;

  /**
   * A done Save row whose file is gone: a later done Save of the same clip replaced it, or an
   * `Original` after it removed it (spec section 16.10 rule 8). The list has 1 done Save row for a clip at most.
   */
  const gone = (job: QueuedExport) =>
    job.output === "save" &&
    job.state.kind === "done" &&
    (job.id <= (app.revertedThrough[job.clip_path] ?? 0) ||
      app.jobs.some((later) => later.id > job.id && later.output === "save" && later.clip_path === job.clip_path && later.state.kind === "done"));
  /** A job that ended: done, transcribed (a subtitles job), failed or cancelled. */
  const ended = (job: QueuedExport) => job.state.kind !== "running" && job.state.kind !== "queued";
  const jobs = $derived.by(() => {
    const running = app.jobs.filter((job) => job.state.kind === "running");
    // The automatic subtitles jobs wait behind the exports and the jobs of the editor (spec section 18.12 rule 3).
    const queued = app.jobs.filter((job) => job.state.kind === "queued" && job.kind !== "auto_subtitles");
    const auto = app.jobs.filter((job) => job.state.kind === "queued" && job.kind === "auto_subtitles");
    const finished = app.jobs.filter((job) => ended(job) && !gone(job)).reverse();
    return { open: [...running, ...queued, ...auto], finished };
  });
  const ordered = $derived([...jobs.open, ...jobs.finished]);
  const waitForGame = $derived(app.config?.ui.wait_for_game ?? false);
  const game = $derived(app.status && (app.status.state === "buffering" || app.status.state === "saving") ? app.status.game : null);
  /** Wait for game holds jobs now: Run now has something to start. */
  const waiting = $derived(waitForGame && game !== null && jobs.open.some((job) => job.state.kind === "queued" && !job.run_now) && !jobs.open.some((job) => job.state.kind === "running"));

  const percentOf = (job: QueuedExport) => (job.state.kind === "running" && job.state.total_ms > 0 ? Math.round((job.state.done_ms / job.state.total_ms) * 100) : 0);

  /** The accessible name: the clip, the action, the target and the state (spec sections 16.10 rule 7 and 18.12 rule 2). */
  function label(job: QueuedExport): string {
    const state = job.state.kind === "transcribed" ? "done" : job.state.kind;
    const action = job.kind === "export" ? `${job.output === "save" ? "Save" : "Save as new"}, ${targetText(job.target, job.keyframe_copy)}` : subtitlesTarget(job);
    const base = `${jobName(job)}, ${action}, ${state}`;
    return job.state.kind === "running" ? `${base}, ${percentOf(job)}%` : base;
  }

  /** The target text of a subtitles job (spec sections 18.12 and 22.11). */
  const subtitlesTarget = (job: QueuedExport) => (job.kind === "auto_subtitles" ? "Auto subtitles" : job.kind === "split_voices" ? "Split voices" : "Subtitles");

  async function setWait(on: boolean) {
    if (!app.config) return;
    const next = structuredClone($state.snapshot(app.config));
    next.ui.wait_for_game = on;
    try {
      await saveConfig(next);
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  function open(job: QueuedExport) {
    if (job.state.kind !== "done" && job.state.kind !== "transcribed") return;
    toggleQueue(false);
    location.hash = `#/editor/${encodeURIComponent(job.state.kind === "done" ? job.state.clip.path : job.clip_path)}`;
  }

  async function copy(job: QueuedExport) {
    if (job.state.kind !== "done") return;
    try {
      await backend.copyToClipboard([job.state.clip.path]);
      copiedId = job.id;
      clearTimeout(copiedTimer);
      copiedTimer = window.setTimeout(() => (copiedId = null), CONFIRM_MS);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  function folder(job: QueuedExport) {
    if (job.state.kind === "done") void backend.openFolder(job.state.clip.path);
  }

  async function retry(job: QueuedExport) {
    if (job.state.kind !== "failed" && job.state.kind !== "cancelled") return;
    try {
      active = await backend.retryExportJob(job.id);
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  function cancel(job: QueuedExport) {
    if (job.state.kind === "running" || job.state.kind === "queued") void backend.cancelExportJob(job.id);
  }

  function close() {
    toggleQueue(false);
    opener?.focus();
  }

  async function focusJob(id: number | null) {
    active = id;
    await tick();
    const row = id === null ? null : list?.querySelector<HTMLElement>(`[data-id="${id}"]`);
    row?.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    // No key of the queue reaches the screen below it: Del cancels a job, not a clip. Q is a
    // key of the window (App.svelte).
    event.stopPropagation();
    const target = event.target as HTMLElement;
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      return;
    }
    if (event.key === "Delete" && event.shiftKey) {
      event.preventDefault();
      void backend.clearFinishedExports();
      return;
    }
    // The keys of one job act only while the list has the focus.
    if (!list?.contains(target)) return;
    const index = ordered.findIndex((job) => job.id === active);
    const job = ordered[index];
    const key = event.key.toLowerCase();
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const step = event.key === "ArrowDown" ? 1 : -1;
      const next = ordered[Math.min(Math.max(index + step, 0), ordered.length - 1)];
      if (next) void focusJob(next.id);
    } else if (!job) return;
    else if (event.key === "Enter" && target.classList.contains("job")) open(job);
    else if (event.ctrlKey && key === "c") void copy(job);
    else if (key === "o" && !event.ctrlKey) folder(job);
    else if (key === "r" && !event.ctrlKey) void retry(job);
    else if (event.key === "Delete") cancel(job);
    else return;
    event.preventDefault();
  }

  // The focus of the list follows the jobs: a job that went away gives it to the first job.
  $effect(() => {
    if (active !== null && !ordered.some((job) => job.id === active)) active = ordered[0]?.id ?? null;
  });

  onMount(() => {
    active = ordered[0]?.id ?? null;
    void tick().then(() => {
      const first = active === null ? null : list?.querySelector<HTMLElement>(`[data-id="${active}"]`);
      (first ?? root?.querySelector<HTMLElement>(".queue-head-end button:not(:disabled)") ?? root)?.focus();
    });
    const outside = (event: PointerEvent) => {
      const node = event.target as Node;
      if (root && !root.contains(node) && !(opener?.contains(node) ?? false)) toggleQueue(false);
    };
    window.addEventListener("pointerdown", outside, true);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      clearTimeout(copiedTimer);
    };
  });
</script>

<div
  class="queue"
  role="dialog"
  aria-label="Queue"
  tabindex="-1"
  bind:this={root}
  {onkeydown}
  in:shutter={{ dir: "up" }}
  out:shutter={{ dir: "up", exit: true }}
>
  <header class="queue-head">
    <h2 class="label">Queue</h2>
    <span class="queue-total" data-content>{ordered.length}</span>
    <div class="queue-head-end">
      <span class="label">Wait for game</span>
      <Help subject="Wait for game" text="The queue waits while a game records, so an export never lowers the FPS." end />
      <Switch aria="Wait for game" checked={waitForGame} onchange={(on) => void setWait(on)} />
      <button class="btn" type="button" title="Remove the finished exports (Shift+Del)" disabled={jobs.finished.length === 0} onclick={() => backend.clearFinishedExports()}
        >Clear</button
      >
    </div>
  </header>
  {#if waiting && game}
    <InfoBar kind="info" title="Waiting" detail={game} tip="The queue starts again when the game closes.">
      {#snippet actions()}<button class="btn" type="button" onclick={() => backend.runExportsNow()}>Run now</button>{/snippet}
    </InfoBar>
  {/if}
  {#if ordered.length === 0}
    <div class="queue-empty"><Mark kind="info" /><span>No exports</span></div>
  {:else}
    <ul class="job-list" aria-label="Exports" bind:this={list}>
      {#each ordered as job, index (job.id)}
        {@const name = jobName(job)}
        {@const state = job.state}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <li
          class="job"
          class:job--last={index === jobs.open.length - 1}
          data-state={state.kind === "transcribed" ? "done" : state.kind}
          data-kind={job.kind !== "export" ? "subtitles" : job.output === "save" ? "save" : "new"}
          data-id={job.id}
          aria-label={label(job)}
          tabindex={job.id === active ? 0 : -1}
          onfocusin={() => (active = job.id)}
          animate:flip={{ duration: () => motionDuration("move"), easing: easeOut }}
          in:queueRowIn
          out:queueRowOut
        >
          {#if state.kind === "running"}
            <Mark kind="run" />
          {:else if state.kind === "queued"}
            <Mark kind="wait" />
          {:else if state.kind === "done" || state.kind === "transcribed"}
            <Mark kind="ok" />
          {:else if state.kind === "failed"}
            <Mark kind="fail" />
          {:else}
            <Mark kind="cancelled" />
          {/if}
          {#if state.kind === "done" || state.kind === "transcribed"}
            <button class="job-name" type="button" title="Edit (Enter)" tabindex="-1" data-content onclick={() => open(job)}>{name}</button>
          {:else}
            <span class="job-name" data-content>{name}</span>
          {/if}
          {#if job.kind !== "export"}
            <span class="job-target" data-content>{subtitlesTarget(job)}</span>
          {:else if job.output === "save"}
            <span class="job-target" data-content>{targetText(job.target, job.keyframe_copy)}</span>
          {:else}
            <span class="job-target"><span data-content>{targetText(job.target, job.keyframe_copy)}</span><span class="kind-tag">New</span></span>
          {/if}
          <div class="job-end">
            {#if state.kind === "running"}
              {@const percent = percentOf(job)}
              <div class="progress" role="progressbar" aria-label={job.kind === "export" ? "Export progress" : "Subtitles progress"} aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
                <div class="progress-fill" style:--progress={percent / 100}></div>
              </div>
              <span class="job-percent" data-content>{percent}%</span>
            {:else if state.kind === "queued"}
              <span class="job-state">Queued</span>
            {:else if state.kind === "transcribed"}
              {#if state.lines === 0}<span class="job-state">No speech</span>{:else}<span class="job-state" data-content>{state.lines} {state.lines === 1 ? "line" : "lines"}</span>{/if}
            {:else if state.kind === "done"}
              <SizeBadge bytes={state.clip.bytes} limit={state.clip.limit_bytes} edited={job.output === "save" && state.clip.edited !== null} />
              <button class="btn" type="button" title="Copy (Ctrl+C)" tabindex="-1" onclick={() => copy(job)}
                >{#if copiedId === job.id}<span class="copied-ico" class:is-entering={isMotionEnabled()}><Icon name="check" /></span>Copied{:else}Copy{/if}</button
              >
              <button class="btn" type="button" title="Folder (O)" tabindex="-1" onclick={() => folder(job)}>Folder</button>
            {:else if state.kind === "failed"}
              {@const failure = job.kind === "export" ? exportFailure(state.error) : { title: "Subtitles failed", tip: SUBTITLES_FAILED }}
              <span class="job-error" title={failure.tip}>{failure.title}</span>
              <button class="btn" type="button" title="Retry (R)" tabindex="-1" onclick={() => retry(job)}>Retry</button>
            {:else}
              <span class="job-state">Cancelled</span>
              <button class="btn" type="button" title="Retry (R)" tabindex="-1" onclick={() => retry(job)}>Retry</button>
            {/if}
            {#if state.kind === "running" || state.kind === "queued"}
              <button class="icon-btn icon-btn--quiet job-cancel" type="button" aria-label="Cancel {name}" title="Cancel (Del)" tabindex="-1" onclick={() => cancel(job)}
                ><Icon name="cross" /></button
              >
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>
