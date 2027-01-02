<script lang="ts">
  import Icon from "../ui/Icon.svelte";
  import type { Row } from "./quick.svelte";

  let { rows, id, label, on, menus = false, over, run }: {
    rows: Row[];
    id: string;
    label: string;
    /** The row that Enter opens, or -1. */
    on: number;
    /** Right-click and "Save", where nothing covers the menu. */
    menus?: boolean;
    over: (i: number) => void;
    run: (row: Row) => void;
  } = $props();

  $effect(() => {
    if (on >= 0) document.getElementById(`${id}-${on}`)?.scrollIntoView({ block: "nearest" });
  });
</script>

<div role="listbox" {id} aria-label={label}>
  {#each rows as r, i (r.key)}
    <div class="line" role="presentation">
    <button id="{id}-{i}" oncontextmenu={(e) => menus && r.menu?.(e)} type="button" role="option" aria-selected={i === on} onpointermove={() => over(i)} onclick={() => run(r)}>
      <span class="mut glyph"><Icon name={r.icon} size={16} /></span>
      <span class="grow"><span class="cut name">{r.name}</span>{#if r.sub}<span class="cut note">{r.sub}</span>{/if}</span>
      {#if r.note}<span class="note">{r.note}</span>{/if}
      {#if r.into}<span class="mut into"><Icon name="down" /></span>{/if}
    </button>
    {#if menus && r.save}<button type="button" class="btn small" aria-label="Save {r.name} as a host" onclick={r.save}>Save</button>{/if}
    </div>
  {/each}
</div>

<style>
  [role="listbox"] { display: flex; flex-direction: column; gap: 1px; width: 100%; }
  .line { display: flex; align-items: center; gap: 8px; }
  [role="option"] { flex: 1; min-width: 0; min-height: 40px; padding: 5px 10px; border-radius: 8px; display: flex; align-items: center; gap: 10px; }
  [role="option"][aria-selected="true"] { background: var(--raise); }
  .glyph { display: grid; flex: none; }
  .name, .grow .note { display: block; }
  .name { font-weight: 500; }
  .into { display: grid; transform: rotate(-90deg); }
</style>
