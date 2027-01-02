<script lang="ts">
  import { app } from "../app.svelte";
  import type { Host } from "../bindings/Host";
  import { hostMatches, folderColor, hostColor } from "../library";
  import { groupColor } from "../theme";
  import { status, waits } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";
  import FolderList from "./FolderList.svelte";
  import FolderSettings from "./FolderSettings.svelte";
  import HostPanel from "./HostPanel.svelte";
  import NewHost from "./NewHost.svelte";
  import { hosts } from "./hosts.svelte";
  import { count, defaultLogin, loginText, originLabel, path, within } from "./inherit";
  import Peek from "./Peek.svelte";

  let query = $state("");
  const q = $derived(query.trim());
  const lib = $derived(hosts.lib);
  // The folder on screen may be deleted from elsewhere.
  const folder = $derived(lib.folders.find((f) => f.id === hosts.folder));
  const gallery = $derived(hosts.view ? hosts.view === "gallery" : !folder);
  const shown = $derived(lib.hosts.filter((h) => within(lib, h.folder, folder?.id ?? null) && (!q || hostMatches(lib, h, q))));
  const cards = $derived(q ? [] : lib.folders.filter((f) => f.parent === (folder?.id ?? null)));
  const sections = $derived([["Open now", shown.filter((h) => hosts.sessionOf(h.id))], ["Saved", shown.filter((h) => !hosts.sessionOf(h.id))]] as const);
  const details = $derived(!!hosts.draft || !!hosts.host);

  const tint = (id: number | null) => groupColor(folderColor(lib, id), app.tokens.dark);
  const inside = (id: number) => {
    const folders = lib.folders.filter((f) => f.parent === id).length;
    return [count(lib.hosts.filter((h) => within(lib, h.folder, id)).length, "host"), folders && count(folders, "folder")].filter(Boolean).join(", ");
  };
  const goLabel = (h: Host) => `${hosts.sessionOf(h.id) ? "Open" : "Connect to"} ${h.name}`;

  // The first click of a double click must not move the cards, so details wait a moment.
  let timer = 0;
  function click(e: MouseEvent, h: Host) {
    clearTimeout(timer);
    if (e.detail > 1) hosts.open(h.id);
    else timer = window.setTimeout(() => hosts.select(h.id), e.detail ? 230 : 0);
  }
  $effect(() => () => clearTimeout(timer));
</script>

