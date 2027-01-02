<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import Icon from "../ui/Icon.svelte";
  import TabCluster from "./TabCluster.svelte";
  import { settingsApi } from "../settings/api";

  const win = getCurrentWindow();
  let maximized = $state(false);
  const check = async () => (maximized = await win.isMaximized());
  void check();

  const remote = $derived(app.live.remote.state);
  const far = $derived(app.live.agents.filter((a) => a.remote).length);
  const label = $derived(
    remote === "on" ? (far ? `Remote: ${far} ${far === 1 ? "agent" : "agents"}` : "Remote on") : remote === "starting" ? "Connecting" : remote === "failed" ? "Remote offline" : "Remote off",
  );
  const offline = $derived(remote === "off" || remote === "failed");

  /** Offline and set up before: connect. Anything else: show the settings. */
  function remoteClick() {
    if (offline && app.settings.remote.used) void app.do(settingsApi.remoteStart());
    else app.openSettings("agents");
  }
</script>

<svelte:window onresize={check} />

<header data-tauri-drag-region>
  <button class="h icon tool" aria-label="Show or hide the hosts sidebar" title="Show or hide the hosts sidebar" aria-expanded={app.hostsShown} disabled={!app.sidebarRoute} onclick={() => app.toggleHosts()}><Icon name="leftbar" /></button>

  <div class="strip" data-tauri-drag-region onwheel={(e) => (e.currentTarget.scrollLeft += e.deltaY + e.deltaX)}>
    {#each app.settings.tabs_on_side ? [] : app.groups as g (g.folder?.id ?? 0)}
      <TabCluster {g} />
    {/each}
    <button class="h icon plus" aria-label="New connection" title="New connection" onclick={() => app.newConnection()}><Icon name="plus" /></button>
  </div>

  <button class="h remote" title={offline && app.settings.remote.used ? "Turn remote access on" : "Remote access settings"} onclick={remoteClick}>
    <span class={remote}><Icon name="web" /></span>{label}
  </button>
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
  .strip { flex: 1 1 0; min-width: 0; height: 44px; display: flex; align-items: flex-end; gap: 6px; padding-left: 8px; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; }
  .strip::-webkit-scrollbar { display: none; }
  .plus { width: 28px; height: 28px; margin-bottom: 5px; }
  .remote { height: 30px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 11px; border-radius: 8px; white-space: nowrap; font-size: 13px; }
  .remote .on { color: var(--ok); }
  .remote .starting { color: var(--ask); }
  .remote .off { color: var(--mut); }
  .remote .failed { color: var(--no, #e5534b); }
  .pause { height: 28px; padding: 0 11px; margin: 0 4px; gap: 7px; }
  .pause.on { background: var(--ask); border-color: var(--ask); color: var(--onask); }
  .pause.on:hover { filter: brightness(1.1); }
  .window { display: flex; flex: none; color: var(--mut); }
  .window button { width: 42px; height: 43px; display: grid; place-items: center; }
  .window button:hover { color: var(--fg); }
  .shut:hover { background: #c42b1c; color: #fff !important; }
</style>
