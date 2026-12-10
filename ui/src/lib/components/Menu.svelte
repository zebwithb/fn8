<script lang="ts" module>
  /** One menu item. `null` in a list of items is a separator. */
  export interface MenuItem {
    label: string;
    /** Key hint at the right, for example "Ctrl+C". */
    hint?: string;
    /** A check mark at the right: the current value of a select. */
    checked?: boolean;
    /** Data: the label is data (data-content), `detail` follows it in the hint color, and `title` is the tooltip. */
    data?: { detail: string; title: string };
    /** The user cannot select the item: gray, `aria-disabled`, skipped by the keys. */
    disabled?: boolean;
    run: () => void;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  import { shutter } from "../motion";
  import Icon from "./Icon.svelte";

  // A menu that a button opens. The item with the focus is inverse. Up and
  // Down move, Enter and Space choose, Esc and Tab close. A click outside
  // closes it. `onclose` gets `true` when the menu closes because of a choice.
  // `list`: a long list that scrolls, and a letter goes to an item. `onactive`
  // gets the item with the pointer or the keyboard focus (a preview).
  let {
    items,
    aria,
    end = false,
    up = false,
    list = false,
    onactive,
    onclose,
  }: {
    items: (MenuItem | null)[];
    aria: string;
    end?: boolean;
    up?: boolean;
    list?: boolean;
    onactive?: (index: number) => void;
    onclose: (chosen: boolean) => void;
  } = $props();

  const indexes = $derived(items.flatMap((item, index) => (item === null || item.disabled ? [] : [index])));
  let active = $state(0);
  let menu = $state<HTMLElement | null>(null);

  function focusItem(index: number) {
    active = index;
    menu?.querySelector<HTMLElement>(`[data-index="${index}"]`)?.focus();
    onactive?.(index);
  }

  function choose(index: number) {
    const item = items[index];
    if (!item || item.disabled) return;
    onclose(true);
    item.run();
  }

  function onkeydown(event: KeyboardEvent) {
    const at = indexes.indexOf(active);
    const moves: Record<string, number> = {
      ArrowDown: indexes[(at + 1) % indexes.length],
      ArrowUp: indexes[(at - 1 + indexes.length) % indexes.length],
      Home: indexes[0],
      End: indexes[indexes.length - 1],
    };
    if (event.key in moves) focusItem(moves[event.key]);
    else if (event.key === "Enter" || event.key === " ") choose(active);
    else if (event.key === "Escape" || event.key === "Tab") onclose(false);
    else if (list && /^\p{L}$/u.test(event.key)) {
      // A long list: a letter goes to the next item that starts with it.
      const letter = event.key.toLowerCase();
      const order = [...indexes.slice(at + 1), ...indexes.slice(0, at + 1)];
      const next = order.find((index) => items[index]?.label.toLowerCase().startsWith(letter));
      if (next === undefined) return;
      focusItem(next);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  onMount(() => {
    const checked = items.findIndex((item) => item?.checked);
    focusItem(checked >= 0 ? checked : indexes[0]);
    const outside = (event: PointerEvent) => {
      if (menu && !menu.contains(event.target as Node) && !(menu.parentElement?.contains(event.target as Node) ?? false)) {
        onclose(false);
      }
    };
    window.addEventListener("pointerdown", outside, true);
    return () => window.removeEventListener("pointerdown", outside, true);
  });
</script>

<div
  class="menu"
  class:menu--end={end}
  class:menu--up={up}
  class:menu--list={list}
  role="menu"
  aria-label={aria}
  bind:this={menu}
  tabindex="-1"
  {onkeydown}
  in:shutter={{ dir: up ? "up" : "down" }}
  out:shutter={{ dir: up ? "up" : "down", exit: true }}
>
  {#each items as item, index (index)}
    {#if item === null}
      <div class="menu-separator" role="separator"></div>
    {:else}
      <div
        class="menu-item"
        class:is-active={index === active}
        role={item.checked === undefined ? "menuitem" : "menuitemradio"}
        aria-checked={item.checked === undefined ? undefined : item.checked}
        aria-disabled={item.disabled || undefined}
        tabindex="-1"
        title={item.data?.title}
        data-index={index}
        onmouseenter={() => !item.disabled && focusItem(index)}
        onclick={() => choose(index)}
        onkeydown={() => {}}
      >
        {#if item.data}
          <span data-content>{item.label}</span><span class="hint" data-content>{item.data.detail}</span>
        {:else}
          <span>{item.label}</span>
          {#if item.checked}<Icon name="check" />{:else if item.hint}<span class="hint">{item.hint}</span>{/if}
        {/if}
      </div>
    {/if}
  {/each}
</div>
