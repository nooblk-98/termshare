<script lang="ts">
  import { app, type SettingsPage } from "../app.svelte";
  import VaultPage from "../vault/VaultPage.svelte";
  import About from "./About.svelte";
  import Agents from "./Agents.svelte";
  import Appearance from "./Appearance.svelte";
  import Notifications from "./Notifications.svelte";
  import Recording from "./Recording.svelte";
  import Shortcuts from "./Shortcuts.svelte";
  import Startup from "./Startup.svelte";

  const pages: [SettingsPage, string][] = [
    ["appearance", "Appearance"], ["shortcuts", "Shortcuts"], ["agents", "Agents"], ["notifications", "Notifications"],
    ["passwords", "Passwords"], ["recording", "Recording"], ["startup", "Startup and sessions"], ["about", "About"],
  ];
  const Page = $derived({ appearance: Appearance, shortcuts: Shortcuts, agents: Agents, notifications: Notifications, passwords: VaultPage, recording: Recording, startup: Startup, about: About }[app.settingsPage]);
</script>

<aside aria-label="Settings">
  <h2>Settings</h2>
  {#each pages as [id, name] (id)}
    <button class="h" aria-current={app.settingsPage === id ? "page" : undefined} onclick={() => (app.settingsPage = id)}>{name}</button>
  {/each}
</aside>
{#key app.settingsPage}
  <!-- Appearance brings its own columns: the choices and the preview. -->
  {#if app.settingsPage === "appearance"}<Appearance />{:else}<main class="page"><div class="page-body"><Page /></div></main>{/if}
{/key}

<style>
  aside { width: 200px; flex: none; display: flex; flex-direction: column; gap: 2px; padding: 20px 10px; background: var(--side); border-right: 1px solid var(--line); overflow: auto; }
  h2 { margin: 0 10px 10px; }
  aside button { height: 34px; flex: none; padding: 0 10px; border-radius: 6px; color: var(--mut); }
  aside [aria-current] { background: var(--raise); color: var(--fg); font-weight: 500; }
</style>
