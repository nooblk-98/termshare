<script lang="ts">
  // Everything about one host, on the right of the hosts screen.
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { Host } from "../bindings/Host";
  import { hostColor } from "../library";
  import { groupColor } from "../theme";
  import { status, waits } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";
  import { hostsApi } from "./api";
  import CredentialForm from "./CredentialForm.svelte";
  import HostForm from "./HostForm.svelte";
  import { hosts } from "./hosts.svelte";
  import { available, folderCredential, offers, originLabel, SIGN_IN } from "./inherit";

  const host = $derived(hosts.host!);
  const lib = $derived(hosts.lib);
  const session = $derived(hosts.sessionOf(host.id));
  const logins = $derived(offers(lib, host));
  const login = $derived(logins.find((o) => o.default)?.credential);
  const others = $derived(lib.credentials.filter((c) => !logins.some((o) => o.credential.id === c.id)));
  // Those of other hosts and folders are kept apart: they were made for somewhere else.
  const free = $derived(available(lib, host.folder).filter((c) => others.includes(c)));
  const elsewhere = $derived(others.filter((c) => !free.includes(c)));
  const access = $derived(app.config.host_profiles[host.id]);

  // These belong to the host on screen and close when it changes.
  let menuFor = $state<number | null>(null);
  let addingTo = $state<number | null>(null);
  const menu = $derived(menuFor === host.id);
  const adding = $derived(addingTo === host.id);
  let pick = $state("new");
  let form = $state<CredentialForm>();

  const save = (patch: Partial<Host>) => app.do(hostsApi.saveHost({ ...host, ...patch }));
  const short = (c: Credential) => [c.user, SIGN_IN[c.auth.kind]].filter(Boolean).join(", ");

  function connect(credential: number | null = null) {
    menuFor = null;
    hosts.open(host.id, credential);
  }
  function makeDefault(c: Credential, own: boolean) {
    // The folder's default needs no choice of its own, so it keeps following the folder.
    const follows = !own && folderCredential(lib, host.folder)?.credential.id === c.id;
    void save({ default_credential: follows ? null : c.id });
  }
  async function add(e: SubmitEvent) {
    e.preventDefault();
    const id = pick === "new" ? await form?.save() : +pick;
    if (id !== undefined && (await save({ credentials: [...host.credentials, id] })) !== undefined) addingTo = null;
  }
  function credentialMenu(e: MouseEvent, c: Credential) {
    hosts.menu(e, [
      { label: "Connect once with this", run: () => connect(c.id) },
      { label: "Edit credential", run: () => (hosts.dialog = { kind: "credential", id: c.id }) },
      ...(host.credentials.includes(c.id) ? (["line", { label: "Remove from host", run: () => drop(c.id) }] as const) : []),
    ]);
  }
  const drop = (id: number) => void save({ credentials: host.credentials.filter((c) => c !== id) });
  function keys(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    if (menuFor !== null) menuFor = null;
    else if (addingTo !== null) addingTo = null;
  }
</script>

<svelte:window onkeydown={keys} onpointerdown={(e) => menu && !(e.target instanceof Element && e.target.closest(".connect")) && (menuFor = null)} />

