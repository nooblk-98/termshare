<script lang="ts">
  // Every credential, by who it is offered to: every host, a folder, or one host.
  import { SvelteMap } from "svelte/reactivity";
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { KeyInfo } from "../bindings/KeyInfo";
  import type { VaultState } from "../bindings/VaultState";
  import { chain, folderColor } from "../library";
  import { groupColor } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { vault } from "../vault/api";
  import { hostsApi } from "./api";
  import CredentialDetail from "./CredentialDetail.svelte";
  import { hosts, type Scope } from "./hosts.svelte";
  import { folderTree, offers, path, placed, placeOf, SIGN_IN, within } from "./inherit";

  const lib = $derived(hosts.lib);
  // The folder or host on screen may be deleted from elsewhere.
  const folder = $derived(hosts.credentials?.kind === "folder" ? lib.folders.find((f) => f.id === (hosts.credentials as { id: number }).id) : undefined);
  const host = $derived(hosts.credentials?.kind === "host" ? lib.hosts.find((h) => h.id === (hosts.credentials as { id: number }).id) : undefined);
  const scope = $derived<Scope | null>(folder ? { kind: "folder", id: folder.id } : host ? { kind: "host", id: host.id } : hosts.credentials?.kind === "global" ? hosts.credentials : null);
  const picked = $derived(lib.credentials.find((c) => c.id === hosts.picked));

  let query = $state("");
  let keptIn = $state<"all" | "system" | "vault">("all");

  const ids = (list: number[]) => list.flatMap((id) => lib.credentials.find((c) => c.id === id) ?? []);
  const global = $derived(lib.credentials.filter((c) => c.global));
  const withOwn = $derived(lib.hosts.filter((h) => h.credentials.length));

  /** One list on screen. `first` is the one used when nothing else is picked. */
  type Group = { name: string; list: Credential[]; first?: number; quiet?: boolean; open?: Scope };
  const groups = $derived.by(() => {
    const everywhere: Group = { name: "Every host", list: global, first: global[0]?.id, open: { kind: "global" } };
    const ofFolder = (f: (typeof lib.folders)[number]): Group => ({ name: path(lib, f.id), list: ids(f.credentials), first: f.credentials[0], open: { kind: "folder", id: f.id } });
    const ofHost = (h: (typeof lib.hosts)[number]): Group => ({ name: h.name, list: ids(h.credentials), first: h.default_credential ?? h.credentials[0], quiet: true, open: { kind: "host", id: h.id } });
    let out: Group[];
    if (!scope) out = [everywhere, ...folderTree(lib).map((x) => ofFolder(x.folder)), ...withOwn.map(ofHost), { name: "Not used", list: lib.credentials.filter((c) => !placed(lib, c)) }];
    else if (scope.kind === "global") out = [everywhere];
    else {
      // What is set here, then what comes from above, then what single hosts in here have.
      const above = chain(lib, folder ? folder.parent : host!.folder).reverse();
      out = [folder ? ofFolder(folder) : { ...ofHost(host!), quiet: false }];
      const seen = [...(folder ?? host!).credentials];
      for (const g of [...above.map(ofFolder), everywhere]) {
        const list = g.list.filter((c) => !seen.includes(c.id));
        seen.push(...list.map((c) => c.id));
        out.push({ ...g, name: `Also offered, from ${g.name}`, list, first: undefined, quiet: true });
      }
      if (folder) out.push(...withOwn.filter((h) => within(lib, h.folder, folder.id)).map(ofHost));
    }
    const q = query.trim().toLowerCase();
    const fits = (c: Credential, g: Group) => (keptIn === "all" || placeOf(c) === keptIn) && (!q || [c.name, c.user, g.name].join(" ").toLowerCase().includes(q));
    return out.map((g) => ({ ...g, list: g.list.filter((c) => fits(c, g)) })).filter((g) => g.list.length);
  });

  // What each key file is. Read once; an edit of the path reads it again.
  const keys = new SvelteMap<string, KeyInfo | string>();
  const asked = new Set<string>();
  $effect(() => {
    for (const c of lib.credentials)
      if (c.auth.kind === "key" && !asked.has(c.auth.path)) {
        const p = c.auth.path;
        asked.add(p);
        hostsApi.inspectKey(p, null).then((i) => keys.set(p, i), (e) => keys.set(p, String(e)));
      }
  });
  const keyOf = (c: Credential) => (c.auth.kind === "key" ? keys.get(c.auth.path) : undefined);
  const infoOf = (c: Credential) => {
    const found = keyOf(c);
    return typeof found === "object" ? found : null;
  };
  const how = (c: Credential) => (c.auth.kind === "key" && infoOf(c) ? `${infoOf(c)!.kind} key` : SIGN_IN[c.auth.kind]);

  /** How many hosts sign in with it unless another is picked. */
  const counts = $derived.by(() => {
    const out = new Map<number, number>();
    for (const h of lib.hosts) for (const o of offers(lib, h)) if (o.default) out.set(o.credential.id, (out.get(o.credential.id) ?? 0) + 1);
    return out;
  });
  const uses = (c: Credential) => (counts.get(c.id) === 1 ? "1 host" : counts.has(c.id) ? `${counts.get(c.id)} hosts` : "Not used");

  let info = $state.raw<VaultState | null>(null);
  $effect(() => vault.onChange((s) => (info = s)));
  $effect(() => void vault.state().then((s) => (info = s), () => {}));
  const locked = $derived(info && !info.open ? lib.credentials.filter((c) => placeOf(c) === "vault").length : 0);

  const show = (next: Scope | null) => ((hosts.credentials = next), (hosts.picked = null));
  const key = (s: Scope | null) => (!s ? "all" : s.kind === "global" ? "global" : `${s.kind}:${s.id}`);
  const tint = (id: number) => groupColor(folderColor(lib, id), app.tokens.dark);
  const title = $derived(folder ? path(lib, folder.id) : host ? host.name : scope ? "Every host" : "Credentials");
  const count = (folderId: number) => lib.folders.find((f) => f.id === folderId)!.credentials.length;

  /** Each folder, followed by its hosts that have their own. */
  type Row = { id: number; name: string; depth: number; scope: Scope };
  const rows = $derived.by(() => {
    const out: Row[] = [];
    const own = (parent: number | null, depth: number) => withOwn.filter((h) => h.folder === parent).map((h): Row => ({ id: h.id, name: h.name, depth, scope: { kind: "host", id: h.id } }));
    const add = (parent: number | null, depth: number) => {
      for (const f of lib.folders.filter((x) => x.parent === parent)) {
        out.push({ id: f.id, name: f.name, depth, scope: { kind: "folder", id: f.id } });
        out.push(...own(f.id, depth + 1));
        add(f.id, depth + 1);
      }
    };
    add(null, 0);
    out.push(...own(null, 0));
    // A host picked from elsewhere, with nothing of its own yet.
    if (host && !host.credentials.length) out.push({ id: host.id, name: host.name, depth: 0, scope: { kind: "host", id: host.id } });
    return out;
  });
