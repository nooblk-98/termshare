<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import Icon from "../ui/Icon.svelte";
  import { groupColor } from "../theme";
  import Tab from "./Tab.svelte";

  const win = getCurrentWindow();
  let maximized = $state(false);
  const check = async () => (maximized = await win.isMaximized());
  void check();

  const fold = (id: number) => (app.foldedGroups = app.foldedGroups.includes(id) ? app.foldedGroups.filter((x) => x !== id) : [...app.foldedGroups, id]);
</script>

<svelte:window onresize={check} />

<header data-tauri-drag-region>
  <button class="h icon tool" aria-label="Show or hide the hosts sidebar" title="Show or hide the hosts sidebar" aria-expanded={app.hostsShown} onclick={() => app.toggleHosts()}><Icon name="leftbar" /></button>

  <div class="strip" data-tauri-drag-region onwheel={(e) => (e.currentTarget.scrollLeft += e.deltaY + e.deltaX)}>
    {#each app.settings.tabs_on_side ? [] : app.groups as g (g.folder?.id ?? 0)}
      {const color = $derived(g.folder && groupColor(g.folder.color, app.tokens.dark))}
      {const folded = $derived(!!g.folder && app.foldedGroups.includes(g.folder.id))}
      {#if g.folder}
        <button class="h group" title={folded ? "Show these tabs" : "Hide these tabs"} aria-expanded={!folded} onclick={() => fold(g.folder!.id)}>
          <span class="square" style:background={color}></span>{g.folder.name}<span class="mut">{g.sessions.length}</span>
        </button>
      {/if}
      {#each g.sessions.filter((s) => !folded || s.id === app.selected) as s (s.id)}
        <Tab {s} {color} />
      {/each}
    {/each}
    <button class="h icon plus" aria-label="New local shell" title="New local shell" onclick={() => app.open(api.openShell())}><Icon name="plus" /></button>
  </div>

  <button class={["btn pause", { on: app.live.paused }]} aria-pressed={app.live.paused} title={app.live.paused ? "Let agents work again" : "Stop every agent from reading or running anything"} onclick={() => app.do(api.setPaused(!app.live.paused))}>
    <Icon name={app.live.paused ? "play" : "pause"} />{app.live.paused ? "Agents paused" : "Pause agents"}
  </button>
  <button class="h icon tool" aria-label="Show or hide the agent panel" title="Show or hide the agent panel" aria-expanded={app.panelShown} disabled={!app.current} onclick={() => app.togglePanel()}><Icon name="rightbar" /></button>

  <div class="window">
    <button class="h" aria-label="Minimise" onclick={() => win.minimize()}><Icon name="minimise" /></button>
    <button class="h" aria-label={maximized ? "Restore" : "Maximise"} onclick={() => win.toggleMaximize()}><Icon name={maximized ? "restore" : "maximise"} /></button>
    <button class="shut" aria-label="Close" onclick={() => win.close()}><Icon name="close" /></button>
  </div>
</header>

<style>
  header { height: 44px; flex: none; display: flex; align-items: center; gap: 4px; padding-left: 8px; border-bottom: 1px solid var(--line); }
  .tool { width: 32px; height: 32px; }
  .strip { flex: 1 1 0; min-width: 0; height: 44px; display: flex; align-items: flex-end; gap: 4px; padding-left: 8px; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; }
  .strip::-webkit-scrollbar { display: none; }
  .group { flex: none; height: 28px; margin: 0 2px 5px 6px; padding: 0 9px; border: 1px solid var(--line); border-radius: 6px; display: flex; align-items: center; gap: 7px; white-space: nowrap; font-size: 12px; font-weight: 500; }
  .square { width: 8px; height: 8px; border-radius: 2px; }
  .plus { width: 28px; height: 28px; margin-bottom: 5px; }
  .pause { height: 28px; padding: 0 11px; margin: 0 4px; gap: 7px; }
  .pause.on { background: var(--ask); border-color: var(--ask); color: var(--onask); }
  .pause.on:hover { filter: brightness(1.1); }
  .window { display: flex; flex: none; color: var(--mut); }
  .window button { width: 42px; height: 43px; display: grid; place-items: center; }
  .window button:hover { color: var(--fg); }
  .shut:hover { background: #c42b1c; color: #fff !important; }
</style>
