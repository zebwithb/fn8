<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "./lib/backend";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import ClipScreen from "./lib/screens/ClipScreen.svelte";
  import FirstRun from "./lib/screens/FirstRun.svelte";
  import Library from "./lib/screens/Library.svelte";
  import Settings from "./lib/screens/Settings.svelte";

  type Route =
    | { screen: "library" }
    | { screen: "clip"; path: string }
    | { screen: "settings" }
    | { screen: "first-run" };

  // Hash routes: #/library, #/clip/<encoded path>, #/settings, #/first-run.
  function parse(hash: string): Route {
    const [, screen, rest] = /^#\/([^/]*)\/?(.*)$/.exec(hash) ?? [];
    if (screen === "clip" && rest) return { screen: "clip", path: decodeURIComponent(rest) };
    if (screen === "settings" || screen === "first-run") return { screen };
    return { screen: "library" };
  }

  let route = $state(parse(location.hash));

  onMount(() => {
    const onHash = () => (route = parse(location.hash));
    window.addEventListener("hashchange", onHash);
    backend.isFirstRun().then((first) => {
      if (first && route.screen !== "first-run") location.hash = "#/first-run";
    });
    return () => window.removeEventListener("hashchange", onHash);
  });
</script>

<header class="app-header">
  <nav class="app-nav" aria-label="Screens">
    <a href="#/library" aria-current={route.screen === "library" ? "page" : undefined}>Library</a>
    <a href="#/settings" aria-current={route.screen === "settings" ? "page" : undefined}>Settings</a>
  </nav>
  <StatusBar />
</header>

<main class="app-main">
  {#if route.screen === "clip"}
    {#key route.path}
      <ClipScreen path={route.path} />
    {/key}
  {:else if route.screen === "settings"}
    <Settings />
  {:else if route.screen === "first-run"}
    <FirstRun />
  {:else}
    <Library />
  {/if}
</main>
