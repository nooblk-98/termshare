<script lang="ts">
  import icon from "../../../../assets/icon.png";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { hosts } from "../hosts/hosts.svelte";
  import { path } from "../hosts/inherit";
  import Icon from "../ui/Icon.svelte";

  let address = $state("");
  const lib = $derived(app.settings.library);
  const recent = $derived(lib.hosts.filter((h) => h.last_used).sort((a, b) => b.last_used!.localeCompare(a.last_used!)).slice(0, 4));
  /** Addresses typed before that are not saved hosts. */
  const typed = $derived(app.settings.recent_hosts.filter((a) => !lib.hosts.some((h) => a.split(/[\s@]+/).includes(h.address))).slice(0, 3));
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
    <div class="row more">
      <button class="btn" onclick={() => app.open(api.openShell())}>Local shell</button>
      <button class="btn" onclick={() => hosts.add(address.trim())}><Icon name="plus" />{address.trim() ? "Save as a host" : "Add host"}</button>
    </div>
    {#if recent.length}
      <h2 class="note">Recent</h2>
      {#each recent as h (h.id)}
        <button class="h host" onclick={() => app.open(api.openHost(h.id))} oncontextmenu={(e) => hosts.menu(e, hosts.hostMenu(h))}><span class="mut"><Icon name={h.kind} /></span><span class="grow cut">{h.name}</span><span class="note cut">{path(lib, h.folder)}</span></button>
      {/each}
    {/if}
    {#if typed.length}
      <h2 class="note">Typed before</h2>
      {#each typed as a (a)}
        <div class="row typed">
          <button class="h host" onclick={() => app.open(api.openAddress(a))}><span class="mut"><Icon name="terminal" /></span><span class="grow cut mono">{a}</span></button>
          <button class="btn" aria-label="Save {a} as a host" onclick={() => hosts.add(a)}>Save</button>
        </div>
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
  .more { gap: 8px; }
  .typed { width: 100%; gap: 8px; }
  .typed .btn { height: 28px; }
  .typed .host { flex: 1; min-width: 0; }
  .host { width: 100%; height: 40px; flex: none; padding: 0 12px 0 10px; border-radius: 6px; display: flex; align-items: center; gap: 10px; font-weight: 500; }
  @keyframes in { from { opacity: 0; transform: translateY(8px); } }
</style>
