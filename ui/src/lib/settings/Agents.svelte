<script lang="ts">
  import { app } from "../app.svelte";
  import type { Agent } from "../bindings/Agent";
  import type { AgentKind } from "../bindings/AgentKind";
  import type { AgentSetup } from "../bindings/AgentSetup";
  import type { AgentView } from "../bindings/AgentView";
  import { api } from "../api";
  import { ago } from "../text";
  import Icon from "../ui/Icon.svelte";
  import Modal from "../ui/Modal.svelte";
  import { settingsApi } from "./api";
  import RemoteCard from "./RemoteCard.svelte";

  /** Claude on the web takes an address and a token. ChatGPT needs a sign-in TermShare does not have yet. */
  type Tile = AgentKind | "claude" | "chatgpt";
  const kinds: [Tile, string][] = [["claude-code", "Claude Code"], ["codex", "Codex"], ["opencode", "OpenCode"], ["claude", "Claude"], ["chatgpt", "ChatGPT"], ["other", "Other"], ["chat", "Any chat"]];
  const web = (k: Tile) => k === "claude" || k === "chatgpt";
  let card = $state<ReturnType<typeof RemoteCard>>();

  const s = $derived(app.settings);
  const local = $derived(app.live.server.startsWith("http://"));
  const live = $derived(app.live.remote.state === "on");
  let kind = $state<Tile>("claude-code");
  let setup = $state.raw<AgentSetup | null>(null);
  let copied = $state("");
  let test = $state<{ ok: boolean; text: string } | null>(null);
  let replacing = $state(false);
  let replacingRemote = $state(false);

  $effect(() => {
    // The setup text follows the address: local, or public while remote access is on.
    void [app.live.server, app.live.remote.state, app.live.remote.url];
    const asked = kind;
    setup = null;
    test = null;
    if (!web(asked) && (local || live)) void app.do(settingsApi.agentSetup(asked as AgentKind)).then((r) => asked === kind && (setup = r ?? null));
  });

  async function copy(what: string, call: Promise<unknown>) {
    let failed = false;
    await call.catch((e) => ((failed = true), app.say(String(e))));
    if (failed) return;
    copied = what;
    setTimeout(() => copied === what && (copied = ""), 2000);
  }

  async function check() {
    test = { ok: true, text: "Testing…" };
    try {
      await settingsApi.testAgentServer();
      test = { ok: true, text: "✓ The local server answers and accepts the token" };
    } catch (e) {
      test = { ok: false, text: String(e) };
    }
  }

  function replace() {
    replacing = false;
    void app.do(settingsApi.replaceToken()).then(() => (test = null));
    app.say("New token. Set up your agents again.");
  }

  function replaceRemote() {
    replacingRemote = false;
    void app.do(settingsApi.newRemoteToken()).then(() => app.say("New remote token. Set up your remote agents again."));
  }

  function remotePort(input: HTMLInputElement) {
    const n = Number(input.value);
    if (Number.isInteger(n) && n >= 1024 && n <= 65535 && n !== s.port) return app.set({ remote: { ...s.remote, port: n } });
    input.value = String(s.remote.port);
    app.say(`Use a port from 1024 to 65535 other than ${s.port}.`);
  }

  function port(input: HTMLInputElement) {
    const n = Number(input.value);
    if (Number.isInteger(n) && n >= 1024 && n <= 65535) return app.set({ port: n });
    input.value = String(s.port);
    app.say("Use a port from 1024 to 65535.");
  }

  function places(a: Agent): string {
    const names = app.live.sessions.filter((x) => a.sessions.includes(x.id)).map((x) => x.name);
    if (!names.length) return "no session shared yet";
    return `in ${names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0]}`;
  }
  function doing(a: Agent): string {
    if (a.paused || app.live.paused) return "paused";
    if (app.live.approvals.some((x) => x.agent === a.name)) return "waiting for you";
    if (app.live.sessions.some((x) => x.running?.agent === a.name)) return `working ${places(a)}`;
    return a.idle ? `idle ${ago(app.clock - a.last_seen)}` : places(a);
  }
</script>

<h1>Agents</h1>

<RemoteCard bind:this={card} />

