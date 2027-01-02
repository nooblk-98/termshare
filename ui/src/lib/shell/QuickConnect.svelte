<script lang="ts">
  // Open a connection from anywhere: what was used last and this PC's shells on the left,
  // the saved hosts by folder on the right, and one box that searches all of it.
  import { app } from "../app.svelte";
  import { hosts } from "../hosts/hosts.svelte";
  import { count, path, within } from "../hosts/inherit";
  import Icon from "../ui/Icon.svelte";
  import { hostRow, quick, recentRows, shellRows, Typed, type Row } from "./quick.svelte";
  import Rows from "./Rows.svelte";

  const id = $props.id();
  const typed = new Typed();
  let query = $state("");
  /** The column and row that Enter opens. */
  let col = $state(0);
  let at = $state(0);
  let dir = $state<number | null>(null);
  let box = $state<HTMLInputElement>();
  quick.look();

  const lib = $derived(app.settings.library);
  const q = $derived(query.trim());
  const recent = $derived(recentRows());
  const shells = $derived(shellRows());
  const saved = $derived.by<Row[]>(() => [
    ...lib.folders
      .filter((f) => f.parent === dir)
      .map((f) => ({ key: `f${f.id}`, icon: "folder" as const, name: f.name, note: count(lib.hosts.filter((h) => within(lib, h.folder, f.id)).length, "host"), into: true, run: () => into(f.id) })),
    ...lib.hosts.filter((h) => h.folder === dir).map((h) => hostRow(h, "login")),
  ]);
  const folders = $derived<Row[]>(
    q ? lib.folders.filter((f) => f.name.toLowerCase().includes(q.toLowerCase())).map((f) => ({ key: `f${f.id}`, icon: "folder" as const, name: f.name, sub: path(lib, f.parent), into: true, run: () => into(f.id) })) : [],
  );
  const found = $derived(q ? [...typed.rows(q), ...folders] : []);
  const columns = $derived(q ? [found] : [[...recent, ...shells], saved]);
  const side = $derived(Math.min(col, columns.length - 1));
  const on = $derived(Math.max(0, Math.min(at, columns[side]!.length - 1)));
  const now = $derived(columns[side]![on]);
  const tip = $derived(!now ? "Esc to close" : now.into ? `Enter to look inside ${now.name}` : now.note === "Open" ? "Enter to go to its tab" : "Enter to open");

  $effect(() => void (q && typed.read(q)));

  function into(folder: number | null) {
    dir = folder;
    query = "";
    [col, at] = [1, 0];
    box?.focus();
  }
  const close = () => (quick.open = false);
  function run(row: Row) {
    if (row.into) return row.run();
    close();
    row.run();
  }
  const over = (c: number) => (i: number) => ([col, at] = [c, i]);

  async function keys(e: KeyboardEvent) {
    const list = columns[side]!;
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (by) {
      e.preventDefault();
      if (list.length) [col, at] = [side, (on + by + list.length) % list.length];
    } else if (e.key === "Enter") {
      e.preventDefault();
      // The offer to connect may still be on its way.
      if (q) await typed.read(q);
      const row = columns[side]?.[on];
      if (row) run(row);
    } else if (q) {
      return;
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      if (side === 0 && saved.length) [col, at] = [1, 0];
      else if (now?.into) now.run();
    } else if (side === 1 && (e.key === "ArrowLeft" || e.key === "Backspace")) {
      e.preventDefault();
      const here = lib.folders.find((f) => f.id === dir);
      if (here) {
        const up = here.parent;
        into(up);
        at = Math.max(0, lib.folders.filter((f) => f.parent === up).findIndex((f) => f.id === here.id));
      } else if (e.key === "ArrowLeft") [col, at] = [0, 0];
    }
  }
  /** Escape empties the box first, then closes. */
  function escape(e: Event) {
    e.preventDefault();
    if (query) [query, col, at] = ["", 0, 0];
    else close();
  }
  const show = (el: HTMLDialogElement) => {
    el.showModal();
    return () => el.close();
  };
  const crumbs = $derived.by(() => {
    const out: { id: number | null; name: string }[] = [];
    for (let f = lib.folders.find((x) => x.id === dir); f; f = lib.folders.find((x) => x.id === f!.parent)) out.unshift(f);
    return [{ id: null, name: "Saved hosts" }, ...out];
  });
