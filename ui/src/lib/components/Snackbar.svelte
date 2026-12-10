<script lang="ts">
  import { app, closeSnack, pauseSnack, resumeSnack } from "../app.svelte";
  import { snackTransition } from "../motion";
  import Icon from "./Icon.svelte";
  import SizeBadge from "./SizeBadge.svelte";

  // The snackbar: a symbol, 1 or 2 words, keys or a badge, 1 button, and a
  // cross. It does not take the focus. Hover and focus stop its timer.
</script>

{#if app.snack}
  {@const snack = app.snack}
  {#key app.snackId}
    <div
      class="snackbar"
      role="status"
      in:snackTransition
      out:snackTransition={{ exit: true }}
      onmouseenter={pauseSnack}
      onmouseleave={resumeSnack}
      onfocusin={pauseSnack}
      onfocusout={resumeSnack}
    >
      {#if snack.icon}<Icon name={snack.icon} />{/if}
      <span>{snack.text}</span>
      {#if snack.detail}<span data-content>{snack.detail}</span>{/if}
      {#if snack.keys}
        <span class="snackbar-keys"
          >{#each snack.keys as key, index (key)}{#if index > 0}+{/if}<span class="kbd">{key}</span>{/each}</span
        >
      {/if}
      {#if snack.tag}<span class="kind-tag">{snack.tag}</span>{/if}
      {#if snack.badge}<SizeBadge bytes={snack.badge.bytes} limit={snack.badge.limit} edited={snack.badge.edited} />{/if}
      {#if snack.action}
        {@const action = snack.action}
        <button
          class="btn"
          class:btn--primary={action.primary}
          type="button"
          title={action.title}
          onclick={() => {
            closeSnack();
            action.run();
          }}>{action.label}{#if action.hint}<span class="hint">{action.hint}</span>{/if}</button
        >
      {/if}
      <button class="icon-btn icon-btn--quiet" type="button" aria-label="Close" title="Close" onclick={closeSnack}
        ><Icon name="cross" /></button
      >
    </div>
  {/key}
{/if}