{#snippet glyph(h: Host)}
  <span class="glyph" style:color={groupColor(hostColor(lib, h), app.tokens.dark)}><Icon name={h.kind} size={19} /></span>
{/snippet}
{#snippet go(h: Host)}
  <button class="h go" aria-label={goLabel(h)} title={goLabel(h)} onclick={() => hosts.open(h.id)}><Icon name="terminal" /></button>
{/snippet}

<FolderList hidden={details && app.width < 1150} />
<main class="page">
  <header>
    <div class="title">
      <h1 class="cut" title={folder ? path(lib, folder.id) : undefined}>{folder ? path(lib, folder.id) : "All hosts"}</h1>
      {#if folder}
        <button class={["h icon tool", { on: hosts.folderSettings }]} aria-label="Folder settings" title="Folder settings" aria-expanded={hosts.folderSettings} onclick={() => (hosts.folderSettings = !hosts.folderSettings)}><Icon name="gear" size={17} /></button>
      {/if}
    </div>
    <div class="search"><Icon name="search" /><input class="field" aria-label="Search hosts" placeholder="Search" spellcheck="false" bind:value={query} onkeydown={(e) => e.key === "Escape" && (query = "")} /></div>
    <div class="views" role="group" aria-label="View">
      {#each [["gallery", "Gallery", "grid"], ["list", "List", "list"]] as const as [id, name, icon] (id)}
        <button aria-pressed={gallery === (id === "gallery")} aria-label={name} title={name} onclick={() => (hosts.view = id)}><Icon name={icon} /></button>
      {/each}
    </div>
    <button class="btn tall square" aria-label="Import SSH config" title="Import SSH config" onclick={() => (hosts.dialog = { kind: "import" })}><Icon name="import" /></button>
    <button class="btn solid tall" onclick={() => hosts.add("", folder?.id ?? null)}><Icon name="plus" />Add host</button>
  </header>

  {#if folder && hosts.folderSettings}{#key folder.id}<FolderSettings {folder} />{/key}{/if}

  {#if gallery}
    <div class="gallery">
      {#if cards.length}
        <section>
          <h2>Folders</h2>
          <div class="grid">
            {#each cards as f (f.id)}
              <button class="h folder" onclick={() => hosts.pickFolder(f.id)} oncontextmenu={(e) => hosts.menu(e, hosts.folderMenu(f))}>
                <svg aria-hidden="true" width="40" height="40" viewBox="0 0 34 34"><path d="M3 9a3 3 0 0 1 3-3h7l3.5 4H28a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3z" fill={tint(f.id)} /></svg>
                <span class="grow"><b class="cut">{f.name}</b><span class="mut">{inside(f.id)}</span></span>
              </button>
            {/each}
          </div>
        </section>
      {/if}
      {#each sections.filter(([, list]) => list.length) as [name, list] (name)}
        <section>
          <h2>{name}</h2>
          <div class="grid">
            {#each list as h (h.id)}
              {const s = $derived(hosts.sessionOf(h.id))}
              <article class={{ on: hosts.selected === h.id }}>
                <button class="h card" title="Double-click to open the terminal" onclick={(e) => click(e, h)} oncontextmenu={(e) => hosts.menu(e, hosts.hostMenu(h))}>
                  {#if s}<Peek id={s.id} />{/if}
                  <span class="who">{@render glyph(h)}<span class="grow"><b class="cut">{h.name}</b><span class="mono cut mut">{loginText(lib, h)}</span></span></span>
                  <span class="cut mut agents">Agents: {app.config.host_profiles[h.id]?.value}</span>
                </button>
                {@render go(h)}
              </article>
            {/each}
          </div>
        </section>
      {/each}
    </div>
  {:else if shown.length}
    <div class="table">
      <table>
        <thead><tr><th scope="col" style:width="35%">Host</th><th scope="col" style:width="28%">Credential</th><th scope="col" class="access" style:width="27%">Agent access</th><th scope="col" style:width="58px"><span class="unseen">Connect</span></th></tr></thead>
        <tbody>
          {#each shown as h (h.id)}
            {const login = $derived(defaultLogin(lib, h))}
            {const access = $derived(app.config.host_profiles[h.id])}
            {const s = $derived(hosts.sessionOf(h.id))}
            <tr class={{ on: hosts.selected === h.id }} oncontextmenu={(e) => hosts.menu(e, hosts.hostMenu(h))}>
              <th scope="row">
                <button title="Double-click to open the terminal" onclick={(e) => click(e, h)}>
                  {@render glyph(h)}
                  <span class="grow"><span class="name"><b class="cut">{h.name}</b>{#if s}<span class={["dot", { gone: !s.alive, wait: waits(s) }]} title={s.alive && !waits(s) ? "Session open" : status(s).text}></span>{/if}</span><span class="mono cut mut">{h.address}</span></span>
                </button>
              </th>
              <td><div class="cut">{login.credential?.name ?? "Ask each time"}</div><div class="note cut">{login.why}</div></td>
              <td class="access"><div class="cut">{access?.value}</div><div class="note cut">{access && originLabel(access.origin)}</div></td>
              <td>{@render go(h)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if !shown.length}
    <div class="empty mut">
      {#if q}<p>No host matches "{q}".</p>
      {:else if lib.hosts.length || lib.folders.length}<p>No hosts here yet. Use Add host to save one.</p>
      {:else}
        <p>No hosts yet. Use Add host to save the first one, or bring them over from your SSH config.</p>
        <button class="btn tall" onclick={() => (hosts.dialog = { kind: "import" })}>Import from SSH config</button>
      {/if}
    </div>
  {/if}
</main>
{#if hosts.draft}
  {#key hosts.draft}<NewHost start={hosts.draft.host} text={hosts.draft.text} />{/key}
{:else if details}<HostPanel />{/if}

<style>
  main { display: flex; flex-direction: column; }
  header { padding: 20px 24px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .title { flex: 1 1 auto; max-width: 100%; min-width: 0; display: flex; align-items: center; gap: 6px; }
  .tool { width: 34px; height: 34px; border-radius: 8px; }
  .tool.on { background: var(--raise); }
  .search { position: relative; }
  .search :global(svg) { position: absolute; left: 11px; top: 10px; color: var(--mut); pointer-events: none; }
  .search .field { width: 170px; height: 34px; padding-left: 34px; }
  .views { display: inline-flex; gap: 2px; padding: 2px; border: 1px solid var(--line); border-radius: 8px; }
  .views button { width: 34px; height: 28px; border-radius: 6px; display: grid; place-items: center; color: var(--mut); }
  .views [aria-pressed="true"] { background: var(--raise); color: var(--fg); }
  .square { width: 34px; padding: 0; }

  .gallery { padding: 0 24px 28px; display: flex; flex-direction: column; gap: 28px; }
  section { display: flex; flex-direction: column; gap: 12px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(225px, 100%), 1fr)); gap: 14px; }
  .folder { min-width: 0; padding: 16px; display: flex; align-items: center; gap: 14px; border: 1px solid var(--line); border-radius: 12px; background: var(--side); }
  .folder svg { flex: none; }
  .folder b, .who b, .who .mono { display: block; }
  b { font-weight: 600; }
  .folder b { font-size: 15px; }
  .folder .mut, .agents { font-size: 13px; }
  article { position: relative; min-width: 0; border: 1px solid var(--line); border-radius: 12px; overflow: hidden; background: var(--side); }
  article.on { border-color: var(--fg); }
  .card { display: block; width: 100%; }
  .card:focus-visible { outline-offset: -2px; border-radius: 12px; }
  .who { display: flex; align-items: center; gap: 12px; padding: 14px 54px 12px 14px; }
  .glyph { width: 36px; height: 36px; flex: none; display: grid; place-items: center; border-radius: 9px; background: var(--raise); }
  .mono { font-size: 12px; }
  .agents { display: block; padding: 0 14px 14px; }
  .go { width: 34px; height: 34px; display: grid; place-items: center; border: 1px solid var(--line); border-radius: 8px; }
  article .go { position: absolute; right: 12px; bottom: 47px; }

  .table { padding: 0 24px 24px; overflow-x: auto; container-type: inline-size; }
  table { width: 100%; table-layout: fixed; border-collapse: separate; border-spacing: 0; text-align: left; }
  /* Beside an open panel the Connect button matters more than the access column. */
  @container (max-width: 500px) { .access { display: none; } }
  th, td { height: 58px; padding: 0 12px; border-bottom: 1px solid var(--line); font-weight: 400; }
  thead th { height: 38px; font-size: 13px; font-weight: 500; color: var(--mut); }
  tr.on > * { background: var(--raise); }
  tr.on .glyph { background: var(--bg); }
  th button { width: 100%; height: 56px; display: flex; align-items: center; gap: 12px; }
  .name { display: flex; align-items: center; gap: 8px; }
  th .mono { display: block; }
  .dot { width: 7px; height: 7px; flex: none; border-radius: 50%; background: var(--ok); }
  .gone { background: var(--no); }
  .wait { background: var(--mut); }
  .unseen { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .empty { padding: 0 24px 28px; display: flex; flex-direction: column; align-items: flex-start; gap: 12px; }
</style>
