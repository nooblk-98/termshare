<script lang="ts">
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api } from "./lib/api";
  import { app } from "./lib/app.svelte";
  import ActivityScreen from "./lib/activity/ActivityScreen.svelte";
  import CredentialsScreen from "./lib/hosts/CredentialsScreen.svelte";
  import HostsLayer from "./lib/hosts/HostsLayer.svelte";
  import HostsScreen from "./lib/hosts/HostsScreen.svelte";
  import LaunchLayer from "./lib/launch/LaunchLayer.svelte";
  import ProfilesLayer from "./lib/profiles/ProfilesLayer.svelte";
  import ProfilesScreen from "./lib/profiles/ProfilesScreen.svelte";
  import SettingsScreen from "./lib/settings/SettingsScreen.svelte";
  import HiddenApprovals from "./lib/shell/HiddenApprovals.svelte";
  import HostsSidebar from "./lib/shell/HostsSidebar.svelte";
  import Panel from "./lib/shell/Panel.svelte";
  import QuickConnect from "./lib/shell/QuickConnect.svelte";
  import { quick } from "./lib/shell/quick.svelte";
  import Rail from "./lib/shell/Rail.svelte";
  import TabColumn from "./lib/shell/TabColumn.svelte";
  import TitleBar from "./lib/shell/TitleBar.svelte";
  import Workspace from "./lib/shell/Workspace.svelte";
  import { applyTokens } from "./lib/theme";
  import Dialogs from "./lib/ui/Dialogs.svelte";
  import Menu from "./lib/ui/Menu.svelte";
  import VaultLayer from "./lib/vault/VaultLayer.svelte";

  app.newConnection = () => (quick.open = true);
  $effect(() => applyTokens(app.tokens));
  onMount(() => void api.pageReady());
</script>

<svelte:document oncontextmenu={(e) => !(e.target instanceof HTMLInputElement) && e.preventDefault()} />

<div class="window">
  <TitleBar />
  <div class="rest">
    <Rail />
    {#if app.settings.tabs_on_side && app.route === "sessions"}<TabColumn />{/if}
    {#if app.hostsShown && app.sidebarRoute}<HostsSidebar />{/if}
    <Workspace />
    {#if app.route === "hosts"}<HostsScreen />
    {:else if app.route === "credentials"}<CredentialsScreen />
    {:else if app.route === "profiles"}<ProfilesScreen />
    {:else if app.route === "activity"}<ActivityScreen />
    {:else if app.route === "settings"}<SettingsScreen />{/if}
    {#if app.panelShown && app.current}<Panel s={app.current} />{/if}
  </div>
</div>

<HiddenApprovals />
<Menu />
<Dialogs />
<HostsLayer />
<ProfilesLayer />
{#if quick.open}<QuickConnect />{/if}
<VaultLayer />
<LaunchLayer />
{#if app.notice}
  {#key app.notice.id}<div class="notice" role="status" in:fly={{ y: 12, duration: 180 }} out:fade={{ duration: 200 }}>{app.notice.text}</div>{/key}
{/if}

<style>
  .window { height: 100%; display: flex; flex-direction: column; }
  .rest { flex: 1 1 0; min-height: 0; display: flex; }
  .notice { position: fixed; z-index: 50; bottom: 24px; left: 50%; translate: -50% 0; max-width: min(560px, calc(100vw - 40px)); padding: 9px 14px; border-radius: 8px; background: var(--solid); color: var(--onsolid); font-weight: 500; }
</style>
