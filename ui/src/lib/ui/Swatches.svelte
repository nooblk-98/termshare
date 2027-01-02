<script lang="ts">
  // The colours of a folder or host. The first one is no colour of its own.
  import { app } from "../app.svelte";
  import { groupColor } from "../theme";

  let { value, inherited = null, none = "Grey", pick }: { value: number | null; /** What no colour of its own looks like. */ inherited?: number | null; none?: string; pick: (color: number | null) => void } = $props();
</script>

<div class="swatches" role="group" aria-label="Colour">
  <button type="button" class={["swatch", { follows: none !== "Grey" }]} aria-label={none} title={none} aria-pressed={value === null} style:--c={groupColor(inherited, app.tokens.dark)} onclick={() => pick(null)}></button>
  {#each [0, 1, 2, 3, 4, 5, 6, 7] as c (c)}
    <button type="button" class="swatch" aria-label="Colour {c + 1}" aria-pressed={value === c} style:--c={groupColor(c, app.tokens.dark)} onclick={() => pick(c)}></button>
  {/each}
</div>

<style>
  .swatches { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-height: 32px; }
  .swatch { width: 20px; height: 20px; border-radius: 6px; background: var(--c); }
  .follows { background: transparent; border: 2px dashed var(--c); }
  .swatch[aria-pressed="true"] { box-shadow: 0 0 0 2px var(--side), 0 0 0 4px var(--fg); }
</style>
