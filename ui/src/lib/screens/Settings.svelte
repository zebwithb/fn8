<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import { DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES } from "../budget";
  import { codeToVk, vkLabel } from "../format";
  import type { Config } from "../types";

  let config = $state<Config | null>(null);
  let notice = $state("");
  let listeningForKey = $state(false);
  // Form fields that have a different shape than the config value.
  let limitMb = $state(20);
  let capOn = $state(false);
  let capGb = $state(50);
  let allowText = $state("");
  let denyText = $state("");

  const lines = (text: string) =>
    text
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);

  function fill(c: Config) {
    config = c;
    limitMb = c.clip.limit_bytes / 1_000_000;
    capOn = c.storage.cap_bytes !== null;
    capGb = c.storage.cap_bytes === null ? 50 : c.storage.cap_bytes / 1_000_000_000;
    allowText = c.games.allow.join("\n");
    denyText = c.games.deny.join("\n");
  }

  onMount(async () => {
    try {
      fill(await backend.readConfig());
    } catch (err) {
      notice = String(err);
    }
  });

  function onKey(event: KeyboardEvent) {
    if (!listeningForKey || !config) return;
    event.preventDefault();
    if (event.code === "Escape") {
      listeningForKey = false;
      return;
    }
    const vk = codeToVk(event.code);
    if (vk === null) {
      notice = `${event.code} cannot be the save key. Use F1 to F24, a letter, a digit, or Pause.`;
      return;
    }
    config.hotkey.save_vk = vk;
    listeningForKey = false;
    notice = "";
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!config) return;
    const next: Config = $state.snapshot(config);
    next.clip.limit_bytes = Math.round(limitMb * 1_000_000);
    next.storage.cap_bytes = capOn ? Math.round(capGb * 1_000_000_000) : null;
    next.storage.folder = next.storage.folder?.trim() || null;
    next.games.allow = lines(allowText);
    next.games.deny = lines(denyText);
    try {
      fill(await backend.writeConfig(next));
      notice = "Settings saved.";
    } catch (err) {
      notice = String(err);
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<section class="settings" aria-labelledby="settings-heading">
  <h1 id="settings-heading">Settings</h1>

  {#if config}
    <form onsubmit={save}>
      <fieldset>
        <legend>Clip</legend>
        <label>Length (seconds) <input type="number" min="5" max="300" bind:value={config.clip.seconds} required /></label>
        <label>
          Size limit
          <select bind:value={limitMb}>
            <option value={DISCORD_FREE_LIMIT_BYTES / 1_000_000}>20 MB (Discord free)</option>
            <option value={DISCORD_NITRO_BASIC_LIMIT_BYTES / 1_000_000}>50 MB (Discord Nitro Basic)</option>
            {#if limitMb !== 20 && limitMb !== 50}<option value={limitMb}>{limitMb} MB (custom)</option>{/if}
          </select>
        </label>
        <label>
          Codec
          <select bind:value={config.clip.codec}>
            <option value="h264">H.264 (plays everywhere)</option>
            <option value="av1">AV1 (smaller, RTX 40 and newer)</option>
          </select>
        </label>
        <label><input type="checkbox" bind:checked={config.clip.copy_to_clipboard} /> Copy each saved clip to the clipboard</label>
      </fieldset>

      <fieldset>
        <legend>Capture</legend>
        <label>
          Capture
          <select bind:value={config.capture.mode}>
            <option value="monitor">Monitor of the game</option>
            <option value="window">Game window</option>
          </select>
        </label>
        <label>
          Highest frame rate
          <select bind:value={config.capture.max_fps}>
            <option value={30}>30 fps</option>
            <option value={60}>60 fps</option>
          </select>
        </label>
        <label><input type="checkbox" bind:checked={config.capture.cursor} /> Show the mouse cursor</label>
      </fieldset>

      <fieldset>
        <legend>Audio</legend>
        <label><input type="radio" value="game_only" bind:group={config.audio.source} /> Game only</label>
        <label><input type="radio" value="system" bind:group={config.audio.source} /> All system audio</label>
        <label><input type="radio" value="off" bind:group={config.audio.source} /> No audio</label>
        <label><input type="checkbox" bind:checked={config.audio.microphone} /> Add my microphone</label>
        <label><input type="checkbox" bind:checked={config.audio.discord_voice} disabled={config.audio.source !== "game_only"} /> Add Discord voice chat</label>
        <label><input type="checkbox" bind:checked={config.audio.normalize} /> Even out the clip loudness</label>
        <label>
          Audio quality
          <select bind:value={config.audio.bitrate}>
            <option value={96_000}>96 kbps</option>
            <option value={128_000}>128 kbps</option>
            <option value={160_000}>160 kbps</option>
            <option value={192_000}>192 kbps</option>
          </select>
        </label>
      </fieldset>

      <fieldset>
        <legend>Save key</legend>
        <p>Save key: <kbd>{vkLabel(config.hotkey.save_vk)}</kbd></p>
        <button type="button" onclick={() => (listeningForKey = true)} disabled={listeningForKey}>
          {listeningForKey ? "Press a key (Esc cancels)" : "Change key"}
        </button>
      </fieldset>

      <fieldset>
        <legend>Confirmation</legend>
        <label><input type="checkbox" bind:checked={config.confirm.sound} /> Play a sound when a clip is saved</label>
        <label>
          Volume {config.confirm.volume}%
          <input type="range" min="0" max="100" bind:value={config.confirm.volume} disabled={!config.confirm.sound} />
        </label>
      </fieldset>

      <fieldset>
        <legend>Storage</legend>
        <label>
          Clip folder
          <input type="text" bind:value={config.storage.folder} placeholder="%USERPROFILE%\Videos\fn8" />
        </label>
        <label><input type="checkbox" bind:checked={capOn} /> Limit the clip folder size</label>
        {#if capOn}
          <label>Cap (GB) <input type="number" min="1" step="1" bind:value={capGb} required /></label>
          <p class="hint">When the folder is full, the oldest clips that are not favorites go to the Recycle Bin.</p>
        {/if}
      </fieldset>

      <fieldset>
        <legend>Games</legend>
        <label><input type="checkbox" bind:checked={config.games.auto_arm} /> Start the buffer when a game gets focus</label>
        <label>Always record (one .exe name per line) <textarea rows="3" bind:value={allowText}></textarea></label>
        <label>Never record (one .exe name per line) <textarea rows="3" bind:value={denyText}></textarea></label>
      </fieldset>

      <fieldset>
        <legend>Windows</legend>
        <label><input type="checkbox" bind:checked={config.start_with_windows} /> Start fn8 with Windows</label>
      </fieldset>

      <button type="submit">Save settings</button>
    </form>
  {/if}

  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
</section>
