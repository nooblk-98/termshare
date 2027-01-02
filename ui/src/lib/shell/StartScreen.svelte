<script lang="ts">
  // The new tab: one box for a host, an address or an ssh command, with what was used last.
  import icon from "../../../../assets/icon.png";
  import { app } from "../app.svelte";
  import { hosts } from "../hosts/hosts.svelte";
  import Icon from "../ui/Icon.svelte";
  import { quick, recentRows, shellRows, Typed, type Row } from "./quick.svelte";
  import Rows from "./Rows.svelte";

  const id = $props.id();
  const typed = new Typed();
  let query = $state("");
  let at = $state(-1);
  quick.look();

  const q = $derived(query.trim());
  const recent = $derived(recentRows());
  const shells = $derived(shellRows());
  const found = $derived(q ? typed.rows(q) : []);
  const all = $derived(q ? found : [...recent, ...shells]);
  // With text, Enter always has a row. Without, only after the arrows.
  const on = $derived(Math.min(q ? Math.max(at, 0) : at, all.length - 1));

  $effect(() => void (q && typed.read(q)));

  function run(row: Row) {
    query = "";
    at = -1;
    row.run();
  }
  async function keys(e: KeyboardEvent) {
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (by && all.length) {
      e.preventDefault();
      at = on < 0 ? (by > 0 ? 0 : all.length - 1) : (on + by + all.length) % all.length;
    } else if (e.key === "Escape") {
      query = "";
      at = -1;
    } else if (e.key === "Enter") {
      e.preventDefault();
      // The offer to connect may still be on its way.
      if (q) await typed.read(q);
      const row = all[on];
      if (row) run(row);
    }
  }
</script>

<div class="start">
  <div class="in">
    <img src={icon} alt="" width="40" height="40" />
    <h1>Connect to a server</h1>
    <input
      class="field mono"
      role="combobox"
      aria-label="Host name, address or ssh command"
      aria-expanded="true"
      aria-controls="{id}-list"
      aria-activedescendant={on < 0 ? undefined : q || on < recent.length ? `${id}-list-${on}` : `${id}-shells-${on - recent.length}`}
      placeholder="Host name, user@address or ssh command"
      spellcheck="false"
      autocomplete="off"
      bind:value={query}
      oninput={() => (at = -1)}
      onkeydown={keys}
    />

    {#if q}
      <h2 class="note" role="status">{found.length ? "Press Enter to open" : "Nothing found. To reach a new server, type user@address."}</h2>
      <Rows rows={found} id="{id}-list" label="Results" {on} menus over={(i) => (at = i)} {run} />
    {:else}
      {#if recent.length}
        <h2 class="note">Recent</h2>
        <Rows rows={recent} id="{id}-list" label="Recent" on={on < recent.length ? on : -1} menus over={(i) => (at = i)} {run} />
      {/if}
      <h2 class="note">On this PC</h2>
      <Rows rows={shells} id="{id}-shells" label="On this PC" on={on - recent.length} over={(i) => (at = recent.length + i)} {run} />
      <div class="row more">
        <button class="btn" onclick={() => hosts.add()}><Icon name="plus" />Add host</button>
        {#if app.settings.library.hosts.length < 2}
          <button class="btn" onclick={() => app.importHosts()}><Icon name="import" />Import SSH config</button>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .start { position: absolute; inset: 0; overflow: auto; display: grid; padding: 20px; }
  .in { width: min(480px, 100%); margin: auto; display: flex; flex-direction: column; align-items: flex-start; gap: 8px; animation: in 240ms var(--ease); }
  img { border-radius: 9px; margin-bottom: 6px; }
  h1 { font-size: 20px; }
  .field { height: 40px; margin-top: 6px; font-size: 13px; }
  h2 { margin-top: 12px; font-weight: 500; }
  .more { gap: 8px; margin-top: 12px; }
  @keyframes in { from { opacity: 0; transform: translateY(8px); } }
</style>
