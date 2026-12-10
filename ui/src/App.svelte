<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app, lastSettingsSection, loadConfig, showSnack, syncEditorNav, toggleQueue, watchExports, watchModel, watchPcCheck, watchStatus, watchUpdates } from "./lib/app.svelte";
  import { backend } from "./lib/backend";
  import { skipScreenTransition, startScreenTransition } from "./lib/motion";
  import Snackbar from "./lib/components/Snackbar.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import Editor from "./lib/screens/Editor.svelte";
  import FirstRun from "./lib/screens/FirstRun.svelte";
  import Library from "./lib/screens/Library.svelte";
  import Settings from "./lib/screens/Settings.svelte";

  type Route =
    | { screen: "library" }
    | { screen: "editor"; path: string }
    | { screen: "settings"; section: string; test: boolean; change: boolean }
    | { screen: "setup"; step: number };

  // Hash routes: #/library, #/editor/<encoded path>, #/settings/<section>[/test], #/setup/<step>.
  function parse(hash: string): Route {
    const [, screen = "", rest = ""] = /^#\/([^/]*)\/?(.*)$/.exec(hash) ?? [];
    if (screen === "editor" && rest) return { screen: "editor", path: decodeURIComponent(rest) };
    if (screen === "settings") {
      // `#/settings` with no section (the tray item `Settings`, Ctrl+,) opens the section that was open last (spec section 21.8).
      const [section, step] = rest.split("/");
      return { screen: "settings", section: section || lastSettingsSection(), test: step === "test", change: step === "change" };
    }
    if (screen === "setup") return { screen: "setup", step: Math.min(Math.max(Number(rest) || 1, 1), 3) };
    return { screen: "library" };
  }

  let route = $state(parse(location.hash));
  let ready = $state(false);
  let libraryVersion = $state(0);
  let systemDark = $state(matchMedia("(prefers-color-scheme: dark)").matches);

  const theme = $derived(app.config?.ui.theme ?? "dark");
  const motion = $derived(app.config?.ui.motion ?? true);
  const dark = $derived(theme === "dark" || (theme === "system" && systemDark));
  const tab = $derived(route.screen === "settings" ? "settings" : route.screen === "setup" ? "setup" : "library");

  $effect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void backend.setFrameTheme(dark).catch(() => {});
  });

  $effect(() => {
    document.documentElement.dataset.motion = motion ? "on" : "off";
  });

  /** Global keys: Ctrl+1 Library, Ctrl+, Settings, ? the Keys list, Q the queue, Esc closes the Keys list. */
  function onkeydown(event: KeyboardEvent) {
    const typing = event.target instanceof HTMLInputElement && (event.target.type === "text" || event.target.type === "number");
    const plain = !typing && !event.ctrlKey && !event.altKey && !event.metaKey && route.screen !== "setup";
    if (event.ctrlKey && event.key === "1" && route.screen !== "setup") location.hash = "#/library";
    else if (event.ctrlKey && event.key === "," && route.screen !== "setup") location.hash = "#/settings";
    else if (event.key === "?" && plain) {
      app.keysOpen = !app.keysOpen;
      if (app.keysOpen) toggleQueue(false);
    } else if (event.key.toLowerCase() === "q" && plain) {
      toggleQueue();
      if (!app.queueOpen) document.querySelector<HTMLElement>(".queue-btn")?.focus();
    } else if (event.key === "Escape" && app.keysOpen) app.keysOpen = false;
    else if (event.key === "Escape" && route.screen !== "editor" && parse(location.hash).screen === "editor") {
      location.hash = "#/library";
    } else return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }

  onMount(() => {
    const onHash = () => {
      const prev = route;
      const next = parse(location.hash);
      syncEditorNav(next.screen, next.screen === "editor" ? next.path : undefined);
      const toEditor = prev.screen === "library" && next.screen === "editor";
      const toLibrary = prev.screen === "editor" && next.screen === "library";
      const clipPath = toEditor ? next.path : toLibrary ? prev.path : null;
      startScreenTransition(
        async () => {
          route = next;
          app.keysOpen = false;
          app.queueOpen = false;
          await tick();
        },
        {
          morph: toEditor || toLibrary,
          fromEl: () =>
            toEditor && clipPath
              ? document.querySelector(`.clip-card[data-path="${CSS.escape(clipPath)}"] .thumb`)
              : toLibrary
                ? document.querySelector(".editor .picture")
                : null,
          findToEl: () => {
            if (toEditor) {
              const el = document.querySelector(".editor .picture");
              return el && el.getBoundingClientRect().width > 0 ? el : null;
            }
            if (toLibrary && clipPath) {
              const card = document.querySelector<HTMLElement>(`.clip-card[data-path="${CSS.escape(clipPath)}"]`);
              if (!card) return null;
              // Bring the returning card into view before the View Transition captures its snapshot (spec section 24).
              card.scrollIntoView({ block: "nearest" });
              void card.getBoundingClientRect();
              card.scrollIntoView({ block: "nearest" });
              const thumb = card.querySelector(".thumb");
              return thumb && thumb.getBoundingClientRect().width > 0 ? thumb : null;
            }
            return null;
          },
        },
      );
    };
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const onScheme = () => (systemDark = scheme.matches);
    window.addEventListener("hashchange", onHash);
    scheme.addEventListener("change", onScheme);
    window.addEventListener("keydown", onkeydown, true);
    const stopStatus = watchStatus();
    const stopUpdates = watchUpdates();
    const stopExports = watchExports();
    const stopModel = watchModel();
    const stopPcCheck = watchPcCheck();
    const stopLibrary = backend.onEvent((event) => {
      if (event.type === "library_changed") libraryVersion += 1;
    });
    void Promise.all([loadConfig(), backend.isFirstRun(), backend.takeUpdated().catch(() => null)]).then(([, first, updated]) => {
      if (first && route.screen !== "setup") location.hash = "#/setup/1";
      else if (updated) {
        // fn8-update.exe started this window after an update.
        location.hash = "#/settings/app";
        showSnack({ icon: "check", text: `Updated · ${updated}` });
      }
      ready = true;
    });
    return () => {
      window.removeEventListener("hashchange", onHash);
      scheme.removeEventListener("change", onScheme);
      window.removeEventListener("keydown", onkeydown, true);
      stopStatus();
      stopUpdates();
      stopExports();
      stopModel();
      stopPcCheck();
      stopLibrary();
      skipScreenTransition();
    };
  });
</script>

<TopBar active={tab} />
<main class="screen">
  {#if ready}
    {#if route.screen === "editor"}
      {#key route.path}
        <Editor path={route.path} />
      {/key}
    {:else if route.screen === "settings"}
      <Settings section={route.section} startTest={route.test} startChange={route.change} />
    {:else if route.screen === "setup"}
      <FirstRun step={route.step} />
    {:else}
      {#key libraryVersion}
        <Library />
      {/key}
    {/if}
  {/if}
  <Snackbar />
</main>
