<script lang="ts">
  // The three-way choice of a rule, in the colour of the answer.
  import type { Verdict } from "../bindings/Verdict";
  import { INK, VERDICTS } from "./words";

  let { value, label, locked = false, change }: { value: Verdict; label: string; locked?: boolean; change: (v: Verdict) => void } = $props();
</script>

<div role="group" aria-label={label}>
  {#each VERDICTS as [id, name] (id)}
    <button type="button" aria-pressed={id === value} disabled={locked && id !== value} style:color={id === value ? INK[id] : null} onclick={() => !locked && id !== value && change(id)}>{name}</button>
  {/each}
</div>

<style>
  div { display: inline-flex; flex: none; gap: 2px; padding: 2px; border: 1px solid var(--line); border-radius: 7px; background: var(--term); }
  button { height: 26px; padding: 0 9px; border-radius: 5px; white-space: nowrap; font-size: 13px; font-weight: 500; color: var(--mut); }
  button:hover:not(:disabled) { color: var(--fg); }
  button[aria-pressed="true"] { background: var(--raise); }
</style>
