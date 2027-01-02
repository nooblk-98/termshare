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
  import Segmented from "../ui/Segmented.svelte";
  import { settingsApi } from "./api";

  const kinds: [AgentKind, string][] = [["claude-code", "Claude Code"], ["codex", "Codex"], ["opencode", "OpenCode"], ["other", "Other"], ["chat", "Any chat"]];

  const s = $derived(app.settings);
  /** The address while the server runs; otherwise its state in words. */
  const url = $derived(app.live.server.startsWith("http://") ? app.live.server : null);
  let kind = $state<AgentKind>("claude-code");
  let setup = $state.raw<AgentSetup | null>(null);
  let copied = $state("");
  let test = $state<{ ok: boolean; text: string } | null>(null);
  let replacing = $state(false);

  $effect(() => {
    void app.live.server;
    const asked = kind;
    setup = null;
    test = null;
    if (url) void app.do(settingsApi.agentSetup(asked)).then((r) => asked === kind && (setup = r ?? null));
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

  function port(input: HTMLInputElement) {
    const n = Number(input.value);
    if (Number.isInteger(n) && n >= 1024 && n <= 65535) return app.set({ port: n });
    input.value = String(s.port);
    app.say("Use a port from 1024 to 65535.");
  }

  function places(a: Agent): string {
    const names = app.live.sessions.filter((x) => a.sessions.includes(x.id)).map((x) => x.name);
    if (!names.length) return "Not in a session";
    return `In ${names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0]}`;
  }
  function doing(a: Agent): string {
    if (a.paused || app.live.paused) return "Paused by you";
    if (app.live.approvals.some((x) => x.agent === a.name)) return "Waiting for you";
    if (app.live.sessions.some((x) => x.running?.agent === a.name)) return "Working";
    return a.idle ? `Idle ${ago(app.clock - a.last_seen)}` : "Connected";
  }
</script>

<h1>Agents</h1>

<section>
  <h2>Connected now</h2>
  {#each app.live.agents as a (a.sid)}
    <div class="agent">
      <span class="avatar" aria-hidden="true">{a.name.charAt(0).toUpperCase()}</span>
      <div class="grow"><div class="cut name" title={a.name}>{a.name}</div><div class="cut mut">{places(a)}</div></div>
      <span class="mut state">{doing(a)}</span>
      <button class="btn tall" aria-label="{a.paused ? 'Resume' : 'Pause'} {a.name}" onclick={() => app.do(api.pauseAgent(a.sid, !a.paused))}>{a.paused ? "Resume" : "Pause"}</button>
      <button class="btn tall danger" aria-label="Disconnect {a.name}" onclick={() => app.do(settingsApi.disconnectAgent(a.sid))}>Disconnect</button>
    </div>
  {:else}
    <p class="mut none">No agent is connected. Set one up below.</p>
  {/each}
</section>

<section class="ruled">
  <div class="head">
    <h2 class="grow">Connect another agent</h2>
    <Segmented label="Agent" value={kind} options={kinds} change={(v) => (kind = v)} />
  </div>
  {#if !url}
    <p class="no">The local server is not running, so no agent can connect. Change the port below and restart TermShare.</p>
  {:else if setup}
    <p class="mut">{setup.help}</p>
    <div class="code">
      <pre class="mono pick grow">{setup.text}</pre>
      <button class="btn tall" onclick={() => copy("setup", settingsApi.copyAgentSetup(kind))}><Icon name="copy" />{copied === "setup" ? "Copied" : "Copy"}</button>
    </div>
    <div class="head">
      <button class="btn tall" onclick={check}>Test connection</button>
      <span role="status" class={["grow", test ? (test.ok ? "ok" : "no") : "mut"]}>{test?.text ?? "The copied text includes your real token."}</span>
    </div>
  {/if}
</section>

<section class="ruled">
  <h2>Local server</h2>
  <div class="grid">
    <span>Status</span>
    <span class={url ? "ok" : "no"}>{url ? "✓ Listening on this PC only" : app.live.server || "Starting…"}</span>
    <span></span>
    <span>Address</span>
    <span class="mono pick url">{url ?? "None"}</span>
    <span>{#if url}<button class="btn tall" aria-label="Copy the address" onclick={() => copy("url", api.copyText(url))}><Icon name="copy" />{copied === "url" ? "Copied" : "Copy"}</button>{/if}</span>
    <span>Secret token</span>
    <span class="mono">••••••••••••••••</span>
    <span class="buttons">
      <button class="btn tall" aria-label="Copy the secret token" onclick={() => copy("token", settingsApi.copyToken())}><Icon name="copy" />{copied === "token" ? "Copied" : "Copy"}</button>
      <button class="btn tall" onclick={() => (replacing = true)}>Replace token</button>
    </span>
    <label for="port">Port</label>
    <input id="port" class="field mono" inputmode="numeric" value={s.port} onchange={(e) => port(e.currentTarget)} />
  </div>
  <p class="mut">Replacing the token disconnects every agent. A new port applies after a restart.</p>
</section>

<section class="ruled">
  <div class="setting">
    <label class="grow" for="view"><b>Show the Agent view</b><span class="mut">Otherwise a session stays a plain terminal.</span></label>
    <select id="view" class="field wide" value={s.agent_view} onchange={(e) => app.set({ agent_view: e.currentTarget.value as AgentView })}>
      <option value="when-working">When an agent is working or needs me</option>
      <option value="when-needed">Only when an agent needs me</option>
      <option value="manual">Only when I open it</option>
    </select>
  </div>
</section>

<section class="ruled">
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
</section>

{#if replacing}
  <Modal title="Replace the secret token?" close={() => (replacing = false)} submit={replace} action="Replace" danger>
    <p>Every agent is disconnected, and what they wait for is refused. You then set each one up again with the new token.</p>
  </Modal>
{/if}

<style>
  section { display: flex; flex-direction: column; gap: 12px; }
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .agent { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .agent:last-child { border-bottom: 0; }
  .avatar { width: 34px; height: 34px; flex: none; display: grid; place-items: center; border-radius: 9px; background: var(--agent); color: var(--onagent); font-weight: 600; }
  .agent .grow { flex-basis: 140px; }
  .name { font-weight: 500; }
  .state { width: 120px; }
  .none { padding: 4px 0; }
  .code { display: flex; align-items: flex-start; gap: 12px; padding: 14px; border: 1px solid var(--line); border-radius: 8px; background: var(--term); }
  pre { margin: 0; max-height: 320px; overflow: auto; font-size: 13px; line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
  .code .btn { background: var(--term); }
  .ok { color: var(--ok); }
  .no { color: var(--no); }
  .grid { display: grid; grid-template-columns: minmax(max-content, 16%) minmax(0, 1fr) auto; gap: 10px 16px; align-items: center; }
  .url { font-size: 13px; overflow-wrap: anywhere; }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  #port { width: 110px; height: 36px; }
  label b, label span { display: block; }
  b { font-weight: 600; }
  .wide { width: 290px; flex: none; }
  .narrow { width: 190px; flex: none; }
</style>