</script>

<aside aria-label="Who credentials are offered to">
  <h2>Offered to</h2>
  <div class="tree">
    <button class={["h", { on: !scope }]} aria-current={!scope ? "true" : undefined} onclick={() => show(null)}>
      <span class="mut"><Icon name="grid" size={16} /></span><span class="grow">All</span><span class="n">{lib.credentials.length}</span>
    </button>
    <button class={["h", { on: scope?.kind === "global" }]} aria-current={scope?.kind === "global" ? "true" : undefined} onclick={() => show({ kind: "global" })}>
      <span class="mut"><Icon name="web" size={16} /></span><span class="grow">Every host</span><span class="n">{global.length}</span>
    </button>
    {#each rows as r (r.id)}
      {const on = $derived(key(scope) === key(r.scope))}
      <button class={["h", { on, host: r.scope.kind === "host" }]} style:padding-left="{10 + r.depth * 16}px" aria-current={on ? "true" : undefined} onclick={() => show(r.scope)}>
        {#if r.scope.kind === "folder"}
          <span style:color={tint(r.id)}><Icon name="folder" size={16} /></span><span class="grow cut">{r.name}</span><span class="n">{count(r.id)}</span>
        {:else}
          <Icon name={lib.hosts.find((h) => h.id === r.id)?.kind ?? "server"} size={14} /><span class="grow cut">{r.name}</span><span class="n">{lib.hosts.find((h) => h.id === r.id)?.credentials.length}</span>
        {/if}
      </button>
    {/each}
  </div>
</aside>

<div class="split">
<main class="page">
  <div class="page-body">
    <div class="row head">
      <h1 class="grow cut">{title}</h1>
      <button class="btn tall" onclick={() => (hosts.dialog = { kind: "keygen", scope: scope ?? { kind: "global" } })}>Generate key</button>
      <button class="btn solid tall" onclick={() => (hosts.dialog = { kind: "credential", id: null, scope: scope ?? { kind: "global" } })}>New credential</button>
    </div>

    {#if locked}
      <div class="banner" role="alert">
        <Icon name="vault" size={19} />
        <span class="grow">The vault is locked. {locked === 1 ? "1 credential asks" : `${locked} credentials ask`} to be unlocked before use.</span>
        <button class="btn" onclick={() => void app.unlockVault()}>Unlock vault</button>
      </div>
    {/if}

    {#if lib.credentials.length}
      <div class="row filters">
        <input class="field grow" aria-label="Find a credential" placeholder="Find a credential" spellcheck="false" bind:value={query} />
        <Segmented label="Kept in" value={keptIn} options={[["all", "All"], ["system", app.windows ? "Windows" : "System"], ["vault", "Vault"]]} change={(v) => (keptIn = v)} />
      </div>
      {#each groups as g (g.name + key(g.open ?? null))}
        <section class={{ quiet: g.quiet }}>
          <h2>{#if g.open && key(g.open) !== key(scope)}<button class="plain" onclick={() => show(g.open!)}>{g.name}</button>{:else}{g.name}{/if}</h2>
          <div class="list">
            {#each g.list as c (c.id)}
              <button class={["h item", { on: picked?.id === c.id, narrow: picked }]} aria-pressed={picked?.id === c.id} onclick={() => (hosts.picked = picked?.id === c.id ? null : c.id)}>
                <span class="who">
                  <span class="row name"><b class="cut">{c.name}</b>{#if c.id === g.first}<span class="tag">Default</span>{/if}</span>
                  <span class="note mono cut">{c.user}</span>
                </span>
                <span class="cut">{how(c)}</span>
                <span class="row at">
                  {#if placeOf(c) !== "ask"}<Icon name={placeOf(c) === "vault" ? "vault" : "win"} size={17} />{placeOf(c) === "vault" ? "Vault" : app.windows ? "Windows" : "System"}
                  {:else}<span class="mut">{c.auth.kind === "agent" ? "Agent" : "Not kept"}</span>{/if}
                </span>
                {#if !picked}<span class="mut uses">{uses(c)}</span>{/if}
              </button>
            {/each}
          </div>
        </section>
      {:else}
        <p class="mut" role="status">{query.trim() ? `No credential matches “${query.trim()}”.` : "Nothing here yet."}</p>
      {/each}
    {:else}
      <p class="mut intro">A credential is how you sign in to a server. Save it once and offer it to one host, a folder, or all of them. Agents never see it.</p>
      <dl class="list">
        <div><dt><Icon name="win" size={18} />{app.windows ? "Windows" : "System"}</dt><dd>Kept on this PC, for your account only.</dd></div>
        <div><dt><Icon name="vault" size={18} />Vault</dt><dd>Encrypted by TermShare under a master password. It can sync with Bitwarden.</dd></div>
      </dl>
    {/if}
  </div>
</main>

{#if picked}
  {#key picked.id}<CredentialDetail credential={picked} info={infoOf(picked)} unreadable={typeof keyOf(picked) === "string" ? (keyOf(picked) as string) : ""} />{/key}
{/if}
</div>

<style>
  .split { flex: 1 1 0; min-width: 0; min-height: 0; display: flex; position: relative; container-type: inline-size; }
  aside { width: 232px; flex: none; padding: 16px 10px; display: flex; flex-direction: column; gap: 10px; background: var(--side); border-right: 1px solid var(--line); }
  aside h2 { padding: 0 10px; }
  .tree { flex: 1 1 0; min-height: 0; margin: -3px; padding: 3px; overflow: auto; display: flex; flex-direction: column; gap: 2px; }
  .tree button { height: 34px; flex: none; padding: 0 10px; display: flex; align-items: center; gap: 10px; border-radius: 8px; }
  /* A single host steps back until it is picked. */
  .tree .host { height: 30px; color: var(--mut); font-size: 13px; }
  .tree .on { background: var(--raise); color: var(--fg); font-weight: 600; }
  .n { font-size: 13px; font-weight: 400; color: var(--mut); }
  .head { gap: 10px; }
  .banner { padding: 12px 12px 12px 16px; display: flex; align-items: center; gap: 13px; border: 1px solid var(--ask); border-radius: 11px; }
  .filters { gap: 10px; }
  .filters .field { height: 36px; }
  section { display: flex; flex-direction: column; gap: 8px; }
  h2 { font-size: 13px; color: var(--mut); font-weight: 500; }
  .plain:hover { text-decoration: underline; }
  .list { border: 1px solid var(--line); border-radius: 12px; background: var(--side); overflow: hidden; }
  .item { width: 100%; min-height: 60px; padding: 9px 16px; display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr) 110px 80px; align-items: center; gap: 14px; }
  .item.narrow { grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr) 100px; }
  .item + .item { border-top: 1px solid var(--line); }
  .item.on { background: var(--raise); }
  .who { min-width: 0; }
  .who .note { display: block; }
  .name { gap: 9px; }
  .tag { flex: none; padding: 0 7px; border: 1px solid var(--line); border-radius: 5px; font-size: 12px; color: var(--mut); }
  .at { gap: 8px; white-space: nowrap; }
  .uses { text-align: right; white-space: nowrap; }
  .quiet { opacity: 0.6; transition: opacity 90ms; }
  .quiet:hover, .quiet:focus-within { opacity: 1; }
  .intro { text-wrap: pretty; }
  dl div { padding: 14px 16px; display: flex; gap: 14px; }
  dl div + div { border-top: 1px solid var(--line); }
  dt { width: 110px; flex: none; display: flex; align-items: center; gap: 9px; font-weight: 600; }
  dd { color: var(--mut); }
</style>
