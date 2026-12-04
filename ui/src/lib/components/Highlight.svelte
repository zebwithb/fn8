<script lang="ts">
  // Text with the found part of a search in a mark element. Not case-sensitive.
  let { text, query }: { text: string; query: string } = $props();

  const parts = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    const at = needle ? text.toLowerCase().indexOf(needle) : -1;
    if (at < 0) return null;
    return [text.slice(0, at), text.slice(at, at + needle.length), text.slice(at + needle.length)] as const;
  });
</script>

{#if parts}{parts[0]}<mark>{parts[1]}</mark>{parts[2]}{:else}{text}{/if}
