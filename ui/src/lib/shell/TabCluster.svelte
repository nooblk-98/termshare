<script lang="ts">
  // The tabs of one top-level folder, framed in its colour under a name that folds them
  // away. Sessions without a folder stand on their own.
  import { app } from "../app.svelte";
  import type { TabGroup } from "../library";
  import { groupColor } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import Tab from "./Tab.svelte";

  let { g, side = false }: { g: TabGroup; side?: boolean } = $props();
  const color = $derived(g.folder && groupColor(g.folder.color, app.tokens.dark));
  const folded = $derived(!!g.folder && app.foldedGroups.includes(g.folder.id));

  const fold = () => (app.foldedGroups = folded ? app.foldedGroups.filter((x) => x !== g.folder!.id) : [...app.foldedGroups, g.folder!.id]);
  const closeAll = () => (app.dialog = { kind: "close-folder", folder: g.folder!.id });
  function menu(e: MouseEvent) {
    e.preventDefault();
    app.menu = {
      x: e.clientX,
      y: e.clientY,
      items: [{ label: folded ? "Show these tabs" : "Hide these tabs", run: fold }, "line", { label: "Close folder…", danger: true, run: closeAll }],
    };
  }
</script>

{#snippet tabs()}
  {#each g.sessions.filter((s) => !folded || s.id === app.selected) as s (s.id)}
    <Tab {s} {color} {side} />
  {/each}
{/snippet}

{#if g.folder}
  <div class={["cluster", { side }]} style:--group={color} role="group" aria-label={g.folder.name}>
    <div class="label" role="presentation" oncontextmenu={menu}>
      <button class="h fold" title={folded ? "Show these tabs" : "Hide these tabs"} aria-expanded={!folded} onclick={fold}>
        <span class={["turn", { open: !folded }]}><Icon name="chevron" /></span>
        <span class="folder"><Icon name="folder" size={14} /></span>
        <span class="cut">{g.folder.name}</span><span class="count">{g.sessions.length}</span>
      </button>
      <button class="h icon shut" aria-label="Close folder {g.folder.name}" title="Close every session in {g.folder.name}" onclick={closeAll}><Icon name="close" size={8} /></button>
    </div>
    {@render tabs()}
  </div>
{:else}
  {@render tabs()}
{/if}

<style>
  .cluster { flex: none; height: 39px; display: flex; align-items: flex-end; gap: 2px; padding: 0 3px; border: 1px solid color-mix(in srgb, var(--group) 45%, transparent); border-bottom: 2px solid var(--group); border-radius: 10px 10px 0 0; background: color-mix(in srgb, var(--group) 10%, transparent); }
  .cluster :global(.tab) { height: 34px; }
  .cluster :global(.tab .pick) { height: 34px; }
  .label { flex: none; align-self: center; display: flex; align-items: center; margin-right: 2px; border-radius: 6px; background: color-mix(in srgb, var(--group) 22%, transparent); }
  .fold { height: 26px; min-width: 0; padding: 0 4px 0 7px; border-radius: 6px 0 0 6px; display: flex; align-items: center; gap: 6px; white-space: nowrap; font-size: 12px; font-weight: 600; }
  .folder { color: var(--group); }
  .turn { color: var(--mut); transition: transform 120ms var(--ease); }
  .turn.open { transform: rotate(90deg); }
  .count { padding: 0 5px; border-radius: 4px; background: var(--bg); color: var(--mut); font-size: 11px; font-weight: 500; }
  .shut { width: 22px; height: 26px; border-radius: 0 6px 6px 0; }
  /* In the column beside the terminal the frame runs down the left. */
  .cluster.side { height: auto; flex-direction: column; align-items: stretch; padding: 3px; margin-top: 4px; border-bottom-width: 1px; border-left: 3px solid var(--group); border-radius: 8px; }
  .side .label { align-self: stretch; margin: 0; }
  .side .fold { flex: 1 1 0; }
</style>
