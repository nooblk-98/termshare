<script lang="ts">
  // The session tabs as a column, for "Session tabs: Side".
  import { app } from "../app.svelte";
  import TabCluster from "./TabCluster.svelte";
</script>

<aside aria-label="Sessions">
  {#each app.groups as g (g.folder?.id ?? 0)}
    <TabCluster {g} side />
  {:else}
    <p class="note">No open sessions.</p>
  {/each}
</aside>

<style>
  aside { width: 190px; flex: none; display: flex; flex-direction: column; gap: 2px; padding: 10px 8px; overflow: auto; background: var(--side); border-right: 1px solid var(--line); }
  p { padding: 4px 9px; }
</style>
