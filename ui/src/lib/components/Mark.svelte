<script lang="ts" module>
  import type { IconName } from "../icons";

  /** The kinds of mark: a state as a symbol (design/v2/spec.md section 3.5). */
  export type MarkKind = "ok" | "fail" | "error" | "warning" | "info" | "wait" | "run" | "cancelled";

  const MARKS: Record<MarkKind, [IconName, string, string]> = {
    ok: ["check", "", "OK"],
    fail: ["cross", " mark--inv", "Failed"],
    error: ["state-error", " mark--inv", "Error"],
    warning: ["bang", " mark--mid", "Warning"],
    info: ["info", "", "Info"],
    wait: ["more", " mark--wait", "Waiting"],
    run: ["play", "", "Running"],
    cancelled: ["minus", "", "Cancelled"],
  };
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";

  let { kind }: { kind: MarkKind } = $props();
  const mark = $derived(MARKS[kind]);
</script>

<span class="mark{mark[1]}" role="img" aria-label={mark[2]}><Icon name={mark[0]} /></span>
