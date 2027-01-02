<script lang="ts">
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api } from "./lib/api";
  import { app } from "./lib/app.svelte";
  import HiddenApprovals from "./lib/shell/HiddenApprovals.svelte";
  import HostsSidebar from "./lib/shell/HostsSidebar.svelte";
  import Panel from "./lib/shell/Panel.svelte";
  import Rail from "./lib/shell/Rail.svelte";
  import TitleBar from "./lib/shell/TitleBar.svelte";
  import Workspace from "./lib/shell/Workspace.svelte";
  import { applyTokens } from "./lib/theme";
  import Dialogs from "./lib/ui/Dialogs.svelte";
  import Menu from "./lib/ui/Menu.svelte";

  const names = { sessions: "", hosts: "Hosts", profiles: "Permission profiles", activity: "Activity", settings: "Settings" };
  $effect(() => applyTokens(app.tokens));
  onMount(() => void api.pageReady());
</script>

<svelte:document oncontextmenu={(e) => !(e.target instanceof HTMLInputElement) && e.preventDefault()} />

<div class="window">
  <TitleBar />
  <div class="rest">
    <Rail />
    {#if app.hostsShown}<HostsSidebar />{/if}
    <Workspace />
    {#if app.route !== "sessions"}
      <main class="soon"><h1>{names[app.route]}</h1><p class="mut">This screen is not built yet in the new interface. It comes after you have tried the window and the terminal.</p></main>
    {/if}
    {#if app.panelShown && app.current}<Panel s={app.current} />{/if}
  </div>
</div>

<HiddenApprovals />
<Menu />
<Dialogs />
{#if app.notice}
  {#key app.notice.id}<div class="notice" role="status" in:fly={{ y: 12, duration: 180 }} out:fade={{ duration: 200 }}>{app.notice.text}</div>{/key}
{/if}

<style>
  .window { height: 100%; display: flex; flex-direction: column; }
  .rest { flex: 1 1 0; min-height: 0; display: flex; }
  .soon { flex: 1 1 0; display: flex; flex-direction: column; justify-content: center; align-items: center; gap: 8px; padding: 40px; text-align: center; }
  .soon h1 { font-size: 20px; }
  .soon p { max-width: 44ch; text-wrap: pretty; }
  .notice { position: fixed; z-index: 50; bottom: 24px; left: 50%; translate: -50% 0; max-width: min(560px, calc(100vw - 40px)); padding: 9px 14px; border-radius: 8px; background: var(--solid); color: var(--onsolid); font-weight: 500; }
</style>
