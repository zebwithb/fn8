<script lang="ts" generics="T extends string | number">
  import Icon from "./Icon.svelte";
  import Menu from "./Menu.svelte";

  // A select: a button with the current value that opens a menu of the values. `end`: the
  // menu lines up with the right edge of the button (a select at the right of a panel).
  // `list`: a long list that scrolls (the fonts of Windows). `onpreview` gets the value with
  // the pointer or the keyboard focus while the menu is open, and `null` when it closes.
  let {
    options,
    value,
    aria,
    disabled = false,
    end = false,
    list = false,
    onpreview,
    onchange,
  }: {
    options: { value: T; label: string }[];
    value: T;
    aria: string;
    disabled?: boolean;
    end?: boolean;
    list?: boolean;
    onpreview?: (value: T | null) => void;
    onchange: (value: T) => void;
  } = $props();

  let open = $state(false);
  let button = $state<HTMLButtonElement | null>(null);
  const label = $derived(options.find((option) => option.value === value)?.label ?? String(value));

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      open = true;
    }
  }
</script>

<span class="menu-anchor">
  <button
    class="select"
    type="button"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={aria}
    {disabled}
    bind:this={button}
    onclick={() => (open = !open)}
    {onkeydown}><span data-content>{label}</span><Icon name="down" /></button
  >
  {#if open}
    <Menu
      {aria}
      {end}
      {list}
      items={options.map((option) => ({ label: option.label, checked: option.value === value, run: () => onchange(option.value) }))}
      onactive={(index) => onpreview?.(options[index].value)}
      onclose={() => {
        open = false;
        onpreview?.(null);
        button?.focus();
      }}
    />
  {/if}
</span>