</script>

<dialog {@attach show} aria-label="Open a connection" oncancel={escape} onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="box">
    <div class="row top">
      <input
        bind:this={box}
        class="field grow"
        role="combobox"
        aria-label="Find a host, or type user@address"
        aria-expanded="true"
        aria-controls={q || side === 0 ? `${id}-a` : `${id}-b`}
        aria-activedescendant={now ? `${id}-${side === 1 ? "b" : on < recent.length || q ? "a" : "s"}-${q || side === 1 || on < recent.length ? on : on - recent.length}` : undefined}
        placeholder="Find a host, or type user@address"
        spellcheck="false"
        autocomplete="off"
        bind:value={query}
        oninput={() => ([col, at] = [0, 0])}
        onkeydown={keys}
      />
      <button class="h icon shut" aria-label="Close" title="Close" onclick={close}><Icon name="close" size={11} /></button>
    </div>

    {#if q}
      <div class="one">
        {#if !found.length}<p class="mut" role="status">Nothing called “{q}”. To reach a new server, type user@address.</p>{/if}
        <Rows rows={found} id="{id}-a" label="Results" {on} over={over(0)} {run} />
      </div>
    {:else}
      <div class="two">
        <div class="col">
          {#if recent.length}
            <h2 class="note">Recent</h2>
            <Rows rows={recent} id="{id}-a" label="Recent" on={side === 0 && on < recent.length ? on : -1} over={over(0)} {run} />
          {/if}
          <h2 class="note">On this PC</h2>
          <Rows rows={shells} id="{id}-s" label="On this PC" on={side === 0 ? on - recent.length : -1} over={(i) => over(0)(recent.length + i)} {run} />
        </div>
        <div class="col">
          <nav aria-label="Folder">
            {#each crumbs as c, i (c.id)}
              {#if i}<span class="mut" aria-hidden="true">/</span>{/if}
              <button class={["note", { here: i && i === crumbs.length - 1 }]} onclick={() => into(c.id)}>{c.name}</button>
            {/each}
          </nav>
          {#if saved.length}
            <Rows rows={saved} id="{id}-b" label="Saved hosts" on={side === 1 ? on : -1} over={over(1)} {run} />
          {:else}
            <p class="mut">Nothing saved here yet.</p>
            {#if !lib.hosts.length}<button class="link" onclick={() => (close(), app.importHosts())}>Import SSH config</button>{/if}
          {/if}
        </div>
      </div>
    {/if}

    <footer class="row">
      <button class="link" onclick={() => (close(), void hosts.add("", dir))}>New host</button>
      <span class="grow note">{tip}</span>
    </footer>
  </div>
</dialog>

<style>
  dialog { width: min(760px, calc(100vw - 40px)); height: min(520px, calc(100vh - 110px)); margin-top: 72px; padding: 0; overflow: hidden; border: 1px solid var(--line); border-radius: 14px; background: var(--side); color: var(--fg); box-shadow: 0 20px 60px rgb(0 0 0 / 0.4); animation: in 140ms var(--ease); }
  dialog::backdrop { background: rgb(8 10 14 / 0.62); }
  .box { height: 100%; display: flex; flex-direction: column; }
  .top { gap: 8px; padding: 12px 12px 8px; }
  input { height: 42px; }
  .shut { width: 32px; height: 32px; }
  .one, .two { flex: 1 1 0; min-height: 0; }
  .one { overflow: auto; padding: 0 8px 8px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; }
  .col { min-height: 0; overflow: auto; padding: 0 8px 10px; display: flex; flex-direction: column; align-items: flex-start; }
  .col + .col { border-left: 1px solid var(--line); }
  h2, nav { padding: 10px 10px 5px; font-weight: 500; }
  nav { display: flex; flex-wrap: wrap; gap: 6px; }
  nav .here { color: var(--fg); }
  p { padding: 8px 10px; }
  .col > .link { margin-left: 10px; }
  footer { flex: none; gap: 12px; padding: 12px 18px; border-top: 1px solid var(--line); }
  footer span { text-align: right; }
  @keyframes in { from { opacity: 0; transform: translateY(-6px); } }
</style>
