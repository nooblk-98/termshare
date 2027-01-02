<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { treeRows, type Row } from "../library";
  import { hosts } from "../hosts/hosts.svelte";
  import { groupColor } from "../theme";
  import { status, waits } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";

  let query = $state("");
  /** Host picked with one click; the next click connects. */
  let picked = $state<number | null>(null);

  const lib = $derived(app.settings.library);
  const q = $derived(query.trim());
  const rows = $derived(treeRows(lib, app.settings.folded, q));
  const isAddress = $derived(q.includes("@"));
  const openIn = hosts.sessionOf;
  /** The session on screen, when it goes to an address that is not saved. */
  const unsaved = $derived(app.current?.host === null && app.current.ssh_args ? app.current : undefined);

  function connect(call: Promise<number>) {
    query = "";
    picked = null;
    void app.open(call);
  }
  /** Enter in the search box: connect to the typed address, or open the only match. */
  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (isAddress) connect(api.openAddress(q));
    else if (q && rows.length === 1) connect(api.openHost(rows[0]!.id));
  }
  function click(r: Row) {
    if (!r.kind) return app.set({ folded: r.open ? [...app.settings.folded, r.id] : app.settings.folded.filter((x) => x !== r.id) });
    const s = openIn(r.id);
    if (s) return (picked = null), app.show(s.id);
    if (picked === r.id) return connect(api.openHost(r.id));
    picked = r.id;
  }
  function menu(e: MouseEvent, r: Row) {
    const host = r.kind && lib.hosts.find((h) => h.id === r.id);
    const folder = !r.kind && lib.folders.find((f) => f.id === r.id);
    if (host) hosts.menu(e, hosts.hostMenu(host));
    else if (folder) hosts.menu(e, hosts.folderMenu(folder));
  }
</script>

<aside aria-label="Hosts" class={{ right: app.settings.hosts_side === "right", compact: app.settings.compact }}>
  <form class="top" onsubmit={submit}>
    <div class="row head">
      <h2 class="grow">Hosts</h2>
      <button type="button" class="h icon tool" aria-label="New folder" title="New folder" onclick={() => (hosts.dialog = { kind: "new-folder", parent: null })}><Icon name="addfolder" /></button>
      <button type="button" class="h icon tool" aria-label="Add host" title="Add host" onclick={() => hosts.add()}><Icon name="plus" /></button>
    </div>
    <input class="field" aria-label="Search hosts or type an SSH address" placeholder="Search, or user@host to connect" spellcheck="false" autocomplete="off" bind:value={query} onkeydown={(e) => e.key === "Escape" && (query = "")} />
  </form>
  <div class="tree">
    {#if isAddress}
      <button class="btn solid" onclick={() => connect(api.openAddress(q))}><span class="cut">Connect to {q}</span></button>
    {:else if !rows.length}
      <p class="mut empty">{q ? "No host matches. Type user@host to connect to a new one." : "No hosts yet. Type user@host above to connect right away."}</p>
    {/if}
    {#each rows as r (r.id)}
      {const s = $derived(r.kind ? openIn(r.id) : undefined)}
      <button
        class={["h line", { folder: !r.kind, on: r.kind && (picked === r.id || (app.route === "sessions" && app.current?.host === r.id)) }]}
        style:padding-left="{8 + r.depth * 14}px"
        aria-expanded={r.kind ? undefined : r.open}
        title={!r.kind ? undefined : s ? "Go to session" : "Double-click to connect"}
        onclick={() => click(r)}
        oncontextmenu={(e) => menu(e, r)}
      >
        <span class={["turn", { open: r.open }]}>{#if !r.kind}<Icon name="chevron" />{/if}</span>
        <span class="glyph" style:color={r.color != null ? groupColor(r.color, app.tokens.dark) : undefined}><Icon name={r.kind ?? "folder"} /></span>
        <span class="grow cut">{r.name}</span>
        {#if s}<span class={["dot", { gone: !s.alive, wait: waits(s) }]} title={s.alive && !waits(s) ? "Session open" : status(s).text}></span>{/if}
        {#if r.note}<span class="note cut">{r.note}</span>{/if}
      </button>
    {/each}
  </div>
  <div class="foot">
    {#if unsaved}
      <button class="btn" title="Keep this address with your hosts" onclick={() => app.addHost(unsaved.ssh_args!)}><Icon name="plus" /><span class="cut">Save {unsaved.address} as a host</span></button>
    {/if}
    <button class="btn" onclick={() => app.open(api.openShell())}>Local shell</button>
  </div>
</aside>

<style>
  aside { width: 264px; flex: none; display: flex; flex-direction: column; background: var(--side); border-right: 1px solid var(--line); }
  aside.right { order: 9; border-right: 0; border-left: 1px solid var(--line); }
  .top { padding: 12px 12px 8px; display: flex; flex-direction: column; gap: 10px; }
  h2 { line-height: 28px; }
  .tree { flex: 1 1 0; min-height: 0; overflow: auto; padding: 0 8px 8px; display: flex; flex-direction: column; gap: 1px; }
  .empty { padding: 8px 4px; text-wrap: pretty; }
  .line { height: 32px; flex: none; padding-right: 8px; border-radius: 6px; display: flex; align-items: center; gap: 7px; }
  .compact .line { height: 28px; }
  .folder { font-weight: 500; }
  .on { background: var(--raise); }
  .turn { width: 10px; flex: none; color: var(--mut); transition: transform 120ms var(--ease); }
  .turn.open { transform: rotate(90deg); }
  .glyph { color: var(--mut); }
  .dot { width: 7px; height: 7px; flex: none; border-radius: 50%; background: var(--ok); }
  .gone { background: var(--no); }
  .wait { background: var(--mut); }
  .note { max-width: 96px; font-weight: 400; }
  .foot { padding: 8px 12px; border-top: 1px solid var(--line); }
  .foot { display: flex; flex-direction: column; gap: 8px; }
  .foot .btn { width: 100%; }
  .head { gap: 2px; }
  .tool { width: 28px; height: 28px; }
</style>