<aside aria-label="Host details">
  <div class="head">
    <div class="who">
      <span class="glyph" style:color={groupColor(hostColor(lib, host), app.tokens.dark)}><Icon name={host.kind} size={23} /></span>
      <div class="grow">
        <h2 class="cut">{host.name}</h2>
        <div class="status"><span class={["dot", { on: session?.alive && !waits(session) }]}></span>{!session ? "Not connected" : session.alive && !waits(session) ? "Session open" : status(session).text}</div>
      </div>
      <div class="tools">
        <button class={["h icon", { on: hosts.editing }]} aria-label="Host settings" title="Host settings" aria-pressed={hosts.editing} onclick={() => (hosts.editing = !hosts.editing)}><Icon name="gear" size={17} /></button>
        <button class="h icon" aria-label="Close details" title="Close details" onclick={() => hosts.closeDetails()}><Icon name="close" size={11} /></button>
      </div>
    </div>
    <div class="connect">
      <button class="main" onclick={() => connect()}>{session ? "Open" : "Connect"}<span class="grow cut">as {login?.user || host.user || "you choose"}</span></button>
      <button class="more" aria-label="Connect with another credential" title="Connect with another credential" aria-expanded={menu} disabled={!logins.length} onclick={() => (menuFor = menu ? null : host.id)}><Icon name="down" /></button>
      {#if menu}
        <div class="menu" role="group" aria-label="Connect once as">
          <div class="note">Connect once as</div>
          {#each logins as o (o.credential.id)}
            <button onclick={() => connect(o.credential.id)}><span class="grow"><b class="cut">{o.credential.name}</b><span class="note cut">{short(o.credential)}</span></span>{#if o.default}<span class="note">Default</span>{/if}</button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <div class="body">
    {#if hosts.editing}
      {#key host.id}<HostForm {host} />{/key}
    {:else}
      <div class="view">
        <section>
          <div class="row title"><h3 class="grow">Credentials</h3><button class="h icon" aria-label="Add credential" title="Add credential" aria-expanded={adding} onclick={() => ((pick = "new"), (addingTo = adding ? null : host.id))}><Icon name="plus" size={15} /></button></div>
          {#each logins as { credential: c, from, own, default: on } (c.id)}
            <div class={["login", { on }]} role="presentation" oncontextmenu={(e) => credentialMenu(e, c)}>
              <button class="pick-login" aria-pressed={on} title="Make default" onclick={() => makeDefault(c, own)}>
                <span class="radio" aria-hidden="true"></span>
                <span class="grow">
                  <span class="line"><b class="cut">{c.name}</b>{#if on}<span class="badge">Default</span>{/if}</span>
                  <span class="line mut"><span class="cut">{short(c)}</span>{#if from}<span class="tag cut" title="From {from.name}">{folderCredential(lib, host.folder)?.credential.id === c.id ? "Folder default" : "Folder"}</span>{:else if !own}<span class="tag">Global</span>{/if}</span>
                </span>
              </button>
              <button class="h icon small" aria-label="Edit {c.name}" title="Edit credential" onclick={() => (hosts.dialog = { kind: "credential", id: c.id })}><Icon name="edit" size={14} /></button>
              {#if own}<button class="h icon small" aria-label="Remove {c.name} from host" title="Remove from host" onclick={() => drop(c.id)}><Icon name="close" /></button>{/if}
            </div>
          {/each}
          {#if !logins.length && !adding}<p class="mut">None yet. ssh uses its own keys, or asks for a password when you connect.</p>{/if}
          {#if adding}
            <form onsubmit={add}>
              {#if others.length}
                <label class="labelled"><span>Credential</span><select class="field" bind:value={pick}><option value="new">Create a new one</option>{#each free as c (c.id)}<option value={String(c.id)}>{c.name}</option>{/each}{#if elsewhere.length}<optgroup label="From other hosts and folders">{#each elsewhere as c (c.id)}<option value={String(c.id)}>{c.name}</option>{/each}</optgroup>{/if}</select></label>
              {/if}
              {#if pick === "new"}<CredentialForm bind:this={form} />{/if}
              <div class="row"><button class="btn solid tall grow">Add</button><button type="button" class="btn tall" onclick={() => (addingTo = null)}>Cancel</button></div>
            </form>
          {/if}
        </section>
        <section>
          <h3>Agent access</h3>
          <div class="row"><span class="grow cut">{access?.value}</span><span class="mut cut">{access && originLabel(access.origin)}</span></div>
          <p class="mut">Private until you share it. Agents never see credentials.</p>
        </section>
      </div>
    {/if}
  </div>
</aside>

<style>
  aside { width: 372px; flex: none; display: flex; flex-direction: column; background: var(--side); border-left: 1px solid var(--line); }
  .head { padding: 18px 20px 20px; display: flex; flex-direction: column; gap: 16px; border-bottom: 1px solid var(--line); }
  .who { display: flex; align-items: flex-start; gap: 13px; }
  .glyph { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border-radius: 11px; background: var(--raise); }
  h2 { font-size: 17px; line-height: 1.45; }
  .status { display: flex; align-items: center; gap: 7px; font-size: 13px; color: var(--mut); }
  .dot { width: 7px; height: 7px; border: 1.5px solid var(--mut); border-radius: 50%; }
  .dot.on { border-color: var(--ok); background: var(--ok); }
  .tools { display: flex; margin-right: -6px; }
  .icon { width: 34px; height: 34px; border-radius: 8px; }
  .icon.on { background: var(--raise); }
  .icon.small { width: 28px; height: 28px; margin-right: 4px; border-radius: 7px; }

  .connect { position: relative; display: flex; gap: 1px; }
  .main, .more { height: 42px; display: flex; align-items: center; background: var(--solid); color: var(--onsolid); transition: filter 90ms; }
  .main:hover, .more:hover:not(:disabled) { filter: brightness(1.1); }
  .main { flex: 1; min-width: 0; gap: 10px; padding: 0 14px; border-radius: 9px 0 0 9px; font-weight: 600; }
  .main .grow { text-align: right; font-size: 13px; font-weight: 500; }
  .more { width: 42px; justify-content: center; border-radius: 0 9px 9px 0; }
  .menu { position: absolute; z-index: 6; top: 48px; left: 0; right: 0; max-height: 320px; overflow: auto; padding: 6px; border: 1px solid var(--line); border-radius: 11px; background: var(--raise); box-shadow: 0 14px 34px rgb(0 0 0 / 0.4); animation: in 110ms var(--ease); }
  .menu > .note { padding: 6px 10px 8px; }
  .menu button { width: 100%; padding: 9px 10px; display: flex; align-items: center; gap: 11px; border-radius: 8px; }
  .menu button:hover, .menu button:focus-visible { background: var(--line); }
  .menu b, .menu .cut { display: block; }
  b { font-weight: 500; }

  .body { flex: 1 1 0; min-height: 0; overflow: auto; }
  .view { padding: 18px 20px 24px; display: flex; flex-direction: column; gap: 26px; }
  section { display: flex; flex-direction: column; gap: 10px; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; }
  p { font-size: 13px; text-wrap: pretty; }
  .row { gap: 10px; }
  .title { min-height: 32px; }
  .title .icon { margin-right: -6px; }
  .login { display: flex; align-items: center; border: 1px solid var(--line); border-radius: 9px; }
  .login.on { border-color: var(--mut); background: var(--raise); }
  .login.on .icon:hover { background: var(--line); }
  .pick-login { flex: 1; min-width: 0; min-height: 54px; padding: 8px 4px 8px 12px; display: flex; align-items: center; gap: 11px; border-radius: 9px; }
  .radio { width: 15px; height: 15px; flex: none; border: 1.5px solid var(--mut); border-radius: 50%; }
  .on .radio { border: 4.5px solid var(--fg); }
  .line { display: flex; align-items: center; gap: 8px; }
  .line.mut { margin-top: 3px; font-size: 13px; }
  .badge { flex: none; padding: 1px 7px; border-radius: 5px; background: var(--solid); color: var(--onsolid); font-size: 11px; font-weight: 600; }
  .tag { flex: none; padding: 0 7px; border: 1px solid var(--mut); border-radius: 5px; font-size: 12px; line-height: 18px; }
  form { padding: 14px; display: flex; flex-direction: column; gap: 12px; border: 1px solid var(--line); border-radius: 9px; background: var(--bg); animation: in 140ms var(--ease); }
  @keyframes in { from { opacity: 0; transform: translateY(-4px); } }
</style>
