<script lang="ts">
  // The session tabs as a column, for "Session tabs: Side".
  import { app } from "../app.svelte";
  import { groupColor } from "../theme";
  import Tab from "./Tab.svelte";

  const fold = (id: number) => (app.foldedGroups = app.foldedGroups.includes(id) ? app.foldedGroups.filter((x) => x !== id) : [...app.foldedGroups, id]);
</script>

<aside aria-label="Sessions">
  {#each app.groups as g (g.folder?.id ?? 0)}
    {const color = $derived(g.folder && groupColor(g.folder.color, app.tokens.dark))}
    {const folded = $derived(!!g.folder && app.foldedGroups.includes(g.folder.id))}
    {#if g.folder}
      <button class="h group" title={folded ? "Show these tabs" : "Hide these tabs"} aria-expanded={!folded} onclick={() => fold(g.folder!.id)}>
        <span class="square" style:background={color}></span><span class="cut">{g.folder.name}</span><span class="mut">{g.sessions.length}</span>
      </button>
    {/if}
    {#each g.sessions.filter((s) => !folded || s.id === app.selected) as s (s.id)}
      <Tab {s} {color} side />
    {/each}
  {:else}
    <p class="note">No open sessions.</p>
  {/each}
</aside>

<style>
  aside { width: 190px; flex: none; display: flex; flex-direction: column; gap: 2px; padding: 10px 8px; overflow: auto; background: var(--side); border-right: 1px solid var(--line); }
  .group { flex: none; height: 28px; margin-top: 4px; padding: 0 9px; border-radius: 6px; display: flex; align-items: center; gap: 7px; font-size: 12px; font-weight: 500; }
  .square { width: 8px; height: 8px; flex: none; border-radius: 2px; }
  p { padding: 4px 9px; }
</style>
