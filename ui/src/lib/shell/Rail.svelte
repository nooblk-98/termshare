<script lang="ts">
  import { app, type Route } from "../app.svelte";
  import type { IconName } from "../icons";
  import Icon from "../ui/Icon.svelte";

  const top: [Route, IconName, string][] = [["sessions", "sessions", "Sessions"], ["hosts", "hosts", "Hosts"], ["credentials", "key", "Credentials"], ["profiles", "shield", "Permission profiles"], ["activity", "activity", "Activity"]];
</script>

{#snippet link([route, icon, label]: [Route, IconName, string])}
  <button class={["h", { on: app.route === route }]} aria-label={label} title={label} aria-current={app.route === route ? "page" : undefined} onclick={() => (app.route = route)}>
    <Icon name={icon} />
    {#if route === "sessions" && app.route !== "sessions" && app.live.approvals.length}<span class="dot"></span>{/if}
  </button>
{/snippet}

<nav aria-label="Main">
  {#each top as item}{@render link(item)}{/each}
  <span class="grow"></span>
  {@render link(["settings", "settings", "Settings"])}
</nav>

<style>
  nav { width: 56px; flex: none; display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 10px 0; border-right: 1px solid var(--line); color: var(--mut); }
  button { position: relative; width: 40px; height: 40px; border-radius: 10px; display: grid; place-items: center; }
  button:hover { color: var(--fg); }
  .on { background: var(--raise); color: var(--fg); }
  .dot { position: absolute; top: 7px; right: 7px; width: 8px; height: 8px; border-radius: 50%; background: var(--ask); }
</style>
