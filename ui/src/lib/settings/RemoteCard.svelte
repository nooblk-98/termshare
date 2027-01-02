<script lang="ts">
  // The address agents use, and remote access: the tunnel that makes it public.
  import { app } from "../app.svelte";
  import type { TunnelKind } from "../bindings/TunnelKind";
  import { api } from "../api";
  import Icon from "../ui/Icon.svelte";

  import Toggle from "../ui/Toggle.svelte";
  import { settingsApi } from "./api";

  const modes: [TunnelKind, string][] = [["quick", "Temporary"], ["named", "My domain"]];
  /** Tunnels that are listed but not built yet. */
  const soon = [["bore", "A small, simple tunnel"], ["frp", "Your own relay server"], ["TermShare hosted", "Nothing to set up"]];

  const prefs = $derived(app.settings.remote);
  const remote = $derived(app.live.remote);
  const live = $derived(remote.state === "on");
  const busy = $derived(remote.state === "starting" || live);
  const far = $derived(app.live.agents.filter((a) => a.remote));
  const local = $derived(app.live.server.startsWith("http://") ? app.live.server : null);
  const url = $derived(live && remote.url ? `${remote.url}/mcp` : local);

  /** Switched on, and waiting for Connect: nothing leaves this PC before that. */
  let setting = $state(false);
  const on = $derived(setting || remote.state !== "off");
  const needDomain = $derived(on && !busy && prefs.kind === "named" && remote.installed);

  let sure = $state(false);
  let picking = $state(false);
  let hostname = $state(app.settings.remote.hostname);
  let tunnelToken = $state("");
  let tokenSaved = $state(false);
  let problem = $state("");
  let log = $state.raw<string[] | null>(null);
  let copied = $state(false);

  $effect(() => {
    void app.do(settingsApi.tunnelTokenSaved()).then((saved) => (tokenSaved = !!saved));
  });

  async function start() {
    try {
      await settingsApi.remoteStart();
      setting = false;
    } catch (e) {
      setting = true;
      app.say(String(e));
    }
  }

  /** Show the choices. Connect starts the tunnel. */
  export function begin() {
    problem = "";
    setting = true;
  }

  const install = () => app.do(settingsApi.remoteInstall());

  /** The host name as typed, if it looks like one. */
  function typed(): string | null {
    const name = hostname.trim().replace(/^https?:\/\//i, "").replace(/\/.*$/, "").toLowerCase();
    const good = /^([a-z0-9-]+\.)+[a-z]{2,}$/.test(name);
    problem = good ? "" : "Type an address like agents.example.com.";
    return good ? name : null;
  }

  /** Sign in to Cloudflare, make the tunnel and connect. */
  async function setUp() {
    const name = typed();
    if (!name) return;
    try {
      await api.patchSettings({ remote: { ...prefs, hostname: name } });
      await settingsApi.cloudflareSetup(name);
    } catch (e) {
      return (problem = String(e));
    }
    // Switched off meanwhile: do not connect.
    if (setting) await start();
  }

  /** Connect with a tunnel that is already there: the one made here, or a token's. */
  async function connect() {
    const name = typed();
    if (!name) return;
    const made = remote.own === name && !tunnelToken.trim();
    if (!made && !tokenSaved && !tunnelToken.trim()) return (problem = "Paste the tunnel token from Cloudflare.");
    try {
      if (tunnelToken.trim()) {
        await settingsApi.saveTunnelToken(tunnelToken);
        tunnelToken = "";
        tokenSaved = true;
      }
      await api.patchSettings({ remote: { ...prefs, hostname: name } });
    } catch (e) {
      return (problem = String(e));
    }
    await start();
  }

  function turnOff() {
    if (remote.setup) void app.do(settingsApi.cloudflareCancel());
    sure = picking = setting = false;
    log = null;
    void app.do(settingsApi.remoteStop());
  }

  const flip = () => (!on ? begin() : far.length ? (sure = true) : turnOff());

  async function mode(kind: TunnelKind) {
    if (kind === prefs.kind) return;
    await app.do(settingsApi.remoteStop());
    await app.do(api.patchSettings({ remote: { ...prefs, kind } }));
    begin();
  }

  async function copy() {
    if (!url) return;
    await app.do(api.copyText(url));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  async function showLog() {
    log = log ? null : ((await app.do(settingsApi.remoteLog())) ?? []);
  }
</script>

<div class="card">
  <div class="part">
    <div class={["where", live ? "ok" : "mut"]}>
      <Icon name={busy ? "web" : "pc"} />
      <span role="status">{live ? "Reachable from anywhere" : remote.state === "starting" ? "Connecting to Cloudflare" : "This PC only"}</span>
    </div>
    {#if remote.state === "starting"}
      <p class="address">Getting your address…</p>
    {:else if url}
      <div class="line">
        <code class="mono pick address grow">{url}</code>
        <button class="btn tall" aria-label="Copy the address" onclick={copy}><Icon name="copy" />{copied ? "Copied" : "Copy"}</button>
      </div>
    {:else}
      <p class="no">{app.live.server || "Starting…"} No agent can connect from this PC. Change the port below and restart TermShare.</p>
    {/if}
  </div>

  <div class="part">
    <div class="line">
      <div class="grow">
        <h2>Remote access</h2>
        <p class="mut">{!live ? "For agents on other computers." : prefs.unattended ? "Remote agents follow the same rules as local ones. Turns off when TermShare closes." : "Every remote action waits for your OK. Turns off when TermShare closes."}</p>
      </div>
      {#if !on && prefs.used && remote.installed}<button class="btn tall solid" onclick={start}>Connect</button>{/if}
      <button class="switch" role="switch" aria-checked={on} aria-label="Remote access" onclick={flip}><span></span></button>
    </div>

    {#if on || prefs.used}
      <div class="line">
        <div class="grow">
          <span>Connect when TermShare starts</span>
          <p class="mut small">With the connection chosen here.</p>
        </div>
        <Toggle on={prefs.auto} label="Connect when TermShare starts" change={(auto) => app.do(api.patchSettings({ remote: { ...prefs, auto } }))} />
      </div>
      <div class="line">
        <div class="grow">
          <label for="share-as">Share sessions while it is on</label>
          <p class="mut small">A host or folder with its own profile keeps that one.</p>
        </div>
        <select id="share-as" class="field" value={prefs.share} onchange={(e) => app.do(api.patchSettings({ remote: { ...prefs, share: e.currentTarget.value } }))}>
          <option value="">Don't share</option>
          {#each app.config.profiles.filter((p) => p.name !== "Private") as p (p.name)}<option value={p.name}>{p.name}</option>{/each}
        </select>
      </div>
      <div class="line">
        <div class="grow">
          <span>Run without asking</span>
          <p class="mut small">Remote agents follow the same rules as agents on this PC. Anyone with the address and token gets them.</p>
        </div>
        <Toggle on={prefs.unattended} label="Let remote agents run without asking" change={(unattended) => app.do(api.patchSettings({ remote: { ...prefs, unattended } }))} />
      </div>
    {/if}

    {#if sure}
      <div class="box line" role="alert">
        <span class="grow">{far.map((a) => a.name).join(" and ")} will be disconnected.</span>
        <button class="btn tall" onclick={() => (sure = false)}>Keep it on</button>
        <button class="btn tall danger" onclick={turnOff}>Turn off</button>
      </div>
    {/if}
    {#if remote.state === "failed"}
      <div class="box failed line" role="alert">
        <span class="grow">{remote.problem ?? "The tunnel stopped."} Agents on this PC still work.</span>
        <button class="btn tall" onclick={start}>Try again</button>
      </div>
    {/if}

    {#if on}
      <div class="options">
        <div class="option">
          <span class="label mut">Through</span>
          <div class="picker grow">
            <button class="choice" aria-haspopup="listbox" aria-expanded={picking} aria-label="Connect through" onclick={() => (picking = !picking)}>
              <span class="grow">Cloudflare Tunnel</span><Icon name="down" />
            </button>
            {#if picking}
              <div class="list" role="listbox" aria-label="Connect through">
                <button role="option" aria-selected="true" onclick={() => (picking = false)}>
                  <span class="grow"><b>Cloudflare Tunnel</b><span class="mut">Free, no account needed</span></span><Icon name="check" />
                </button>
                {#each soon as [name, sub] (name)}
                  <button role="option" aria-selected="false" disabled>
                    <span class="grow"><b>{name}</b><span class="mut">{sub}</span></span><span class="mut">Soon</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </div>
        <div class="option">
          <span class="label mut">Address</span>
          <div class="modes" role="radiogroup" aria-label="Address">
            {#each modes as [kind, name] (kind)}
              <button role="radio" aria-checked={prefs.kind === kind} onclick={() => mode(kind)}>{name}</button>
            {/each}
          </div>
          <span class="grow mut small">{prefs.kind === "quick" ? "New each time you turn it on" : "Stays the same"}</span>
        </div>

        {#if !remote.installed}
          <div class="box line">
            <span class="grow">Cloudflare's tunnel program is needed once: about 56 MB from their GitHub releases, checked before use.</span>
            <button class="btn tall solid" disabled={remote.installing} onclick={install}>{remote.installing ? "Installing…" : "Install"}</button>
          </div>
        {/if}

        {#if !busy && remote.state !== "failed" && remote.installed && prefs.kind === "quick"}
          <button class="btn tall solid go" onclick={start}>Connect</button>
        {/if}

        {#if needDomain && remote.setup}
          <div class="box line" role="status">
            <span class="grow">{remote.setup.step}…</span>
            {#if remote.setup.url}
              {const page = $derived(remote.setup.url)}
              <button class="btn tall" onclick={() => app.do(api.copyText(page))}><Icon name="copy" />Copy sign-in link</button>
            {/if}
            <button class="btn tall" onclick={() => app.do(settingsApi.cloudflareCancel())}>Cancel</button>
          </div>
        {:else if needDomain}
          {const name = $derived(hostname.trim().toLowerCase())}
          {const made = $derived(remote.own !== null && remote.own === name)}
          {const ready = $derived(made || (tokenSaved && name === prefs.hostname.toLowerCase()))}
          <form class="domain" onsubmit={(e) => (e.preventDefault(), void (ready || tunnelToken.trim() ? connect() : setUp()))}>
            <label class="labelled grow"><span>Your address</span><input class="field mono" placeholder="agents.example.com" spellcheck="false" autocomplete="off" bind:value={hostname} /></label>
            <button class="btn tall solid">{ready ? "Connect" : "Set up with Cloudflare"}</button>
          </form>
          <p class="mut small">{ready ? "The tunnel for this address is set up." : "Your browser opens for you to allow it once. TermShare then makes the tunnel and the DNS record."}</p>
          {#if !ready}
            <details>
              <summary class="mut small">Use a tunnel token instead</summary>
              <form class="domain" onsubmit={(e) => (e.preventDefault(), void connect())}>
                <label class="labelled grow"><span>Cloudflare tunnel token</span><input class="field mono" type="password" autocomplete="off" placeholder={tokenSaved ? "Saved. Paste to replace it" : ""} bind:value={tunnelToken} /></label>
                <button class="btn tall">Connect</button>
              </form>
              <p class="mut small">In the Cloudflare dashboard, point the tunnel's host name at <span class="mono pick">http://127.0.0.1:{prefs.port}</span>.</p>
            </details>
          {/if}
          {#if problem}<p class="no small" role="alert">{problem}</p>{/if}
        {/if}

        {#if live || remote.state === "failed"}
          <button class="show mut small" aria-expanded={log !== null} onclick={showLog}>{log ? "Hide log" : "Show log"}</button>
          {#if log}<pre class="mono pick">{log.length ? log.join("\n") : "Nothing yet."}</pre>{/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .line select.field { width: 180px; flex: none; }
  .card { border: 1px solid var(--line); border-radius: 14px; background: var(--side); }
  .part { padding: 18px 20px; display: flex; flex-direction: column; gap: 12px; }
  .part + .part { border-top: 1px solid var(--line); }
  .where { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .line { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .address { font-size: 16px; overflow-wrap: anywhere; min-height: 34px; display: flex; align-items: center; }
  h2 { font-size: 15px; }
  .switch { width: 46px; height: 26px; flex: none; padding: 3px; border-radius: 13px; background: var(--raise); }
  .switch span { display: block; width: 20px; height: 20px; border-radius: 50%; background: var(--mut); transition: transform 140ms var(--ease); }
  .switch[aria-checked="true"] { background: var(--solid); }
  .switch[aria-checked="true"] span { background: var(--onsolid); transform: translateX(20px); }
  .box { padding: 14px; border-radius: 10px; background: var(--raise); }
  .box .grow { flex-basis: 200px; }
  .failed { background: none; border: 1px solid var(--no); }
  .options { display: flex; flex-direction: column; gap: 8px; padding-top: 14px; border-top: 1px solid var(--line); }
  .option { display: flex; align-items: center; gap: 16px; min-height: 40px; }
  .label { width: 92px; flex: none; }
  .picker { position: relative; }
  .choice { width: 100%; height: 38px; display: flex; align-items: center; gap: 10px; padding: 0 10px; border-radius: 8px; border: 1px solid var(--line); background: var(--bg); font-weight: 500; }
  .list { position: absolute; z-index: 5; top: 44px; left: 0; right: 0; padding: 6px; border-radius: 11px; background: var(--raise); border: 1px solid var(--line); box-shadow: 0 14px 34px rgba(0, 0, 0, 0.4); }
  .list button { width: 100%; min-height: 50px; display: flex; align-items: center; gap: 12px; padding: 6px 11px; border-radius: 7px; }
  .list [aria-selected="true"] { background: var(--bg); }
  .list b, .list .grow span { display: block; font-weight: 500; }
  .list .grow span { font-size: 13px; font-weight: 400; }
  .modes { display: flex; gap: 3px; padding: 3px; border-radius: 9px; border: 1px solid var(--line); background: var(--bg); }
  .modes button { height: 30px; padding: 0 13px; border-radius: 6px; font-weight: 500; color: var(--mut); }
  .modes [aria-checked="true"] { background: var(--raise); color: var(--fg); }
  .small { font-size: 13px; }
  .go { align-self: flex-start; margin-top: 6px; }
  .domain { display: flex; flex-wrap: wrap; align-items: end; gap: 12px; margin-top: 6px; }
  .domain .btn { height: 36px; }
  summary { cursor: pointer; width: max-content; padding: 4px 0; }
  details p { margin-top: 8px; }
  .show { align-self: flex-start; padding: 4px 0; text-decoration: underline; text-underline-offset: 3px; }
  pre { margin: 0; max-height: 220px; overflow: auto; padding: 12px 14px; border-radius: 9px; border: 1px solid var(--line); background: var(--term); font-size: 12.5px; line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
  .ok { color: var(--ok); }
  .no { color: var(--no); }
</style>
