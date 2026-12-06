<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app, checkUpdateNow, errorText, saveConfig, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { hasAv1 } from "../budget";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import KeysList from "../components/KeysList.svelte";
  import Mark from "../components/Mark.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Segmented from "../components/Segmented.svelte";
  import Select from "../components/Select.svelte";
  import Slider from "../components/Slider.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import Switch from "../components/Switch.svelte";
  import UpdateBar from "../components/UpdateBar.svelte";
  import { newEdits } from "../edits";
  import { codeToVk, format, isDriveRoot, isFunctionKey, mb, reservedKeyName, versionText, vkLabel } from "../format";
  import type { IconName } from "../icons";
  import type { AppInfo, AudioSource, CaptureMode, Config, EncodeProfile, ExportPrediction, InputDevice, Theme } from "../types";
  import { checkButton } from "../update_check";

  // The settings (design/v2/spec.md section 7): one section at a time, one
  // row for each setting, a help glyph for each explanation. A change
  // applies at once: the config file is written on each change.

  let { section, startTest = false }: { section: string; startTest?: boolean } = $props();

  const SECTIONS = ["Clip", "Capture", "Audio", "Save", "Storage", "Games", "App"] as const;
  type Section = (typeof SECTIONS)[number];
  const KEYS: [string, string][] = [
    ["Tab", "Next"],
    ["Up/Down", "Section"],
    ["Ctrl+1", "Library"],
  ];
  /** Programs that also use F8 by default. */
  const F8_PROGRAMS: Record<string, string> = { "medal.exe": "Medal" };
  const TIP_CAP = "Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay.";
  const TIP_NO_CAP = "No storage cap is set, so fn8 never deletes clips.";
  /** The encoding profiles (WP-E1): the label and the tooltip of each segment. */
  const PROFILES: { value: EncodeProfile; label: string; tip: string }[] = [
    { value: "fluid", label: "Fluid", tip: "AV1 at 60 fps, and long clips get a smaller picture." },
    { value: "sharp", label: "Sharp", tip: "AV1 with the largest picture, and long clips drop to 30 fps." },
    { value: "classic", label: "Classic", tip: "H.264 plays on every phone and PC." },
  ];
  /** "Buffer restarts" shows this long. */
  const RESTART_NOTICE_MS = 4_000;

  const current = $derived<Section>(SECTIONS.find((name) => name.toLowerCase() === section) ?? "Clip");
  const config = $derived(app.config);

  let info = $state<AppInfo | null>(null);
  let notSaved = $state(false);
  let restarts = $state(false);
  let restartTimer: number | undefined;
  let output = $state<ExportPrediction | null>(null);
  let customLimit = $state(false);
  let storageFolder = $state("");

  type KeyNotice = { kind: "ok" | "warning" | "error"; title: string; detail?: string; tip: string; retry?: boolean };
  let listening = $state(false);
  let testing = $state(false);
  let keyNotice = $state<KeyNotice | null>(null);
  let clash = $state<string | null>(null);

  let addMenu = $state<"allow" | "deny" | null>(null);
  let addItems = $state<(MenuItem | null)[]>([]);
  let sectionList = $state<HTMLElement | null>(null);
  let profileGroup = $state<HTMLElement | null>(null);
  /** The active microphones. `null`: not read yet, or the list failed. */
  let devices = $state<InputDevice[] | null>(null);

  async function update(change: (config: Config) => void, restartsBuffer = false) {
    if (!config) return;
    const next = structuredClone($state.snapshot(config)) as Config;
    change(next);
    try {
      await saveConfig(next);
      notSaved = false;
      if (restartsBuffer && app.status?.state === "buffering") {
        restarts = true;
        clearTimeout(restartTimer);
        restartTimer = window.setTimeout(() => (restarts = false), RESTART_NOTICE_MS);
      }
    } catch (err) {
      notSaved = true;
      console.warn(errorText(err));
    }
  }

  // The output format of the recorder for this length, limit and profile: the
  // budget of the Rust side, with the screen as the source. The backend reads
  // the profile from the config and the AV1 support from the status.
  $effect(() => {
    if (!config) return;
    const seconds = config.clip.seconds;
    // Read here so that a new profile or a new AV1 report predicts again.
    void [config.clip.profile, app.status?.encoder];
    void backend
      .predictExport({
        source_width: Math.round(screen.width * devicePixelRatio),
        source_height: Math.round(screen.height * devicePixelRatio),
        source_fps: config.capture.max_fps,
        source_bytes: 1_000_000_000_000,
        source_duration_ms: seconds * 1000,
        edits: newEdits(seconds * 1000),
        keyframe_copy: false,
        target: { kind: "custom", limit_bytes: config.clip.limit_bytes, max_height: null, max_fps: null },
        audio_bitrate: config.audio.bitrate,
      })
      .then((p) => (output = p), () => (output = null));
  });

  $effect(() => {
    if (config && config.clip.limit_bytes !== 20_000_000 && config.clip.limit_bytes !== 50_000_000) customLimit = true;
  });

  $effect(() => {
    if (current === "Save" && config?.hotkey.save_vk === 0x77) {
      void backend.runningPrograms().then(
        (programs) => (clash = programs.map((p) => F8_PROGRAMS[p.exe.toLowerCase()]).find(Boolean) ?? null),
        () => (clash = null),
      );
    } else clash = null;
  });

  // The active microphones, read each time the Audio section opens.
  $effect(() => {
    if (current !== "Audio") return;
    void backend.listInputDevices().then(
      (list) => (devices = list),
      () => (devices = null),
    );
  });

  async function testKey() {
    if (!config || testing) return;
    testing = true;
    keyNotice = null;
    try {
      const result = await backend.testHotkey();
      keyNotice = result.pressed
        ? { kind: "ok", title: `${result.key_name} works`, tip: "fn8 received the key and played the save sound." }
        : { kind: "warning", title: "No key", detail: result.key_name, tip: "If the game runs as administrator, fn8 cannot see the key.", retry: true };
    } catch (err) {
      showSnack({ icon: "cross", text: errorText(err) === "the recorder is not running" ? "Not running" : "Failed" });
    }
    testing = false;
  }

  function onCaptureKey(event: KeyboardEvent) {
    if (!listening) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      listening = false;
      return;
    }
    const reserved = reservedKeyName(event.code);
    if (reserved) {
      keyNotice = { kind: "error", title: "Key not permitted", detail: reserved, tip: "Esc, Enter, Space and Tab control the UI, so fn8 cannot use them." };
      return;
    }
    const vk = codeToVk(event.code);
    if (vk === null) return;
    listening = false;
    keyNotice = isFunctionKey(vk)
      ? null
      : { kind: "warning", title: "Game key", detail: vkLabel(vk), tip: "Games and chat use this key, so a function key is safer." };
    void update((c) => (c.hotkey.save_vk = vk));
  }

  /** Arrow keys move the profile, like the Segmented control. */
  function onProfileKey(event: KeyboardEvent) {
    if (!config) return;
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const index = PROFILES.findIndex((option) => option.value === config.clip.profile);
    const next = PROFILES[(index + step + PROFILES.length) % PROFILES.length].value;
    void update((c) => (c.clip.profile = next), true);
    requestAnimationFrame(() => profileGroup?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  }

  async function openAdd(list: "allow" | "deny") {
    let running: string[] = [];
    try {
      running = (await backend.runningPrograms()).filter((p) => p.window).map((p) => p.exe);
    } catch {
      running = [];
    }
    const taken = new Set((config?.games[list] ?? []).map((exe) => exe.toLowerCase()));
    const add = (exe: string) => update((c) => c.games[list].push(exe));
    addItems = [
      ...running.filter((exe) => !taken.has(exe.toLowerCase())).map((exe): MenuItem => ({ label: exe, run: () => add(exe) })),
      ...(running.length > 0 ? [null] : []),
      {
        label: "Other",
        run: () =>
          void backend.pickProgram().then((exe) => {
            if (exe) void add(exe);
          }),
      },
    ];
    addMenu = list;
  }

  async function changeFolder() {
    const folder = await backend.pickFolder(storageFolder || null).catch(() => null);
    if (!folder) return;
    await update((c) => (c.storage.folder = folder));
    storageFolder = folder;
    showSnack({ icon: "info", text: "Folder changed" });
  }

  /** The compare form of a folder: no case, `\` separators, no separator at the end. */
  const folderKey = (path: string) => path.trim().replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();

  async function addGameFolder() {
    const folder = await backend.pickFolder(null).catch(() => null);
    if (!folder) return;
    if (isDriveRoot(folder)) {
      showSnack({ icon: "cross", text: "Not a game folder" });
      return;
    }
    if ((config?.games.folders ?? []).some((known) => folderKey(known) === folderKey(folder))) return;
    await update((c) => c.games.folders.push(folder));
  }

  function onSectionKey(event: KeyboardEvent) {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = SECTIONS[(SECTIONS.indexOf(current) + step + SECTIONS.length) % SECTIONS.length];
    location.hash = `#/settings/${next.toLowerCase()}`;
    void tick().then(() => sectionList?.querySelector<HTMLElement>('[aria-current="true"]')?.focus());
  }

  onMount(() => {
    void backend.appInfo().then((value) => (info = value));
    void backend.storageUsage().then((usage) => (storageFolder = usage.clip_folder));
    if (startTest) void tick().then(testKey);
    window.addEventListener("keydown", onCaptureKey, true);
    return () => window.removeEventListener("keydown", onCaptureKey, true);
  });

  const statusIcon = $derived<IconName>(
    app.status?.state === "buffering" ? "state-buffering" : app.status?.state === "saving" ? "state-saving" : app.status?.state === "error" ? "state-error" : "state-off",
  );
  const lowQuality = $derived(output?.output.below_quality_floor ?? false);
  /** The recorder runs H.264 because the graphics card has no AV1 encoder. */
  const noAv1 = $derived((config?.clip.profile ?? "classic") !== "classic" && !hasAv1(app.status ?? null));
  const audioOff = $derived(config ? config.audio.source === "off" && !config.audio.microphone : false);
  const savedMic = $derived(config?.audio.microphone_device ?? null);
  /** The saved microphone is not active now: fn8 records the default device. */
  const micMissing = $derived(savedMic !== null && devices !== null && !devices.some((d) => d.id === savedMic));
  const micOptions = $derived.by(() => {
    const list = devices ?? [];
    const fallback = list.find((d) => d.is_default);
    const options = [
      { value: "", label: fallback ? `Default · ${fallback.name}` : "Default" },
      ...list.map((d) => ({ value: d.id, label: d.name })),
    ];
    if (savedMic !== null && !list.some((d) => d.id === savedMic)) options.push({ value: savedMic, label: micMissing ? "Missing" : "…" });
    return options;
  });
</script>

{#snippet row(name: string, tip: string, control: import("svelte").Snippet)}
  <div class="setting">
    <div class="setting-name"><span>{name}</span><Help subject={name} text={tip} /></div>
    <div class="setting-control">{@render control()}</div>
  </div>
{/snippet}

{#snippet programs(list: "allow" | "deny", label: string)}
  {#if config}
    {#each config.games[list] as exe, index (exe)}
      <span class="exe"
        ><span data-content>{exe}</span><button
          type="button"
          aria-label="Remove {exe}"
          onclick={() => update((c) => c.games[list].splice(index, 1))}><Icon name="cross" /></button
        ></span
      >
    {/each}
    <span class="menu-anchor">
      <button class="icon-btn" type="button" aria-label="Add program to {label}" title="Add program to {label}" aria-haspopup="menu" onclick={() => openAdd(list)}
        ><Icon name="plus" /></button
      >
      {#if addMenu === list}
        <Menu items={addItems} aria="Add program" end onclose={() => (addMenu = null)} />
      {/if}
    </span>
  {/if}
{/snippet}

{#snippet gameFolders()}
  {#if config}
    {#each config.games.folders as folder, index (folder)}
      <span class="exe exe--path"
        ><span data-content title={folder}>{folder}</span><button
          type="button"
          aria-label="Remove {folder}"
          onclick={() => update((c) => c.games.folders.splice(index, 1))}><Icon name="cross" /></button
        ></span
      >
    {/each}
    <button class="icon-btn" type="button" aria-label="Add game folder" title="Add game folder" onclick={addGameFolder}><Icon name="plus" /></button>
  {/if}
{/snippet}

<div class="settings-body">
  <aside class="sidebar" aria-label="Sections">
    <nav class="sidebar-section">
      <span class="label">Settings</span>
      <ul bind:this={sectionList}>
        {#each SECTIONS as name (name)}
          <li>
            <a
              class="nav-item"
              href="#/settings/{name.toLowerCase()}"
              aria-current={name === current ? "true" : undefined}
              tabindex={name === current ? 0 : -1}
              onkeydown={onSectionKey}><span>{name}</span></a
            >
          </li>
        {/each}
      </ul>
    </nav>
  </aside>
  <div class="settings-pane">
    {#if config}
      {@const c = config}
      <section class="settings-group" aria-label={current}>
        <h2 class="day-header"><span class="label">{current}</span></h2>
        {#if notSaved}
          <InfoBar kind="error" title="Settings not saved" detail={info?.config_path ?? ""} tip="fn8 cannot write the settings file." />
        {/if}

        {#if current === "Clip"}
          {#snippet length()}
            <Select
              options={[15, 30, 45, 60, 90, 120].map((s) => ({ value: s, label: `${s} s` }))}
              value={c.clip.seconds}
              aria="Length"
              onchange={(value) => update((next) => (next.clip.seconds = value), true)}
            />
          {/snippet}
          {@render row("Length", "fn8 keeps this much of the game in memory.", length)}
          {#snippet limit()}
            <Segmented
              options={[
                { value: "20", label: "20 MB" },
                { value: "50", label: "50 MB" },
                { value: "custom", label: "Custom" },
              ]}
              value={customLimit ? "custom" : String(c.clip.limit_bytes / 1_000_000)}
              aria="Limit"
              onchange={(value) => {
                customLimit = value === "custom";
                if (value !== "custom") void update((next) => (next.clip.limit_bytes = Number(value) * 1_000_000), true);
              }}
            />
            {#if customLimit}
              <input
                class="input input--number"
                type="number"
                min="1"
                max="1000"
                aria-label="Limit in MB"
                value={c.clip.limit_bytes / 1_000_000}
                onchange={(event) => {
                  const value = Math.min(Math.max(Math.round(event.currentTarget.valueAsNumber || 25), 1), 1000);
                  void update((next) => (next.clip.limit_bytes = value * 1_000_000), true);
                }}
              /><span class="field-unit">MB</span>
            {/if}
          {/snippet}
          {@render row("Limit", "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.", limit)}
          {#snippet profile()}
            {#if noAv1}
              <Mark kind="warning" /><span data-content>No AV1</span><Help subject="No AV1" text="This graphics card has no AV1 encoder, so fn8 uses H.264." />
            {/if}
            <div class="segmented profile-options" role="radiogroup" aria-label="Profile" bind:this={profileGroup}>
              {#each PROFILES as option (option.value)}
                <span class="profile-option"
                  ><button
                    class="segment"
                    type="button"
                    role="radio"
                    aria-checked={option.value === c.clip.profile}
                    tabindex={option.value === c.clip.profile ? 0 : -1}
                    onclick={() => update((next) => (next.clip.profile = option.value), true)}
                    onkeydown={onProfileKey}>{option.label}</button
                  ><Help subject={option.label} text={option.tip} /></span
                >
              {/each}
            </div>
            <span data-content>{output ? format(output.output.width, output.output.height, output.output.fps) : ""}</span>
          {/snippet}
          {@render row(
            "Profile",
            output && output.video_bitrate !== null
              ? `The picture that fits this length and limit, at video ${(output.video_bitrate / 1_000_000).toFixed(2)} Mbps and ${mb(output.predicted_bytes).replace(/\.\d$/, "")} MB of memory.`
              : "The picture that fits this length and limit.",
            profile,
          )}
          {#if lowQuality}
            <InfoBar
              kind="warning"
              title="Low quality"
              tip="{c.clip.seconds} s is long for {c.clip.limit_bytes / 1_000_000} MB, so use a shorter length or a higher limit."
            />
          {/if}
          {#snippet autoCopy()}
            <Switch aria="Auto copy" checked={c.clip.copy_to_clipboard} onchange={(on) => update((next) => (next.clip.copy_to_clipboard = on))} />
          {/snippet}
          {@render row("Auto copy", "After each save, press Ctrl+V in Discord.", autoCopy)}
          {#if restarts}
            <InfoBar kind="info" title="Buffer restarts" tip="The buffer starts again with the new settings." />
          {/if}
        {:else if current === "Capture"}
          {#snippet source()}
            <Segmented
              options={[
                { value: "window" as CaptureMode, label: "Window" },
                { value: "monitor" as CaptureMode, label: "Monitor" },
              ]}
              value={c.capture.mode}
              aria="Source"
              onchange={(value) => update((next) => (next.capture.mode = value))}
            />
          {/snippet}
          {@render row("Source", "Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s.", source)}
          {#snippet maxFps()}
            <Select
              options={[60, 30].map((f) => ({ value: f, label: String(f) }))}
              value={c.capture.max_fps}
              aria="Max FPS"
              onchange={(value) => update((next) => (next.capture.max_fps = value))}
            />
          {/snippet}
          {@render row("Max FPS", "fn8 uses 30 fps when a long clip needs it to stay sharp.", maxFps)}
          {#snippet pointer()}
            <Switch aria="Pointer" checked={c.capture.cursor} onchange={(on) => update((next) => (next.capture.cursor = on))} />
          {/snippet}
          {@render row("Pointer", "Shows the mouse pointer in the clip.", pointer)}
        {:else if current === "Audio"}
          {#snippet source()}
            <Segmented
              options={[
                { value: "game_only" as AudioSource, label: "Game" },
                { value: "system" as AudioSource, label: "System" },
                { value: "off" as AudioSource, label: "Off" },
              ]}
              value={c.audio.source}
              aria="Source"
              onchange={(value) => update((next) => (next.audio.source = value))}
            />
          {/snippet}
          {@render row("Source", "Game keeps music players and browsers out of the clip.", source)}
          {#snippet discord()}
            <Switch
              aria="Discord voice"
              checked={c.audio.discord_voice}
              disabled={c.audio.source !== "game_only"}
              onchange={(on) => update((next) => (next.audio.discord_voice = on))}
            />
          {/snippet}
          {@render row(
            "Discord voice",
            c.audio.source === "game_only" ? "Adds the voice chat of Discord to each clip." : "System audio already has the voice chat.",
            discord,
          )}
          {#snippet microphone()}
            <Switch aria="Microphone" checked={c.audio.microphone} onchange={(on) => update((next) => (next.audio.microphone = on))} />
          {/snippet}
          {@render row("Microphone", "Adds the microphone, which fn8 opens only while the buffer is on.", microphone)}
          {#snippet micDevice()}
            {#if micMissing}<Mark kind="warning" />{/if}
            <Select
              options={micOptions}
              value={c.audio.microphone_device ?? ""}
              aria="Mic device"
              disabled={!c.audio.microphone}
              onchange={(value) => update((next) => (next.audio.microphone_device = value === "" ? null : value))}
            />
          {/snippet}
          {@render row(
            "Mic device",
            micMissing ? "This microphone is not connected, so fn8 records the default device." : "The microphone that fn8 adds to each clip.",
            micDevice,
          )}
          {#snippet loudness()}
            <Switch aria="Loudness" checked={c.audio.normalize} disabled={audioOff} onchange={(on) => update((next) => (next.audio.normalize = on))} />
          {/snippet}
          {@render row("Loudness", "fn8 sets each saved clip to a common loudness.", loudness)}
          {#snippet bitrate()}
            <Select
              options={[96, 128, 160, 192].map((k) => ({ value: k * 1000, label: `${k} kbps` }))}
              value={c.audio.bitrate}
              aria="Bitrate"
              disabled={audioOff}
              onchange={(value) => update((next) => (next.audio.bitrate = value))}
            />
          {/snippet}
          {@render row("Bitrate", "A higher value leaves less of the size limit for the picture.", bitrate)}
        {:else if current === "Save"}
          {#snippet key()}
            <span class="keycap" class:keycap--listening={listening || testing} data-content>{vkLabel(c.hotkey.save_vk)}</span>
            {#if listening}
              <button class="btn" type="button" onclick={() => (listening = false)}>Cancel<span class="hint">Esc</span></button>
            {:else}
              <button class="btn" type="button" disabled={testing} onclick={() => ((listening = true), (keyNotice = null))}>Change</button>
              <button class="btn" type="button" disabled={testing || !app.status} onclick={testKey}>Test</button>
            {/if}
          {/snippet}
          {@render row("Key", listening ? "Press the new key, or press Esc to cancel." : "The game also receives this key.", key)}
          {#if keyNotice}
            {@const n = keyNotice}
            <InfoBar kind={n.kind} title={n.title} detail={n.detail} tip={n.tip}>
              {#snippet actions()}
                {#if n.retry}<button class="btn" type="button" onclick={testKey}>Retry</button>{/if}
              {/snippet}
            </InfoBar>
          {:else if clash}
            <InfoBar kind="warning" title="F8 clash" detail={clash} tip="{clash} is running and also uses F8, so change the key in one program." />
          {/if}
          {#snippet sound()}
            <Switch aria="Sound" checked={c.confirm.sound} onchange={(on) => update((next) => (next.confirm.sound = on))} />
          {/snippet}
          {@render row("Sound", "fn8 plays a short sound when the clip is on the disk.", sound)}
          {#snippet volume()}
            <Slider value={c.confirm.volume} aria="Volume" onchange={(value) => update((next) => (next.confirm.volume = value))} />
            <span data-content>{c.confirm.volume}</span>
            <button class="icon-btn" type="button" aria-label="Play sound" title="Play sound" onclick={() => backend.playSaveSound(c.confirm.volume)}
              ><Icon name="play" /></button
            >
          {/snippet}
          {@render row("Volume", "The volume of the save sound and the error sound.", volume)}
        {:else if current === "Storage"}
          {#snippet folder()}
            <span class="path" data-content>{c.storage.folder ?? storageFolder}</span>
            <button class="btn" type="button" onclick={changeFolder}>Change</button>
            <button class="btn" type="button" onclick={() => backend.openFolder(c.storage.folder ?? storageFolder)}>Open</button>
          {/snippet}
          {@render row("Folder", "New clips go here, and fn8 does not move old clips.", folder)}
          {#snippet cap()}
            <input
              class="input input--number"
              type="number"
              min="1"
              aria-label="Cap in GB"
              disabled={c.storage.cap_bytes === null}
              value={Math.round((c.storage.cap_bytes ?? 50_000_000_000) / 1_000_000_000)}
              onchange={(event) => {
                const value = Math.max(Math.round(event.currentTarget.valueAsNumber || 50), 1);
                void update((next) => (next.storage.cap_bytes = value * 1_000_000_000));
              }}
            /><span class="field-unit">GB</span>
            <Switch
              aria="Cap"
              checked={c.storage.cap_bytes !== null}
              onchange={(on) => update((next) => (next.storage.cap_bytes = on ? 50_000_000_000 : null))}
            />
          {/snippet}
          {@render row("Cap", c.storage.cap_bytes === null ? TIP_NO_CAP : TIP_CAP, cap)}
        {:else if current === "Games"}
          {#snippet autoStart()}
            <Switch aria="Auto start" checked={c.games.auto_arm} onchange={(on) => update((next) => (next.games.auto_arm = on))} />
          {/snippet}
          {@render row("Auto start", "The buffer starts when a game window has focus and stays on until the game closes.", autoStart)}
          {#snippet now()}
            <Icon name={statusIcon} /><span data-content>{app.status?.game ?? "None"}</span>
          {/snippet}
          {@render row("Now", "fn8 records this game now.", now)}
          {@render row("Folders", "Folders with games that have no launcher: each folder inside is one game.", gameFolders)}
          {#snippet always()}{@render programs("allow", "Always")}{/snippet}
          {@render row("Always", "Programs that always start the buffer when they have focus.", always)}
          {#snippet never()}{@render programs("deny", "Never")}{/snippet}
          {@render row("Never", "Programs that never start the buffer, also when they are in Always.", never)}
        {:else}
          {#snippet startup()}
            <Switch aria="Startup" checked={c.start_with_windows} onchange={(on) => update((next) => (next.start_with_windows = on))} />
          {/snippet}
          {@render row("Startup", "fn8 starts in the tray with Windows and opens no window.", startup)}
          {#snippet theme()}
            <Select
              options={[
                { value: "dark" as Theme, label: "Dark" },
                { value: "light" as Theme, label: "Light" },
                { value: "system" as Theme, label: "System" },
              ]}
              value={c.ui.theme}
              aria="Theme"
              onchange={(value) => update((next) => (next.ui.theme = value))}
            />
          {/snippet}
          {@render row("Theme", "Dark is black and light is white.", theme)}
          {#snippet configFile()}
            <span class="path" data-content>{info?.config_path ?? ""}</span>
            <button class="btn" type="button" disabled={!info?.config_path} onclick={() => backend.openConfig()}>Open</button>
          {/snippet}
          {@render row("Config", "A change applies at once, and fn8 keeps the comments in the file.", configFile)}
          {#snippet version()}
            {@const check = app.updateCheck}
            {@const button = checkButton(info?.sha ?? null, check)}
            {#if check.kind === "none"}
              <span class="check-state"><Mark kind="ok" /><span>Up to date</span></span>
            {:else if check.kind === "failed"}
              <span class="check-state"><Mark kind="warning" /><span>Check failed</span><Help subject="Check failed" text={check.error} /></span>
            {/if}
            <span data-content>{info ? versionText(info.version, info.sha) : ""}</span>
            <button class="btn" type="button" disabled={!info || button.disabled} title={button.tip} onclick={() => void checkUpdateNow()}>{button.label}</button>
          {/snippet}
          {@render row("Version", info !== null && info.sha === null ? "Only the installed fn8 updates." : "The installed version and its git commit.", version)}
          {#snippet onlineCheck()}
            <Switch aria="Online check" checked={c.updates.check_online} onchange={(on) => update((next) => (next.updates.check_online = on))} />
          {/snippet}
          {@render row("Online check", "Looks for new fn8 releases on GitHub.", onlineCheck)}
          <UpdateBar />
        {/if}
      </section>
    {/if}
  </div>
</div>
{#if app.keysOpen}<KeysList items={KEYS} />{/if}
<StatusBar mode="Settings"><span data-content>fn8 {info?.version ?? ""}</span></StatusBar>

<style>
  /* The profile segments each carry their own help glyph, so they stand apart. */
  .profile-options {
    gap: var(--space-2);
  }

  .profile-option,
  .check-state {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  /* The result of the update check stands apart from the version. */
  .check-state {
    margin-right: var(--space-2);
  }
</style>
