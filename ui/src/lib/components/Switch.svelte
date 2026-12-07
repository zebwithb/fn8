<script lang="ts">
  // A switch with 2 cells, Off and On. The cell of the current state is inverse.
  let {
    checked,
    aria,
    label = "",
    disabled = false,
    onchange,
  }: {
    checked: boolean;
    aria: string;
    label?: string;
    disabled?: boolean;
    onchange: (on: boolean) => void;
  } = $props();
</script>

<label class="switch">
  {#if label}<span>{label}</span>{/if}
  <input
    class="visually-hidden"
    type="checkbox"
    role="switch"
    aria-label={aria}
    {checked}
    onchange={(event) => onchange(event.currentTarget.checked)}
    {disabled}
  />
  <span class="switch-cells" aria-hidden="true"
    ><span class="switch-cell switch-cell--off">Off</span><span class="switch-cell switch-cell--on">On</span></span
  >
</label>