{#if app.live.agents.length}
  <section>
    <h2>Connected</h2>
    <div class="list">
      {#each app.live.agents as a (a.sid)}
        {const name = $derived(a.name.replace(/ \(remote\)$/, ""))}
        <div class="agent">
          <span class="avatar" aria-hidden="true">{name.charAt(0).toUpperCase()}</span>
          <div class="grow">
            <div class="cut name" title={a.name}>{name}</div>
            <div class="sub mut"><Icon name={a.remote ? "web" : "pc"} size={14} /><span class="cut">{a.remote ? "Remote" : "This PC"}, {doing(a)}</span></div>
          </div>
          <button class="btn tall" aria-label="{a.paused ? 'Resume' : 'Pause'} {a.name}" onclick={() => app.do(api.pauseAgent(a.sid, !a.paused))}>{a.paused ? "Resume" : "Pause"}</button>
          <button class="btn tall" aria-label="Disconnect {a.name}" onclick={() => app.do(settingsApi.disconnectAgent(a.sid))}>Disconnect</button>
        </div>
      {/each}
    </div>
  </section>
{/if}

<section>
  <h2>Connect an agent</h2>
  <div class="tiles" role="radiogroup" aria-label="Agent">
    {#each kinds as [id, name] (id)}
      <button role="radio" aria-checked={kind === id} onclick={() => (kind = id)}>{name}{#if id === "chatgpt"}<span class="tag">Soon</span>{/if}</button>
    {/each}
  </div>
  <div class="card">
    {#if kind === "chatgpt"}
      <p>ChatGPT needs TermShare to have its own sign-in step, which isn't built yet.</p>
    {:else if kind === "claude" && !live}
      <div class="setting">
        <span class="grow">Claude connects through remote access.</span>
        <button class="btn tall solid" disabled={app.live.remote.state === "starting"} onclick={() => card?.begin()}>{app.live.remote.state === "starting" ? "Starting…" : "Turn on remote access"}</button>
      </div>
    {:else if kind === "claude"}
      <p>In Claude, add a custom connector with this URL, and a request header named <span class="mono pick">Authorization</span> with the value <span class="mono">Bearer</span> and your token.</p>
      <div class="setting">
        <span class="label mut">URL</span>
        <span class="mono pick grow value">{app.live.remote.url}/mcp</span>
        <button class="btn tall" aria-label="Copy the URL" onclick={() => copy("claude-url", api.copyText(`${app.live.remote.url}/mcp`))}><Icon name="copy" />{copied === "claude-url" ? "Copied" : "Copy"}</button>
      </div>
      <div class="setting">
        <span class="label mut">Token</span>
        <span class="mono grow value">••••••••••••</span>
        <button class="btn tall" aria-label="Copy the token" onclick={() => copy("claude-token", settingsApi.copyRemoteToken())}><Icon name="copy" />{copied === "claude-token" ? "Copied" : "Copy"}</button>
        <button class="btn tall" onclick={() => copy("claude-bearer", settingsApi.copyRemoteToken(true))}><Icon name="copy" />{copied === "claude-bearer" ? "Copied" : "Copy with Bearer"}</button>
      </div>
    {:else if !local && !live}
      <p class="no">The local server is not running, so no agent can connect. Change the port below and restart TermShare.</p>
    {:else if setup}
      <p>{setup.help}</p>
      <div class="code">
        <pre class="mono pick grow">{setup.text}</pre>
        <button class="btn tall" onclick={() => copy("setup", settingsApi.copyAgentSetup(kind as AgentKind))}><Icon name="copy" />{copied === "setup" ? "Copied" : "Copy"}</button>
      </div>
      <p class="mut small">{live ? "The copy includes your token. Agents already set up on this PC keep working." : "The copy includes your token."}</p>
    {/if}
  </div>
</section>

<div>
  <details>
    <summary>Defaults<Icon name="down" /></summary>
    <div class="fold">
      <div class="setting">
        <label class="grow" for="view"><b>Show the Agent view</b><span class="mut">Otherwise a session stays a plain terminal.</span></label>
        <select id="view" class="field wide" value={s.agent_view} onchange={(e) => app.set({ agent_view: e.currentTarget.value as AgentView })}>
          <option value="when-working">When an agent is working or needs me</option>
          <option value="when-needed">Only when an agent needs me</option>
          <option value="manual">Only when I open it</option>
        </select>
      </div>
      <div class="setting">
        <label class="grow" for="mine"><b>Profile for new sessions</b><span class="mut">Used when neither the host nor its folder has one.</span></label>
        <select id="mine" class="field narrow" value={s.default_profile} onchange={(e) => app.set({ default_profile: e.currentTarget.value })}>
          {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
        </select>
      </div>
      <div class="setting">
        <label class="grow" for="theirs"><b>Profile for sessions agents open</b><span class="mut">Used for hosts without their own. Private keeps agents out.</span></label>
        <select id="theirs" class="field narrow" value={s.agent_session_profile} onchange={(e) => app.set({ agent_session_profile: e.currentTarget.value })}>
          {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
        </select>
      </div>
    </div>
  </details>

  <details>
    <summary>Token and port<Icon name="down" /></summary>
    <div class="fold">
      <div class="setting">
        <span class="grow">Token on this PC</span>
        <button class="btn tall" aria-label="Copy the token of this PC" onclick={() => copy("token", settingsApi.copyToken())}><Icon name="copy" />{copied === "token" ? "Copied" : "Copy"}</button>
        <button class="btn tall" onclick={() => (replacing = true)}>Replace</button>
      </div>
      <div class="setting">
        <span class="grow">Remote token</span>
        <button class="btn tall" aria-label="Copy the remote token" onclick={() => copy("remote", settingsApi.copyRemoteToken())}><Icon name="copy" />{copied === "remote" ? "Copied" : "Copy"}</button>
        <button class="btn tall" onclick={() => (replacingRemote = true)}>Replace</button>
      </div>
      <div class="setting">
        <label class="grow" for="port">Port on this PC <span class="mut small">(after a restart)</span></label>
        <input id="port" class="field mono port" inputmode="numeric" value={s.port} onchange={(e) => port(e.currentTarget)} />
      </div>
      <div class="setting">
        <label class="grow" for="remote-port">Port for remote access</label>
        <input id="remote-port" class="field mono port" inputmode="numeric" disabled={live || app.live.remote.state === "starting"} value={s.remote.port} onchange={(e) => remotePort(e.currentTarget)} />
      </div>
      <div class="setting">
        <span role="status" class={["grow", test ? (test.ok ? "ok" : "no") : "mut"]}>{test?.text ?? "Check that the server on this PC answers."}</span>
        <button class="btn tall" onclick={check}>Test connection</button>
      </div>
    </div>
  </details>
</div>

{#if replacing}
  <Modal title="Replace the token of this PC?" close={() => (replacing = false)} submit={replace} action="Replace" danger>
    <p>Every agent is disconnected, and what they wait for is refused. You then set each one up again with the new token.</p>
  </Modal>
{/if}
{#if replacingRemote}
  <Modal title="Replace the remote token?" close={() => (replacingRemote = false)} submit={replaceRemote} action="Replace" danger>
    <p>Every remote agent is disconnected, and what they wait for is refused. You then set each one up again.</p>
  </Modal>
{/if}

<style>
  section { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: 15px; }
  .list, .card { border: 1px solid var(--line); border-radius: 14px; background: var(--side); }
  .agent { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; padding: 10px 12px 10px 16px; border-bottom: 1px solid var(--line); }
  .agent:last-child { border-bottom: 0; }
  .agent .grow { flex-basis: 140px; }
  .avatar { width: 36px; height: 36px; flex: none; display: grid; place-items: center; border-radius: 9px; background: var(--agent); color: var(--onagent); font-weight: 600; }
  .name { font-weight: 600; }
  .sub { display: flex; align-items: center; gap: 7px; font-size: 13px; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(96px, 1fr)); gap: 8px; }
  .tiles button { min-height: 44px; display: flex; flex-direction: column; align-items: center; justify-content: center; border-radius: 10px; border: 1px solid var(--line); color: var(--mut); font-weight: 500; white-space: nowrap; }
  .tiles [aria-checked="true"] { border-color: var(--fg); background: var(--raise); color: var(--fg); }
  .tag { font-size: 11px; font-weight: 400; color: var(--mut); }
  .card { display: flex; flex-direction: column; gap: 12px; padding: 18px 20px; }
  .code { display: flex; align-items: flex-start; gap: 12px; padding: 13px; border: 1px solid var(--line); border-radius: 10px; background: var(--term); }
  pre { margin: 0; max-height: 320px; overflow: auto; font-size: 13px; line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
  .code .btn { background: var(--term); }
  .small { font-size: 13px; }
  .label { width: 52px; flex: none; }
  .value { font-size: 13px; overflow-wrap: anywhere; }
  details { border-top: 1px solid var(--line); }
  summary { height: 52px; display: flex; align-items: center; justify-content: space-between; padding: 0 8px; cursor: pointer; font-weight: 600; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  details[open] summary :global(svg) { transform: rotate(180deg); }
  .fold { display: flex; flex-direction: column; gap: 14px; padding: 6px 8px 22px; }
  .port { width: 110px; height: 36px; }
  label b, label span { display: block; }
  label[for="port"] span { display: inline; }
  b { font-weight: 600; }
  .wide { width: 290px; flex: none; }
  .narrow { width: 190px; flex: none; }
  .ok { color: var(--ok); }
  .no { color: var(--no); }
</style>
