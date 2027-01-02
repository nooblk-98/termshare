<script lang="ts" generics="T extends string">
  let { value, options, label, change }: { value: T; options: readonly (readonly [T, string])[]; label: string; change: (value: T) => void } = $props();
</script>

<div role="group" aria-label={label}>
  {#each options as [id, name] (id)}<button type="button" aria-pressed={id === value} onclick={() => change(id)}>{name}</button>{/each}
</div>

<style>
  div { display: inline-flex; flex: none; gap: 2px; padding: 2px; border: 1px solid var(--line); border-radius: 7px; background: var(--bg); }
  button { height: 26px; padding: 0 11px; border-radius: 5px; color: var(--mut); font-weight: 500; white-space: nowrap; }
  button:hover { color: var(--fg); }
  button[aria-pressed="true"] { background: var(--raise); color: var(--fg); }
</style>
