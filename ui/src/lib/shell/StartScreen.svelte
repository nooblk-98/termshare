<script lang="ts">
  import icon from "../../../../assets/icon.png";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { chain } from "../library";
  import Icon from "../ui/Icon.svelte";

  let address = $state("");
  const lib = $derived(app.settings.library);
  const recent = $derived(lib.hosts.filter((h) => h.last_used).sort((a, b) => b.last_used!.localeCompare(a.last_used!)).slice(0, 4));
  const path = (folder: number | null) => chain(lib, folder).map((f) => f.name).join(" / ");
</script>

<div class="start">
  <div class="in">
    <img src={icon} alt="" width="40" height="40" />
    <h1>Connect to a server</h1>
    <p class="mut">Type an address, pick a host from the sidebar, or open a shell on this PC.</p>
    <form class="row" onsubmit={(e) => (e.preventDefault(), address.trim() && app.open(api.openAddress(address)))}>
      <input class="field mono" aria-label="Address" placeholder="user@host" spellcheck="false" autocomplete="off" bind:value={address} />
      <button class="btn solid tall" disabled={!address.trim()}>Connect</button>
    </form>
    <button class="btn" onclick={() => app.open(api.openShell())}>Local shell</button>
    {#if recent.length}
      <h2 class="note">Recent</h2>
      {#each recent as h (h.id)}
        <button class="h host" onclick={() => app.open(api.openHost(h.id))}><span class="mut"><Icon name={h.kind} /></span><span class="grow cut">{h.name}</span><span class="note cut">{path(h.folder)}</span></button>
      {/each}
    {/if}
  </div>
</div>

<style>
  .start { position: absolute; inset: 0; overflow: auto; display: grid; padding: 20px; }
  .in { width: min(440px, 100%); margin: auto; display: flex; flex-direction: column; align-items: flex-start; gap: 8px; animation: in 240ms var(--ease); }
  img { border-radius: 9px; margin-bottom: 6px; }
  h1 { font-size: 20px; }
  form { width: 100%; gap: 8px; margin: 8px 0 0; }
  .field { height: 34px; }
  h2 { margin-top: 14px; font-weight: 500; }
  .host { width: 100%; height: 40px; flex: none; padding: 0 12px 0 10px; border-radius: 6px; display: flex; align-items: center; gap: 10px; font-weight: 500; }
  @keyframes in { from { opacity: 0; transform: translateY(8px); } }
</style>
