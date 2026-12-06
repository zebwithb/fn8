<script lang="ts">
  import type { Rest } from "../buffer";

  // A switch with 2 cells, Off and On. The cell of the current state is inverse.
  // `rest`: the Buffer switch of the top bar (design/v2/spec.md section 17.4), whose first cell
  // reads Auto or Off. It does not guess the next state: it shows `checked` until its owner
  // gives the state of the reply. `describedby`: the element whose text describes the switch.
  let {
    checked,
    aria,
    label = "",
    disabled = false,
    rest,
    title,
    describedby,
    onchange,
  }: {
    checked: boolean;
    aria: string;
    label?: string;
    disabled?: boolean;
    rest?: Rest;
    title?: string;
    describedby?: string;
    onchange: (on: boolean) => void;
  } = $props();
</script>

<label class="switch" data-rest={rest} {title}>
  {#if label}<span>{label}</span>{/if}
  <input
    class="visually-hidden"
    type="checkbox"
    role="switch"
    aria-label={aria}
    aria-describedby={describedby}
    {checked}
    onchange={(event) => {
      const on = event.currentTarget.checked;
      if (rest !== undefined) event.currentTarget.checked = checked;
      onchange(on);
    }}
    {disabled}
  />
  <span class="switch-cells" aria-hidden="true"
    ><span class="switch-cell switch-cell--off">{rest === "auto" ? "Auto" : "Off"}</span><span class="switch-cell switch-cell--on">On</span></span
  >
</label>
