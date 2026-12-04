<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import { DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES } from "../budget";
  import { vkLabel } from "../format";
  import type { HotkeyTestResult, Status } from "../types";

  let step = $state(1);
  let status = $state<Status | null>(null);
  let limitBytes = $state(DISCORD_FREE_LIMIT_BYTES);
  let saveKey = $state(0x77);
  let testing = $state(false);
  let test = $state<HotkeyTestResult | null>(null);
  let notice = $state("");

  async function checkEncoder() {
    try {
      status = await backend.status();
      notice = "";
    } catch (err) {
      notice = String(err);
    }
  }

  onMount(async () => {
    await checkEncoder();
    try {
      saveKey = (await backend.readConfig()).hotkey.save_vk;
    } catch (err) {
      notice = String(err);
    }
  });

  const encoderOk = $derived(status !== null && status.state !== "error" && status.encoder !== "");

  async function runKeyTest() {
    testing = true;
    test = null;
    try {
      test = await backend.testHotkey();
    } catch (err) {
      notice = String(err);
    }
    testing = false;
  }

  async function finish() {
    try {
      await backend.completeFirstRun(limitBytes);
      location.hash = "#/library";
    } catch (err) {
      notice = String(err);
    }
  }
</script>

<section class="first-run" aria-labelledby="first-run-heading">
  <h1 id="first-run-heading">Set up fn8</h1>
  <p>Step {step} of 3</p>

  {#if step === 1}
    <section aria-labelledby="step-encoder">
      <h2 id="step-encoder">1. Check the encoder</h2>
      {#if status === null}
        <p>Checking the encoder.</p>
      {:else if encoderOk}
        <p>The encoder works: {status.encoder}.</p>
      {:else}
        <p role="alert">The encoder does not work: {status.error ?? "no encoder found"}.</p>
        <button type="button" onclick={checkEncoder}>Check again</button>
      {/if}
      <button type="button" onclick={() => (step = 2)} disabled={!encoderOk}>Next</button>
    </section>
  {:else if step === 2}
    <section aria-labelledby="step-tier">
      <h2 id="step-tier">2. Choose your Discord upload limit</h2>
      <fieldset>
        <legend>Discord account</legend>
        <label><input type="radio" value={DISCORD_FREE_LIMIT_BYTES} bind:group={limitBytes} /> Free: clips up to 20 MB</label>
        <label>
          <input type="radio" value={DISCORD_NITRO_BASIC_LIMIT_BYTES} bind:group={limitBytes} /> Nitro Basic: clips up to 50 MB
        </label>
      </fieldset>
      <button type="button" onclick={() => (step = 1)}>Back</button>
      <button type="button" onclick={() => (step = 3)}>Next</button>
    </section>
  {:else}
    <section aria-labelledby="step-key">
      <h2 id="step-key">3. Test the save key</h2>
      <p>Select Start test. Then press <kbd>{vkLabel(saveKey)}</kbd>. fn8 plays the save sound and does not save a clip.</p>
      <button type="button" onclick={runKeyTest} disabled={testing}>
        {testing ? `Waiting for ${vkLabel(saveKey)}` : "Start test"}
      </button>
      {#if test}
        <p role="status">
          {test.pressed ? `${test.key_name} works.` : `fn8 did not detect ${test.key_name}. Try again.`}
        </p>
      {/if}
      <button type="button" onclick={() => (step = 2)}>Back</button>
      <button type="button" onclick={finish}>Finish</button>
    </section>
  {/if}

  {#if notice}<p class="notice" role="alert">{notice}</p>{/if}
</section>
