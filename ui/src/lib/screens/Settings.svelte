<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app, checkUpdateNow, errorText, keepSettingsSection, loadConfig, runPcCheck, saveConfig, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { clipEncode, hasAv1, MAX_BITS_PER_PIXEL, MIN_BITS_PER_PIXEL, NO_AV1_MARK, profileEncoding, resolutionHeight } from "../budget";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import KeyRecorder from "../components/KeyRecorder.svelte";
  import KeysList from "../components/KeysList.svelte";
  import Mark, { type MarkKind } from "../components/Mark.svelte";
  import MicLevel from "../components/MicLevel.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Segmented from "../components/Segmented.svelte";
  import Select from "../components/Select.svelte";
  import Slider from "../components/Slider.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import Switch from "../components/Switch.svelte";
  import UpdateBar from "../components/UpdateBar.svelte";
  import { newEdits } from "../edits";
  import { chordLabel, clipLength, format, gb, isFunctionKey, keyClash, KEY_ROLES, type KeyChord, type KeyRole, limitMb, mbps, VK_XBUTTON1, VK_XBUTTON2, versionText } from "../format";
  import { FOLDER_TITLE, LogExporter, type LogExportView, LOGS_TIP, pressTime, pressView, shortPath, zipText } from "../logs";
  import { TIP_MICROPHONE } from "../mic_level";
  import PcFindings from "../components/PcFindings.svelte";
  import { countFindings, LEVELS, sortFindings, TIP_FOUND, TIP_LAST_RUN, TITLE_RUN } from "../pc_check";
  import { downloadPercent, FAILED_TIPS } from "../subtitles";
  import type {
    AppInfo,
    AudioSource,
    CaptureMode,
    Config,
    EncodeProfile,
    EncoderSpeed,
    ExportPrediction,
    ExportTarget,
    GpuInfo,
    InputDevice,
    Resolution,
    SizeMode,
    Theme,
  } from "../types";
  import { checkButton } from "../update_check";
  import GamesSection, { GAMES_KEYS } from "./GamesSection.svelte";
  import HighlightsSection from "./HighlightsSection.svelte";
  import VoicesSection from "./VoicesSection.svelte";

  // The settings (design/v2/spec.md section 7): one section at a time, one
  // row for each setting, a help glyph for each explanation. A change
  // applies at once: the config file is written on each change.

  // `startChange`: the row Key opens in the state of `Change` (`Change key` of a PC check finding, spec section 21.4).
  let { section, startTest = false, startChange = false }: { section: string; startTest?: boolean; startChange?: boolean } = $props();

  // `Highlights` is between `Games` and `Subtitles` (spec section 20.4). `PC check` is between `Subtitles` and `App`: the 3 places of a diagnosis are together (spec section 21.4).
  const SECTIONS = ["Clip", "Capture", "Audio", "Save", "Storage", "Games", "Highlights", "Subtitles", "PC check", "App"] as const;
  type Section = (typeof SECTIONS)[number];
  /** The address part of a section: `pc-check` for `PC check`. */
  const slug = (name: Section) => name.toLowerCase().replace(" ", "-");
  const KEYS: [string, string][] = [
    ["Tab", "Next"],
    ["Up/Down", "Section"],
    ["Q", "Queue"],
    ["Ctrl+1", "Library"],
  ];
  /** Programs that also use F8 by default. */
  const F8_PROGRAMS: Record<string, string> = { "medal.exe": "Medal" };
  const TIP_DESKTOP = "fn8 records the desktop while no game runs, so the buffer and the microphone stay on.";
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
  /** The rows of Settings > Clip of design/v2/spec.md section 15.5. */
  const RESOLUTIONS: { value: Resolution; label: string }[] = [
    { value: "auto", label: "Auto" },
    { value: "720p", label: "720p" },
    { value: "1080p", label: "1080p" },
    { value: "1440p", label: "1440p" },
    { value: "2160p", label: "4K" },
  ];
  const SIZE_MODES: { value: SizeMode; label: string }[] = [
    { value: "limit", label: "Limit" },
    { value: "bitrate", label: "Bitrate" },
    { value: "quality", label: "Quality" },
  ];
  const FLOOR_MODES = [
    { value: "auto", label: "Auto" },
    { value: "custom", label: "Custom" },
  ];
  const LENGTHS = [15, 30, 45, 60, 90, 120, 180, 240, 300].map((s) => ({ value: s, label: clipLength(s) }));
  const FRAME_RATES = [30, 60, 120, 144, 240].map((fps) => ({ value: fps, label: String(fps) }));
  const AUDIO_BITRATES = [96, 128, 160, 192, 256, 320].map((kbps) => ({ value: kbps * 1000, label: `${kbps} kbps` }));
  const SPEEDS: { value: EncoderSpeed; label: string }[] = [
    { value: "fast", label: "Fast" },
    { value: "balanced", label: "Balanced" },
    { value: "slow", label: "Slow" },
  ];
  /** The limits in MB without and with Advanced mode; the custom field accepts 1 MB up to the last. */
  const LIMITS = [20, 50];
  const LIMITS_ADVANCED = [20, 50, 100, 500, 1000];
  const MAX_LIMIT_MB = 50;
  const MAX_LIMIT_MB_ADVANCED = 10_000;
  const TIP_ENCODER = "The encoder that the recorder uses now.";
  const NO_ENCODER = "No video encoder on this GPU";
  /** `Undo` of `Remove` of the speech model works this long (fn8_subtitles::REMOVE_UNDO). */
  const MODEL_UNDO_MS = 8_000;
  /** The choices of `Long length` (clip.long_seconds): 1, 2, 3 and 5 minutes. */
  const LONG_LENGTHS = [60, 120, 180, 300].map((seconds) => ({ value: seconds, label: `${seconds / 60} min` }));

  const current = $derived<Section>(SECTIONS.find((name) => slug(name) === section) ?? "Clip");
  // The tray item `Settings` and Ctrl+, open the section that was open last (spec section 21.8).
  $effect(() => keepSettingsSection(slug(current)));
  // `Change key` of a PC check finding: the row Key waits for the new key, as after a click on `Change`.
  $effect(() => {
    if (startChange && current === "Save") listen("save", true);
  });
  const config = $derived(app.config);

  let info = $state<AppInfo | null>(null);
  let notSaved = $state(false);
  let restarts = $state(false);
  let restartTimer: number | undefined;
  let output = $state<ExportPrediction | null>(null);
  /** The user selected `Custom` in `Limit`: the field shows also for 20 MB or 50 MB. */
  let customLimit = $state(false);
  /** The graphics cards for the row `GPU`. `null`: not read yet, or the list failed. */
  let gpus = $state<GpuInfo[] | null>(null);
  let gpuOpen = $state(false);
  let gpuButton = $state<HTMLButtonElement | null>(null);
  let storageFolder = $state("");

  type KeyNotice = { kind: "ok" | "warning" | "error"; title: string; detail?: string; tip: string; retry?: boolean };
  /** The row whose key recorder waits for a new key (`Key`, `Long key`, `Mark key`, `Push to talk`): one at a time, so 2 rows never take the same press. */
  let listeningRole = $state<KeyRole | null>(null);
  /** The key whose test runs. */
  let testing = $state<KeyRole | null>(null);
  /** The last notice of each key row. */
  let notices = $state<Record<KeyRole, KeyNotice | null>>({ save: null, long: null, talk: null, bookmark: null });
  /** A program that also uses F8, and the row whose key is F8 alone. */
  let clash = $state<{ program: string; role: KeyRole } | null>(null);

  let sectionList = $state<HTMLElement | null>(null);
  let profileGroup = $state<HTMLElement | null>(null);
  /** The active microphones. `null`: not read yet, or the list failed. */
  let devices = $state<InputDevice[] | null>(null);
  /** The time of the last `Remove` of the speech model: Ctrl+Z and `Undo` bring it back within 8 s. */
  let modelRemovedAt = 0;
  /** The log folder of the row `Logs`. `null`: not read yet, or `log_folder` failed: no path, and `Open` is disabled. */
  let logFolder = $state<string | null>(null);
  let logExport = $state<LogExportView>({ running: false, failure: null });
  /** `Export` and `Retry` of the row `Logs` (spec section 19.4): one export at a time, then a snackbar or an info bar. */
  const logExporter = new LogExporter(
    () => backend.exportLogs(),
    (view) => (logExport = view),
    (made) =>
      showSnack({
        icon: "check",
        text: made.copied ? "Copied" : "Saved",
        detail: zipText(made),
        keys: made.copied ? ["Ctrl", "V"] : undefined,
        action: { label: "Folder", title: FOLDER_TITLE, run: () => void backend.openFolder(made.path) },
      }),
  );
  /** The row `Last F8`: the last press of the save key in the status of the recorder. */
  const press = $derived(pressView(app.status));

  async function openLogFolder() {
    try {
      await backend.openLogFolder();
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  // The info bar of a failed export goes away when the user opens a different section (spec section 19.6 rule 3).
  $effect(() => {
    void current;
    logExporter.dismiss();
  });

  /** `Download`, `Retry` and `Cancel` of the row `Model` (spec section 18.10). */
  async function modelAction(run: () => Promise<unknown>) {
    try {
      await run();
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** `Remove` of the speech model: `Auto subtitles` goes off, and the snackbar `Model removed` has `Undo` for 8 s. */
  async function removeModel() {
    try {
      app.model = await backend.removeSubtitleModel();
      await loadConfig();
      modelRemovedAt = Date.now();
      showSnack({ icon: null, text: "Model removed", undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: () => void undoRemoveModel() } });
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  async function undoRemoveModel() {
    if (Date.now() - modelRemovedAt > MODEL_UNDO_MS) return;
    modelRemovedAt = 0;
    try {
      app.model = await backend.undoRemoveSubtitleModel();
      await loadConfig();
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  /** Writes the config with `change`. Returns false when the file cannot be written. */
  async function update(change: (config: Config) => void, restartsBuffer = false): Promise<boolean> {
    if (!config) return false;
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
      return true;
    } catch (err) {
      notSaved = true;
      console.warn(errorText(err));
      return false;
    }
  }

  /**
   * The picture that fn8 records now (spec section 15.3 rule 4). A fixed height above the
   * picture of the game: the recorder records the game size, so its encoder line gives it.
   * Else the main screen.
   */
  const recorded = $derived.by(() => {
    const main = { width: Math.round(screen.width * devicePixelRatio), height: Math.round(screen.height * devicePixelRatio) };
    const fixed = config ? resolutionHeight(config.clip.resolution) : null;
    const status = app.status;
    const line = /(\d+)x(\d+) /.exec(status?.encoder ?? "");
    const recording = status?.state === "buffering" || status?.state === "saving";
    if (fixed !== null && recording && line && Number(line[2]) < Math.min(fixed, main.height)) return { width: Number(line[1]), height: Number(line[2]) };
    return main;
  });
  const encode = $derived(config ? clipEncode(config) : null);

  // The output format of the recorder for this length, size rule, resolution and profile:
  // the budget of the Rust side, with `recorded` as the picture. The backend reads the profile
  // and the settings from the config and the AV1 support from the status.
  $effect(() => {
    if (!config || !encode) return;
    const seconds = config.clip.seconds;
    const height = resolutionHeight(config.clip.resolution);
    const size = encode.size;
    const target: ExportTarget =
      size.kind === "limit"
        ? { kind: "custom", limit_bytes: size.bytes, max_height: height, max_fps: null }
        : size.kind === "bitrate"
          ? { kind: "bitrate", video_bitrate: size.bps, max_height: height, max_fps: null }
          : { kind: "quality", quality: size.quality, max_height: height, max_fps: null };
    // Read here so that a new profile or a new AV1 report predicts again.
    void [config.clip.profile, app.status?.encoder];
    void backend
      .predictExport({
        source_width: recorded.width,
        source_height: recorded.height,
        source_fps: encode.rule.max_fps,
        source_bytes: 1_000_000_000_000,
        source_duration_ms: seconds * 1000,
        edits: newEdits(seconds * 1000),
        keyframe_copy: false,
        target,
        audio_bitrate: encode.audio_bitrate,
      })
      .then((p) => (output = p), () => (output = null));
  });

  // The graphics cards, read each time the section Clip opens with Advanced on.
  $effect(() => {
    if (current !== "Clip" || !config?.advanced.enabled) return;
    void backend.listGpus().then(
      (list) => (gpus = list),
      () => (gpus = null),
    );
  });

  /** The limit in effect: Advanced off shows at most 50 MB (spec section 15.4). */
  const limitMaxMb = $derived(config?.advanced.enabled ? MAX_LIMIT_MB_ADVANCED : MAX_LIMIT_MB);
  const limitOptions = $derived([
    ...(config?.advanced.enabled ? LIMITS_ADVANCED : LIMITS).map((value) => ({ value: String(value), label: value === 1000 ? "1 GB" : `${value} MB` })),
    { value: "custom", label: "Custom" },
  ]);
  const limitValue = $derived.by(() => {
    const shown = Math.min(config?.clip.limit_bytes ?? 0, limitMaxMb * 1_000_000) / 1_000_000;
    return customLimit || !limitOptions.some((option) => option.value === String(shown)) ? "custom" : String(shown);
  });

  function chooseLimit(value: string) {
    customLimit = value === "custom";
    if (value !== "custom") void update((next) => (next.clip.limit_bytes = Number(value) * 1_000_000), true);
  }

  /** The custom limit: whole MB from 1 to 50 MB, or to 10000 MB with Advanced on. A value outside goes back into the range. */
  function setCustomLimit(input: HTMLInputElement) {
    const value = Math.min(Math.max(Math.round(input.valueAsNumber || 25), 1), limitMaxMb);
    input.value = String(value);
    void update((next) => (next.clip.limit_bytes = value * 1_000_000), true);
  }

  /** The keys of the config, `vk` 0 for a key that is not set. */
  function keysOf(c: Config): Record<KeyRole, KeyChord> {
    return {
      save: { vk: c.hotkey.save_vk, mods: c.hotkey.save_mods },
      long: { vk: c.hotkey.long_vk, mods: c.hotkey.long_mods },
      talk: { vk: c.audio.push_to_talk_vk, mods: c.audio.push_to_talk_mods },
      bookmark: { vk: c.hotkey.bookmark_vk, mods: c.hotkey.bookmark_mods },
    };
  }

  /** The row whose key is F8 alone (the default key of Medal too): the save key first. */
  const f8Role = $derived.by<KeyRole | null>(() => {
    if (!config) return null;
    const keys = keysOf(config);
    return KEY_ROLES.find((role) => keys[role].vk === 0x77 && keys[role].mods === 0) ?? null;
  });

  $effect(() => {
    const role = f8Role;
    if (current === "Save" && role !== null) {
      void backend.runningPrograms().then(
        (programs) => {
          const program = programs.map((p) => F8_PROGRAMS[p.exe.toLowerCase()]).find(Boolean);
          clash = program ? { program, role } : null;
        },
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

  /** The key recorder of `role` starts (`on`) or stops listening. A start stops the other recorders and clears the notices of all key rows. */
  function listen(role: KeyRole, on: boolean) {
    if (on) {
      listeningRole = role;
      notices = { save: null, long: null, talk: null, bookmark: null };
    } else if (listeningRole === role) listeningRole = null;
  }

  /** The name of each key in the tooltips of the info bar `Same key`. */
  const KEY_NAMES: Record<KeyRole, string> = { save: "The save key", long: "The long key", talk: "Push to talk", bookmark: "The mark key" };

  /** `Test` of the row `Key`, `Long key`, `Mark key` or `Push to talk`: the recorder takes the next press of that key and does not save or mark. */
  async function testKey(role: KeyRole = "save") {
    if (!config || testing) return;
    listeningRole = null;
    testing = role;
    notices[role] = null;
    try {
      const result = await backend.testHotkey(role);
      notices[role] = result.pressed
        ? {
            kind: "ok",
            title: `${result.key_name} works`,
            tip: role === "talk" ? "fn8 received the key, so the microphone records while it is held." : "fn8 received the key and played the save sound.",
          }
        : { kind: "warning", title: "No key", detail: result.key_name, tip: "If the game runs as administrator, fn8 cannot see the key.", retry: true };
    } catch (err) {
      showSnack({ icon: "cross", text: errorText(err) === "the recorder is not running" ? "Not running" : "Failed" });
    }
    testing = null;
  }

  /** A key of the key recorder of `role`: a key that another row uses is refused (`keyClash`); a letter or digit alone gets a warning, except for push to talk. */
  function pickKey(role: KeyRole, chord: KeyChord) {
    if (!config) return;
    const other = keyClash(role, chord, keysOf(config));
    if (other) {
      notices[role] = {
        kind: "error",
        title: "Same key",
        detail: chordLabel(chord.vk, chord.mods),
        tip: `${KEY_NAMES[other]} already uses this key, so pick a different one.`,
      };
      return;
    }
    const mouse = chord.vk === VK_XBUTTON1 || chord.vk === VK_XBUTTON2;
    notices[role] =
      role !== "talk" && chord.mods === 0 && !mouse && !isFunctionKey(chord.vk)
        ? { kind: "warning", title: "Game key", detail: chordLabel(chord.vk, chord.mods), tip: "Games and chat use this key, so a function key or Ctrl is safer." }
        : null;
    void update((c) => {
      if (role === "save") {
        c.hotkey.save_vk = chord.vk;
        c.hotkey.save_mods = chord.mods;
      } else if (role === "long") {
        c.hotkey.long_vk = chord.vk;
        c.hotkey.long_mods = chord.mods;
      } else if (role === "bookmark") {
        c.hotkey.bookmark_vk = chord.vk;
        c.hotkey.bookmark_mods = chord.mods;
      } else {
        c.audio.push_to_talk_vk = chord.vk;
        c.audio.push_to_talk_mods = chord.mods;
      }
    });
  }

  function reservedKey(role: KeyRole, key: string) {
    notices[role] = { kind: "error", title: "Key not permitted", detail: key, tip: "Esc, Enter, Space and Tab control the UI, so fn8 cannot use them." };
  }

  /** `Off` of the row `Long key` (the rings keep the clip length again), `Mark key` or `Push to talk` (the microphone records all the time again). */
  function keyOff(role: "long" | "bookmark" | "talk") {
    notices[role] = null;
    void update((c) => {
      if (role === "long") {
        c.hotkey.long_vk = 0;
        c.hotkey.long_mods = 0;
      } else if (role === "bookmark") {
        c.hotkey.bookmark_vk = 0;
        c.hotkey.bookmark_mods = 0;
      } else {
        c.audio.push_to_talk_vk = 0;
        c.audio.push_to_talk_mods = 0;
      }
    });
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

  async function changeFolder() {
    const folder = await backend.pickFolder(storageFolder || null).catch(() => null);
    if (!folder) return;
    await update((c) => (c.storage.folder = folder));
    storageFolder = folder;
    showSnack({ icon: "info", text: "Folder changed" });
  }

  function onSectionKey(event: KeyboardEvent) {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = SECTIONS[(SECTIONS.indexOf(current) + step + SECTIONS.length) % SECTIONS.length];
    location.hash = `#/settings/${slug(next)}`;
    void tick().then(() => sectionList?.querySelector<HTMLElement>('[aria-current="true"]')?.focus());
  }

  onMount(() => {
    void backend.appInfo().then((value) => (info = value));
    void backend.logFolder().then(
      (folder) => (logFolder = folder),
      (err) => console.warn(errorText(err)),
    );
    void backend.storageUsage().then((usage) => (storageFolder = usage.clip_folder));
    if (startTest) void tick().then(() => testKey("save"));
    // Ctrl+Z within 8 s of `Remove`: the model comes back (spec section 18.14, the snackbar `Model removed`).
    const onUndoKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey && event.key.toLowerCase() === "z") || modelRemovedAt === 0 || event.target instanceof HTMLInputElement) return;
      event.preventDefault();
      void undoRemoveModel();
    };
    window.addEventListener("keydown", onUndoKey);
    return () => {
      window.removeEventListener("keydown", onUndoKey);
    };
  });

  const lowQuality = $derived(output?.output.below_quality_floor ?? false);
  /** The recorder runs H.264 because the graphics card has no AV1 encoder. */
  const noAv1 = $derived((config?.clip.profile ?? "classic") !== "classic" && !hasAv1(app.status ?? null));
  /** The quality floor of the codec of the profile, in bits per pixel. */
  const codecFloor = $derived(MIN_BITS_PER_PIXEL[profileEncoding(config?.clip.profile ?? "fluid", hasAv1(app.status ?? null)).codec]);
  /** A fixed height above the source: fn8 records the source size (spec section 15.3 rule 6). */
  const aboveSource = $derived.by(() => {
    const fixed = config ? resolutionHeight(config.clip.resolution) : null;
    return fixed !== null && recorded.height < fixed;
  });
  const limitTip = $derived.by(() => {
    const mode = config?.advanced.enabled ? config.advanced.size_mode : "limit";
    if (mode !== "limit") return `Size is ${mode === "bitrate" ? "Bitrate" : "Quality"}, so a clip has no size limit and can be too large for Discord.`;
    return config?.advanced.enabled
      ? "Each new clip fits this limit, but fn8 uses no more than 0.2 bits per pixel."
      : "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.";
  });
  /** The tooltip of `Low quality`: the limit that a fixed size needs (spec section 15.3 rule 7), else the advice of version 2. */
  const lowQualityTip = $derived.by(() => {
    if (!config || !encode || !output) return "";
    const seconds = config.clip.seconds;
    const fixed = RESOLUTIONS.find((r) => r.value === config.clip.resolution && r.value !== "auto");
    const size = encode.size;
    if (size.kind === "bitrate") return `${mbps(size.bps)} Mbps is low for this picture, so use a smaller resolution or a higher bitrate.`;
    if (size.kind === "quality" || !fixed) return `${clipLength(seconds)} is long for ${limitMb(size.kind === "limit" ? size.bytes : 0)} MB, so use a shorter length or a higher limit.`;
    const floor = encode.rule.min_bits_per_pixel ?? codecFloor;
    const { width, height, fps } = output.output;
    const needMb = Math.ceil(((floor * width * height * fps + encode.audio_bitrate) * seconds) / 8 / 0.95 / 1_000_000);
    return `${fixed.label} needs ${needMb} MB for ${clipLength(seconds)}, so use Auto or a higher limit.`;
  });
  const profileTip = $derived.by(() => {
    if (!output || !encode) return "How fn8 encodes each clip.";
    if (encode.size.kind === "quality") {
      const { width, height, fps } = output.output;
      const most = Math.round((2 * MAX_BITS_PER_PIXEL * width * height * fps * (config?.clip.seconds ?? 30)) / 8 / 1_000_000);
      return `How fn8 encodes each clip, now with ${most} MB of memory at most.`;
    }
    if (output.video_bitrate === null) return "How fn8 encodes each clip.";
    return `How fn8 encodes each clip, now at video ${mbps(output.video_bitrate)} Mbps and ${Math.round(output.predicted_bytes / 1_000_000)} MB of memory.`;
  });
  /** The memory of the buffer with the long key at the bitrate of now: the ring keeps the longer of the 2 lengths (fn8::settings::RunSettings::ring_seconds). */
  const longMemoryTip = $derived.by(() => {
    if (!config || !output || !encode) return "";
    const keep = Math.max(config.clip.seconds, config.clip.long_seconds);
    const { width, height, fps } = output.output;
    const video = encode.size.kind === "quality" || output.video_bitrate === null ? 2 * MAX_BITS_PER_PIXEL * width * height * fps : output.video_bitrate;
    const megabytes = Math.round(((video + encode.audio_bitrate) * keep) / 8 / 1_000_000);
    const length = LONG_LENGTHS.find((option) => option.value === config.clip.long_seconds)?.label ?? clipLength(config.clip.long_seconds);
    return `About ${megabytes} MB of memory at ${length}.`;
  });
  const sizeTip = $derived.by(() => {
    if (config?.advanced.size_mode === "bitrate" && output) {
      return `Each clip of ${clipLength(config.clip.seconds)} is ${(output.predicted_bytes / 1_000_000).toFixed(1)} MB at this bitrate, and fn8 keeps that much in memory.`;
    }
    if (config?.advanced.size_mode === "quality") return "100 is the best picture, and the size of a clip depends on the game.";
    return "Limit fits each clip to a size, Bitrate sets the video bitrate, and Quality keeps one picture quality.";
  });
  /** A saved graphics card that is not in the PC: fn8 uses Auto, and the config keeps the name. */
  const gpuMissing = $derived(config?.advanced.gpu != null && gpus !== null && !gpus.some((gpu) => gpu.name === config?.advanced.gpu));
  const gpuItems = $derived<MenuItem[]>([
    { label: "Auto", checked: config?.advanced.gpu == null, run: () => void update((next) => (next.advanced.gpu = null), true) },
    ...(gpus ?? []).map((gpu) => ({
      label: gpu.name,
      data: { detail: gpu.av1 ? "AV1 · H.264" : gpu.h264 ? "H.264" : "None", title: gpu.name },
      checked: config?.advanced.gpu === gpu.name,
      disabled: !gpu.h264,
      run: () => void update((next) => (next.advanced.gpu = gpu.name), true),
    })),
  ]);
  /** The row `Encoder` (spec section 15.6): the encoder line of the recorder and its state. */
  const encoderView = $derived.by((): { text: string; mark: MarkKind | null; tip: string; off: boolean } => {
    const status = app.status;
    if (status?.state === "error") {
      const tip = status.error === NO_ENCODER ? "This graphics card has no video encoder, so select a different GPU." : TIP_ENCODER;
      return { text: status.error ?? "Error", mark: "fail", tip, off: false };
    }
    if (!status || status.encoder === "") return { text: "Off", mark: null, tip: TIP_ENCODER, off: true };
    if (status.encoder.includes(NO_AV1_MARK)) return { text: status.encoder, mark: "warning", tip: "This graphics card has no AV1 encoder, so fn8 uses H.264.", off: false };
    return { text: status.encoder, mark: null, tip: TIP_ENCODER, off: false };
  });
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

{#snippet row(name: string, tip: string, control: import("svelte").Snippet, up = false)}
  <div class="setting">
    <div class="setting-name"><span>{name}</span><Help subject={name} text={tip} {up} /></div>
    <div class="setting-control">{@render control()}</div>
  </div>
{/snippet}

<!-- The info bar under the row `Key`, `Long key`, `Mark key` or `Push to talk`: the last notice of the row, else `F8 clash` for the row whose key is F8 alone. -->
{#snippet keyInfo(role: KeyRole, notice: KeyNotice | null)}
  {#if notice}
    <InfoBar kind={notice.kind} title={notice.title} detail={notice.detail} tip={notice.tip}>
      {#snippet actions()}
        {#if notice.retry}<button
            class="btn"
            type="button"
            aria-label={role === "save" ? undefined : `Retry ${role === "long" ? "long key" : role === "talk" ? "push to talk" : "mark key"}`}
            onclick={() => testKey(role)}>Retry</button
          >{/if}
      {/snippet}
    </InfoBar>
  {:else if clash?.role === role}
    <InfoBar kind="warning" title="F8 clash" detail={clash.program} tip="{clash.program} is running and also uses F8, so change the key in one program." />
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
              href="#/settings/{slug(name)}"
              aria-current={name === current ? "true" : undefined}
              tabindex={name === current ? 0 : -1}
              onkeydown={onSectionKey}><span>{name}</span></a
            >
          </li>
        {/each}
      </ul>
    </nav>
  </aside>
  <div class="settings-pane" class:settings-pane--fill={current === "Games"}>
    {#if config}
      {@const c = config}
      <section class="settings-group" class:settings-group--fill={current === "Games" || current === "Subtitles"} aria-label={current}>
        <h2 class="day-header"><span class="label">{current}</span></h2>
        {#if notSaved}
          <InfoBar kind="error" title="Settings not saved" detail={info?.config_path ?? ""} tip="fn8 cannot write the settings file." />
        {/if}

        {#if current === "Clip"}
          {@const advancedOn = c.advanced.enabled}
          {@const sizeMode = advancedOn ? c.advanced.size_mode : "limit"}
          {#snippet length()}
            <Select
              options={LENGTHS}
              value={c.clip.seconds}
              aria="Length"
              onchange={(value) => update((next) => (next.clip.seconds = value), true)}
            />
          {/snippet}
          {@render row("Length", "fn8 keeps this much of the game in memory.", length)}
          {#snippet limit()}
            {#if sizeMode !== "limit"}
              <Mark kind="info" /><span>No limit</span>
            {:else}
              <Segmented options={limitOptions} value={limitValue} aria="Limit" onchange={chooseLimit} />
              {#if limitValue === "custom"}
                <input
                  class="input input--number"
                  type="number"
                  min="1"
                  max={limitMaxMb}
                  aria-label="Limit in MB"
                  value={Math.min(c.clip.limit_bytes, limitMaxMb * 1_000_000) / 1_000_000}
                  onchange={(event) => setCustomLimit(event.currentTarget)}
                /><span class="field-unit">MB</span>
              {/if}
            {/if}
          {/snippet}
          {@render row("Limit", limitTip, limit)}
          {#snippet resolution()}
            <Segmented options={RESOLUTIONS} value={c.clip.resolution} aria="Resolution" onchange={(value) => update((next) => (next.clip.resolution = value), true)} />
            {#if output}
              <span class="clip-output"
                >{#if aboveSource}<Mark kind="info" />{/if}<span data-content>{format(output.output.width, output.output.height, output.output.fps)}</span
                >{#if aboveSource}<Help
                    subject="Output"
                    text="The game picture is {recorded.width} x {recorded.height}, and fn8 never makes a picture larger."
                    end
                  />{/if}</span
              >
            {/if}
          {/snippet}
          {@render row("Resolution", `Auto picks the largest picture that stays sharp, and a fixed size always has ${encode?.rule.max_fps ?? 60} fps.`, resolution)}
          {#if lowQuality}
            <InfoBar kind="warning" title="Low quality" tip={lowQualityTip} />
          {/if}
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
          {/snippet}
          {@render row("Profile", profileTip, profile)}
          {#snippet autoCopy()}
            <Switch aria="Auto copy" checked={c.clip.copy_to_clipboard} onchange={(on) => update((next) => (next.clip.copy_to_clipboard = on))} />
          {/snippet}
          {@render row("Auto copy", "After each save, press Ctrl+V in Discord.", autoCopy)}
          <h2 class="day-header day-header--switch">
            <span class="label">Advanced</span><Help
              subject="Advanced"
              text="Advanced adds larger limits, bitrate and quality modes, the encoder speed and the GPU choice."
            /><Switch aria="Advanced" checked={advancedOn} onchange={(on) => update((next) => (next.advanced.enabled = on), true)} />
          </h2>
          {#if advancedOn}
            {#snippet size()}
              <Segmented options={SIZE_MODES} value={c.advanced.size_mode} aria="Size" onchange={(value) => update((next) => (next.advanced.size_mode = value), true)} />
              {#if c.advanced.size_mode === "bitrate"}
                <input
                  class="input input--number"
                  type="number"
                  min="1"
                  max="200"
                  aria-label="Bitrate in Mbps"
                  value={c.advanced.video_bitrate / 1_000_000}
                  onchange={(event) => {
                    const value = Math.min(Math.max(Math.round(event.currentTarget.valueAsNumber || 20), 1), 200);
                    event.currentTarget.value = String(value);
                    void update((next) => (next.advanced.video_bitrate = value * 1_000_000), true);
                  }}
                /><span class="field-unit">Mbps</span>
              {:else if c.advanced.size_mode === "quality"}
                <Slider value={c.advanced.quality} aria="Quality" min={1} onchange={(value) => update((next) => (next.advanced.quality = value), true)} />
                <span data-content>{c.advanced.quality}</span>
              {/if}
            {/snippet}
            {@render row("Size", sizeTip, size)}
            {#snippet floor()}
              <Segmented
                options={FLOOR_MODES}
                value={c.advanced.min_bits_per_pixel === null ? "auto" : "custom"}
                aria="Floor"
                disabled={c.advanced.size_mode === "quality"}
                onchange={(value) => update((next) => (next.advanced.min_bits_per_pixel = value === "auto" ? null : codecFloor), true)}
              />
              {#if c.advanced.min_bits_per_pixel === null}
                <span class="dim" data-content>{codecFloor.toFixed(3)} bpp</span>
              {:else}
                <input
                  class="input input--number input--wide"
                  type="number"
                  min="0.005"
                  max="0.2"
                  step="0.005"
                  aria-label="Floor in bits per pixel"
                  disabled={c.advanced.size_mode === "quality"}
                  value={c.advanced.min_bits_per_pixel.toFixed(3)}
                  onchange={(event) => {
                    const value = Math.round(Math.min(Math.max(event.currentTarget.valueAsNumber || codecFloor, 0.005), 0.2) * 200) / 200;
                    event.currentTarget.value = value.toFixed(3);
                    void update((next) => (next.advanced.min_bits_per_pixel = value), true);
                  }}
                /><span class="field-unit">bpp</span>
              {/if}
            {/snippet}
            {@render row(
              "Floor",
              c.advanced.size_mode === "quality"
                ? "Quality has no bitrate, so the floor does not apply."
                : "The lowest quality in bits per pixel before fn8 uses a smaller picture or 30 fps.",
              floor,
            )}
            {#snippet maxFps()}
              <Segmented
                options={FRAME_RATES}
                value={c.capture.max_fps}
                aria="Max FPS"
                onchange={(value) => update((next) => (next.capture.max_fps = value), true)}
              />
            {/snippet}
            {@render row("Max FPS", "The highest frame rate of a clip, and a higher rate needs more bits for the same picture.", maxFps)}
            {#snippet audioBitrate()}
              <Select
                options={AUDIO_BITRATES}
                value={c.audio.bitrate}
                aria="Audio bitrate"
                onchange={(value) => update((next) => (next.audio.bitrate = value), true)}
              />
            {/snippet}
            {@render row("Audio bitrate", "A higher value leaves less of the size limit for the picture.", audioBitrate)}
            {#snippet speed()}
              <Segmented options={SPEEDS} value={c.advanced.encoder_speed} aria="Speed" onchange={(value) => update((next) => (next.advanced.encoder_speed = value), true)} />
            {/snippet}
            {@render row("Speed", "Fast uses the least of the graphics card, and Slow gives the best picture for each bit.", speed, true)}
            {#snippet gpu()}
              {#if gpuMissing}<Mark kind="warning" /><span>Missing</span>{/if}
              <span class="menu-anchor">
                <button
                  class="select"
                  type="button"
                  aria-haspopup="menu"
                  aria-expanded={gpuOpen}
                  aria-label="GPU"
                  bind:this={gpuButton}
                  onclick={() => (gpuOpen = !gpuOpen)}><span data-content>{c.advanced.gpu ?? "Auto"}</span><Icon name="down" /></button
                >
                {#if gpuOpen}
                  <Menu
                    aria="GPU"
                    up
                    end
                    items={gpuItems}
                    onclose={() => {
                      gpuOpen = false;
                      gpuButton?.focus();
                    }}
                  />
                {/if}
              </span>
            {/snippet}
            {@render row(
              "GPU",
              gpuMissing ? "This graphics card is not connected, so fn8 uses Auto." : "Auto uses the graphics card that shows the game, so no frame moves between cards.",
              gpu,
              true,
            )}
            {#snippet encoder()}
              {#if encoderView.mark}<Mark kind={encoderView.mark} />{/if}
              <span class="encoder-line" class:is-error={encoderView.mark === "fail"} class:dim={encoderView.off} data-content>{encoderView.text}</span>
            {/snippet}
            {@render row("Encoder", encoderView.tip, encoder, true)}
          {/if}
          {#if restarts}
            <InfoBar kind="info" title="Buffer restarts" tip="The buffer starts again with the new settings." />
          {/if}
        {:else if current === "Capture"}
          {#snippet desktop()}
            <Switch aria="Desktop" checked={c.capture.desktop} onchange={(on) => update((next) => (next.capture.desktop = on))} />
          {/snippet}
          {@render row("Desktop", TIP_DESKTOP, desktop)}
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
          {#if !c.advanced.enabled}
            <!-- With Advanced on, the row Max FPS of the group Advanced sets the same field (spec section 15.4). -->
            {#snippet maxFps()}
              <Select
                options={[60, 30].map((f) => ({ value: f, label: String(f) }))}
                value={Math.min(c.capture.max_fps, 60)}
                aria="Max FPS"
                onchange={(value) => update((next) => (next.capture.max_fps = value))}
              />
            {/snippet}
            {@render row("Max FPS", "fn8 uses 30 fps when a long clip needs it to stay sharp.", maxFps)}
          {/if}
          {#snippet pointer()}
            <Switch aria="Pointer" checked={c.capture.cursor} onchange={(on) => update((next) => (next.capture.cursor = on))} />
          {/snippet}
          {@render row("Pointer", "Shows the mouse pointer in the clip.", pointer)}
        {:else if current === "Audio"}
          {@const talkOn = c.audio.push_to_talk_vk !== 0}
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
          {@render row("Microphone", TIP_MICROPHONE, microphone)}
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
          <MicLevel
            microphone={c.audio.microphone}
            device={c.audio.microphone_device}
            filter={c.audio.noise_suppression}
            held={talkOn && (app.status?.mic_held ?? false)}
          />
          {#snippet noiseFilter()}
            <Switch
              aria="Noise filter"
              checked={c.audio.noise_suppression}
              disabled={!c.audio.microphone}
              onchange={(on) => update((next) => (next.audio.noise_suppression = on))}
            />
          {/snippet}
          {@render row("Noise filter", "fn8 removes keyboard clicks, fans and room noise from the microphone.", noiseFilter)}
          {#snippet talkKey()}
            <KeyRecorder
              vk={c.audio.push_to_talk_vk}
              mods={c.audio.push_to_talk_mods}
              bind:listening={() => listeningRole === "talk", (on) => listen("talk", on)}
              busy={testing === "talk"}
              disabled={!c.audio.microphone}
              name="push to talk"
              onpick={(chord) => pickKey("talk", chord)}
              onreserved={(name) => reservedKey("talk", name)}
            >
              {#snippet actions()}
                {#if listeningRole !== "talk"}
                  <!-- The keycap says `Off` while no key is set, so the button `Off` shows only while one is set. -->
                  {#if talkOn}<button class="btn" type="button" aria-label="Push to talk off" disabled={!c.audio.microphone} onclick={() => keyOff("talk")}
                      >Off</button
                    >{/if}
                  <button
                    class="btn"
                    type="button"
                    aria-label="Test push to talk"
                    disabled={!talkOn || !c.audio.microphone || testing !== null || !app.status}
                    onclick={() => testKey("talk")}>Test</button
                  >
                {/if}
              {/snippet}
            </KeyRecorder>
          {/snippet}
          {@render row(
            "Push to talk",
            listeningRole === "talk"
              ? "Press a key, Ctrl and a key, or a mouse side button."
              : c.audio.microphone
                ? "Clips get the microphone only while you hold this key, and the game also receives it."
                : "Microphone is off, so clips have no voice.",
            talkKey,
          )}
          {@render keyInfo("talk", notices.talk)}
          {#snippet loudness()}
            <Switch
              aria="Loudness"
              checked={c.audio.normalize}
              disabled={audioOff || c.audio.balance}
              onchange={(on) => update((next) => (next.audio.normalize = on))}
            />
          {/snippet}
          {@render row(
            "Loudness",
            c.audio.balance ? "Balance already sets the loudness of each clip." : "fn8 sets each saved clip to a common loudness.",
            loudness,
          )}
          {#snippet balance()}
            <Switch aria="Balance" checked={c.audio.balance} disabled={audioOff} onchange={(on) => update((next) => (next.audio.balance = on))} />
          {/snippet}
          {@render row("Balance", "fn8 makes the game, the voices and the music about equally loud in each saved clip.", balance)}
        {:else if current === "Save"}
          {@const longOn = c.hotkey.long_vk !== 0}
          {@const markOn = c.hotkey.bookmark_vk !== 0}
          {#snippet key()}
            <KeyRecorder
              vk={c.hotkey.save_vk}
              mods={c.hotkey.save_mods}
              bind:listening={() => listeningRole === "save", (on) => listen("save", on)}
              busy={testing === "save"}
              onpick={(chord) => pickKey("save", chord)}
              onreserved={(name) => reservedKey("save", name)}
            >
              {#snippet actions()}
                {#if listeningRole !== "save"}
                  <button class="btn" type="button" disabled={testing !== null || !app.status} onclick={() => testKey("save")}>Test</button>
                {/if}
              {/snippet}
            </KeyRecorder>
          {/snippet}
          {@render row("Key", listeningRole === "save" ? "Press a key, Ctrl and a key, or a mouse side button." : "The game also receives this key.", key)}
          {@render keyInfo("save", notices.save)}
          {#snippet longKey()}
            <KeyRecorder
              vk={c.hotkey.long_vk}
              mods={c.hotkey.long_mods}
              bind:listening={() => listeningRole === "long", (on) => listen("long", on)}
              busy={testing === "long"}
              name="long key"
              onpick={(chord) => pickKey("long", chord)}
              onreserved={(name) => reservedKey("long", name)}
            >
              {#snippet actions()}
                {#if listeningRole !== "long"}
                  <!-- The keycap says `Off` while no long key is set, so the button `Off` shows only while one is set. -->
                  {#if longOn}<button class="btn" type="button" aria-label="Long key off" onclick={() => keyOff("long")}>Off</button>{/if}
                  <button class="btn" type="button" aria-label="Test long key" disabled={!longOn || testing !== null || !app.status} onclick={() => testKey("long")}
                    >Test</button
                  >
                {/if}
              {/snippet}
            </KeyRecorder>
          {/snippet}
          {@render row(
            "Long key",
            listeningRole === "long" ? "Press a key, Ctrl and a key, or a mouse side button." : "This key saves a longer clip, and the game also receives it.",
            longKey,
          )}
          {@render keyInfo("long", notices.long)}
          {#snippet longLength()}
            <Segmented
              options={LONG_LENGTHS}
              value={c.clip.long_seconds}
              aria="Long length"
              disabled={!longOn}
              onchange={(value) => update((next) => (next.clip.long_seconds = value))}
            />
          {/snippet}
          {@render row(
            "Long length",
            longOn ? `${longMemoryTip} A long clip can be over the size limit, so use Fit in the library.` : "Set a long key first.",
            longLength,
          )}
          {#snippet markKey()}
            <KeyRecorder
              vk={c.hotkey.bookmark_vk}
              mods={c.hotkey.bookmark_mods}
              bind:listening={() => listeningRole === "bookmark", (on) => listen("bookmark", on)}
              busy={testing === "bookmark"}
              name="mark key"
              onpick={(chord) => pickKey("bookmark", chord)}
              onreserved={(name) => reservedKey("bookmark", name)}
            >
              {#snippet actions()}
                {#if listeningRole !== "bookmark"}
                  <!-- As in the row `Long key`: the keycap says `Off` while no mark key is set. -->
                  {#if markOn}<button class="btn" type="button" aria-label="Mark key off" onclick={() => keyOff("bookmark")}>Off</button>{/if}
                  <button class="btn" type="button" aria-label="Test mark key" disabled={!markOn || testing !== null || !app.status} onclick={() => testKey("bookmark")}
                    >Test</button
                  >
                {/if}
              {/snippet}
            </KeyRecorder>
          {/snippet}
          {@render row(
            "Mark key",
            listeningRole === "bookmark"
              ? "Press a key, Ctrl and a key, or a mouse side button."
              : "This key marks the moment, and the editor shows a mark there. The game also receives it.",
            markKey,
          )}
          {@render keyInfo("bookmark", notices.bookmark)}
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
          <GamesSection
            games={c.games}
            defaults={{ seconds: c.clip.seconds, profile: c.clip.profile, microphone: c.audio.microphone, discord_voice: c.audio.discord_voice, lengths: LENGTHS, profiles: PROFILES }}
            {restarts}
            save={(games, restartsBuffer) => update((next) => (next.games = $state.snapshot(games)), restartsBuffer)}
          />
        {:else if current === "Highlights"}
          <HighlightsSection highlights={c.highlights} save={(highlights) => update((next) => (next.highlights = $state.snapshot(highlights)))} />
        {:else if current === "Subtitles"}
          {@const model = app.model}
          {@const ready = model?.state === "ready"}
          <div class="setting" data-auto-subtitles>
            <div class="setting-name">
              <span>Auto subtitles</span><Help
                subject="Auto subtitles"
                text={ready ? "After each save, fn8 makes the subtitles when no game records and no export runs." : "Download the model first, because automatic subtitles need it."}
              />
            </div>
            <div class="setting-control">
              <Switch aria="Auto subtitles" checked={ready && c.subtitles.auto} disabled={!ready} onchange={(on) => update((next) => (next.subtitles.auto = on))} />
            </div>
          </div>
          {#if model}
            <div class="setting" data-model={model.state}>
              <div class="setting-name">
                <span>Model</span><Help
                  subject="Model"
                  text={model.state === "ready"
                    ? "The speech model runs on this PC, and Remove gives the disk space back."
                    : `The speech model is a file of ${gb(model.state === "downloading" ? model.total_bytes : model.download_bytes)} GB, and fn8 downloads it only after a click.`}
                />
              </div>
              <div class="setting-control">
                {#if model.state === "downloading"}
                  {@const percent = downloadPercent(model)}
                  <div class="progress model-progress" role="progressbar" aria-label="Download progress" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
                    <div class="progress-fill" style:--progress={percent / 100}></div>
                  </div>
                  <span data-content>{Math.round(model.done_bytes / 1_000_000)}/{Math.round(model.total_bytes / 1_000_000)} MB</span>
                  <button class="btn" type="button" onclick={() => modelAction(() => backend.cancelSubtitleModelDownload())}>Cancel</button>
                {:else if model.state === "ready"}
                  <Mark kind="ok" /><span data-content>{Math.round(model.disk_bytes / 1_000_000)} MB</span>
                  <button class="btn" type="button" onclick={removeModel}>Remove</button>
                {:else}
                  <span data-content>{gb(model.download_bytes)} GB</span>
                  <button class="btn" type="button" onclick={() => modelAction(() => backend.downloadSubtitleModel())}>Download</button>
                {/if}
              </div>
            </div>
            {#if model.state === "failed"}
              <InfoBar kind="error" title="Download failed" tip={model.reason === "disk_full" ? `The disk has less than ${gb(model.disk_bytes)} GB free, so make room and try again.` : FAILED_TIPS[model.reason]}>
                {#snippet actions()}<button class="btn" type="button" onclick={() => modelAction(() => backend.downloadSubtitleModel())}>Retry</button>{/snippet}
              </InfoBar>
            {/if}
          {/if}
          <VoicesSection remember={c.subtitles.remember_voices ?? true} onremember={(on) => update((next) => (next.subtitles.remember_voices = on))} />
        {:else if current === "PC check"}
          <!-- design/v2/spec.md section 21.4: the row Last run, the info bar of a failed run, the row Found and the list. -->
          {@const check = app.pc.check}
          {@const run = !check ? "first" : app.pc.running ? "running" : "idle"}
          <div class="setting" data-pc-run={run}>
            <div class="setting-name"><span>Last run</span><Help subject="Last run" text={TIP_LAST_RUN} /></div>
            <div class="setting-control">
              {#if check}<span class="dim" data-content>{pressTime(check.at_ms)}</span>{/if}
              <!-- Not `disabled` during a run: the focus stays on the button (spec section 21.4 rule 3). -->
              <button
                class="btn pc-run"
                type="button"
                aria-label="Run PC check"
                title={TITLE_RUN}
                aria-busy={run === "idle" ? undefined : "true"}
                aria-disabled={run === "idle" ? undefined : "true"}
                onclick={() => run === "idle" && void runPcCheck()}>{run === "idle" ? "Run" : "Running"}</button
              >
            </div>
          </div>
          {#if app.pc.error}
            <InfoBar kind="error" title="PC check failed" tip={app.pc.error}>
              {#snippet actions()}<button class="btn" type="button" onclick={() => void runPcCheck()}>Retry</button>{/snippet}
            </InfoBar>
          {/if}
          <div class="pc-found" data-pc-found={check ? "done" : "first"}>
            <div class="game-head">
              <div class="setting-name"><span>Found</span><Help subject="Found" text={TIP_FOUND} /></div>
              {#if check}
                {@const counts = countFindings(check.findings)}
                <div class="pc-levels" role="group" aria-label="Findings by level">
                  {#each LEVELS as level, index (level.level)}
                    <span class="pc-level" data-level={level.attr} data-count={counts[index]} title={level.title}
                      ><span class={level.cls} aria-hidden="true"><Icon name={level.icon} /></span><span data-content>{counts[index]}</span><span
                        >{level.word}</span
                      ></span
                    >
                  {/each}
                </div>
              {/if}
            </div>
            {#if !check}
              <div class="pc-empty" role="status"><Mark kind="wait" /><span>Checking</span></div>
            {:else if check.findings.length === 0}
              <div class="pc-empty" role="status"><Mark kind="ok" /><span>Nothing found</span></div>
            {:else}
              <PcFindings findings={sortFindings(check.findings)} />
            {/if}
          </div>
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
          {#snippet motion()}
            <Switch
              aria="Motion"
              checked={c.ui.motion}
              onchange={(on) => {
                document.documentElement.dataset.motion = on ? "on" : "off";
                void update((next) => (next.ui.motion = on));
              }}
            />
          {/snippet}
          {@render row("Motion", "Short moves when a state changes, and Windows reduced motion turns them off.", motion)}
          {#snippet previewSwitch()}
            <Switch aria="Preview" checked={c.ui.preview} onchange={(on) => update((next) => (next.ui.preview = on))} />
          {/snippet}
          {@render row("Preview", "A card plays its clip muted while the pointer rests on it. Motion off stops it.", previewSwitch)}
          {#snippet configFile()}
            <span class="path" data-content>{info?.config_path ?? ""}</span>
            <button class="btn" type="button" disabled={!info?.config_path} onclick={() => backend.openConfig()}>Open</button>
          {/snippet}
          {@render row("Config", "A change applies at once, and fn8 keeps the comments in the file.", configFile)}
          {@const saveKey = chordLabel(c.hotkey.save_vk, c.hotkey.save_mods)}
          <div class="setting" data-press={press.state}>
            <div class="setting-name"><span>Last {saveKey}</span><Help subject="Last {saveKey}" text={press.tip} /></div>
            <div class="setting-control">
              {#if press.mark}<Mark kind={press.mark} />{/if}
              {#if press.word}<span>{press.word}</span>{/if}
              {#if press.data}<span data-content>{press.data}</span>{/if}
              {#if press.time}<span class="dim" data-content>{press.time}</span>{/if}
            </div>
          </div>
          <div class="setting" data-logs={logExport.running ? "running" : "idle"}>
            <div class="setting-name"><span>Logs</span><Help subject="Logs" text={LOGS_TIP} /></div>
            <div class="setting-control">
              {#if logFolder !== null}
                {@const short = shortPath(logFolder)}
                <span class="path" title={logFolder} data-content
                  >{#if short === logFolder}{logFolder}{:else}<span aria-hidden="true">{short}</span><span class="visually-hidden">{logFolder}</span>{/if}</span
                >
              {/if}
              <button class="btn" type="button" aria-label="Open log folder" title="Open the log folder" disabled={logFolder === null} onclick={openLogFolder}>Open</button>
              <!-- Not `disabled` while the export runs: the focus stays on the button (spec section 19.4 rule 4). -->
              <button
                class="btn log-export"
                type="button"
                aria-label="Export logs"
                title="Zip the logs to Downloads and copy the zip"
                aria-busy={logExport.running ? "true" : undefined}
                aria-disabled={logExport.running ? "true" : undefined}
                onclick={() => void logExporter.run()}>{logExport.running ? "Exporting" : "Export"}</button
              >
            </div>
          </div>
          {#if logExport.failure}
            <InfoBar kind="error" title={logExport.failure.title} tip={logExport.failure.tip}>
              {#snippet actions()}<button class="btn" type="button" onclick={() => void logExporter.run()}>Retry</button>{/snippet}
            </InfoBar>
          {/if}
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
{#if app.keysOpen}<KeysList items={current === "Games" ? GAMES_KEYS : KEYS} />{/if}
<StatusBar mode="Settings"><span data-content>fn8 {info?.version ?? ""}</span></StatusBar>

<style>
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
