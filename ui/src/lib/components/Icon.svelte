<script lang="ts">
  import { ICONS, type IconName } from "../icons";

  let { name }: { name: IconName } = $props();
</script>

<svg class="ico" viewBox="0 0 16 16" aria-hidden="true"><path fill-rule="evenodd" d={ICONS[name]} /></svg>
