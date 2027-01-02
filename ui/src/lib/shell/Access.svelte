<script lang="ts">
  // Who can see this session and what they may do here.
  import { untrack } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Agent } from "../bindings/Agent";
  import type { ProfileView } from "../bindings/ProfileView";
  import type { SessionView } from "../bindings/SessionView";
  import { profilesApi } from "../profiles/api";
  import { clock } from "../text";
  import Icon from "../ui/Icon.svelte";
  import { status, times } from "./access";

  // Made anew for every session, so the choices below never carry over.
  let { s }: { s: SessionView } = $props();

  const agents = $derived(app.agentsIn(s));
  const now = $derived(status(s.shared, agents, app.live.paused));
  const left = $derived(s.access_until === null ? null : Math.max(0, Math.ceil((s.access_until - app.clock) / 60_000)));

  // Before sharing, these are only choices. Unrestricted is never offered on the way in.
  const usual = $derived.by(() => {
    const host = app.settings.library.hosts.find((h) => h.id === s.host);
    return host ? host.share_minutes : 60;
  });
  let wanted = $state(untrack(() => (s.host === null ? "" : (app.config.host_profiles[s.host]?.value ?? ""))));
  let minutes = $state<number | null>(untrack(() => usual));
  let earlier = $state(false);

  const offered = $derived(app.config.profiles.filter((p) => p.name !== "Private" && (s.shared || p.name !== "Unrestricted")));
  const level = $derived.by(() => {
    const name = s.shared ? s.profile : wanted;
    return app.config.profiles.find((p) => p.name === name && (s.shared || offered.includes(p))) ?? offered.find((p) => p.name === "Read-only") ?? offered[0];
  });
  const groups = $derived([["Built in", offered.filter((p) => p.built_in)], ["Yours", offered.filter((p) => !p.built_in)]] as const);
  const short = (p: ProfileView) => p.description || `Runs without asking: ${p.summary[0]}`;

  let open = $state(false);
  let risky = $state(false);
  function pick(name: string) {
    open = false;
    risky = name === "Unrestricted" && level?.name !== name;
    if (risky) return;
    if (s.shared) void app.do(api.setProfile(s.id, name));
    else wanted = name;
  }
  function unlock() {
    risky = false;
    void app.do(api.setProfile(s.id, "Unrestricted"));
  }

  function end(m: number | null) {
    if (s.shared) void app.do(api.setAccess(s.id, m));
    else minutes = m;
  }
  const share = () => level && app.do(profilesApi.share(s.id, level.name, minutes, earlier));
  async function stop() {
    await app.do(api.setProfile(s.id, "Private"));
    app.say("Agents can no longer see this session");
  }

  let again = $state(false);
  let copied = $state(false);
  async function copy() {
    const text = `Join my termshare terminal session with join code ${s.code} (call the join_session tool with code "${s.code}", then use the returned session id).`;
    await app.do(api.copyText(text));
    copied = true;
    setTimeout(() => (copied = false), 2400);
  }

  const held = (a: Agent) => a.paused || app.live.paused;
  function doing(a: Agent): string {
    if (held(a)) return "Paused by you";
    if (app.live.approvals.some((x) => x.session === s.id && x.agent === a.name)) return "Waiting for your approval";
    if (s.running?.agent === a.name) return "Running a command";
    return a.idle ? "Idle" : "Connected";
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape" && (open || risky)) {
      e.preventDefault();
      open = risky = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (Escape closes the list) -->
<div class="scroll" onkeydown={keys}>
  <div class="status">
    <span class={["dot", now.dot]} aria-hidden="true"></span>
    <div role="status"><h2>{now.title}</h2><p class="mut">{now.sub}</p></div>
  </div>

  {#if s.shared && (!agents.length || again)}
    <section class="open">
      <div class="card invite">
        <div class="row">
          <span class="code grow mono pick" aria-label="Join code"><span>{s.code.slice(0, 3)}</span><span>{s.code.slice(3)}</span></span>
          <button class="btn solid" onclick={copy}><Icon name={copied ? "check" : "copy"} size={15} />{copied ? "Copied" : "Copy invite"}</button>
        </div>
        <p class="note">{copied ? "Now paste it into your agent’s chat." : "Copies the code with instructions, ready to paste into Claude Code, Codex or another agent."}</p>
      </div>
    </section>
  {/if}

  {#if s.shared && (agents.length || s.running)}
    <section class="open">
      {#if s.running}
        <div class="row running"><span class="grow cut mono">{s.running.cmd.split("\n")[0]}</span><span class="note">{clock(app.clock - s.running.since)}</span><button class="btn small danger" title="Press Ctrl+C in this session" onclick={() => app.do(api.stopAgent(s.id))}>Stop</button></div>
      {/if}
      {#each agents as a (a.sid)}
        <div class="card row agent">
          <span class={["tile", { held: held(a) }]} aria-hidden="true">{a.name.charAt(0).toUpperCase()}</span>
          <div class="grow"><div class="cut name">{a.name}</div><div class="note cut">{doing(a)}</div></div>
          <button class="btn" title={app.live.paused ? "Let all agents work again" : undefined} onclick={() => app.do(app.live.paused ? api.setPaused(false) : api.pauseAgent(a.sid, !a.paused))}>{held(a) ? "Resume" : "Pause"}</button>
          <button class="h icon remove" aria-label="Disconnect {a.name}" title="Disconnect {a.name} from TermShare" onclick={() => app.do(api.disconnectAgent(a.sid))}><Icon name="close" size={11} /></button>
        </div>
      {/each}
      {#if agents.length && !again}<button class="link more mut" onclick={() => (again = true)}>Invite another agent</button>{/if}
    </section>
  {/if}

  <section>
    <h3 id="level">{s.shared ? "What agents can do" : "When you share, agents can"}</h3>
    {#if level}
      <button class="pick-level" aria-haspopup="listbox" aria-expanded={open} aria-labelledby="level level-now" onclick={() => ((open = !open), (risky = false))}>
        <span class="grow" id="level-now"><b>{level.name}</b><span class="note">{short(level)}</span></span>
        <span class={["turn mut", { open }]}><Icon name="down" /></span>
      </button>
    {/if}
    {#if level?.name === "Unrestricted" && app.live.remote.state === "on" && !app.settings.remote.unattended}
      <p class="note">{"Remote agents still ask. You can change this in Settings, Agents."}</p>
    {/if}
    {#if open}
      <div class="list" role="listbox" aria-labelledby="level">
        {#each groups as [name, items] (name)}
          {#if items.length}
            <div role="group" aria-label={name}>
              <div class="note group">{name}</div>
              {#each items as p (p.name)}
                <button class="h option" role="option" aria-selected={p.name === level?.name} onclick={() => pick(p.name)}>
                  <span class="grow"><b>{p.name}</b><span class="note">{short(p)}</span></span>
                  {#if p.name === level?.name}<Icon name="check" size={14} />{/if}
                </button>
              {/each}
            </div>
          {/if}
        {/each}
      </div>
    {/if}
    {#if risky}
      <div class="risk" role="alert">
        <p>With Unrestricted, an agent can run anything on {s.name} without asking, including deleting files.</p>
        <div class="row"><button class="btn" onclick={() => (risky = false)}>Keep {level?.name}</button><button class="btn" onclick={unlock}>Use Unrestricted</button></div>
      </div>
    {/if}
    {#if !open && level}
      <dl>
        <div><dt class="done">Allow</dt><dd>{level.summary[0]}</dd></div>
        <div><dt class="waiting">Prompt</dt><dd>{level.summary[1]}</dd></div>
        <div><dt class="failed">Not allowed</dt><dd>{level.summary[2]}</dd></div>
      </dl>
      <button class="link more mut" onclick={() => (app.route = "profiles")}>{level.built_in ? "Edit command rules" : `Edit ${level.name} rules`}</button>
    {/if}
  </section>

  <section>
    <h3 id="ends">End access after</h3>
    <div class="ends" role="group" aria-labelledby="ends">
      {#each times(usual) as [m, name] (name)}
        <!-- A shared session only shows the time left, so no choice reads as the current one, except none. -->
        <button aria-pressed={s.shared ? m === null && left === null : m === minutes} onclick={() => end(m)}>{name}</button>
      {/each}
    </div>
    {#if s.shared && left !== null}
      <div class="row between mut"><span>Ends in {left} min</span><button class="link" onclick={() => end(left + 30)}>Add 30 min</button></div>
    {/if}
    {#if !s.shared}
      <label class="check"><input type="checkbox" bind:checked={earlier} /><span>Let agents see what is already on screen</span></label>
    {/if}
  </section>
</div>

<footer>
  {#if s.shared}
    <button class="btn wide danger" onclick={stop}>Stop sharing</button>
  {:else}
    <button class="btn wide solid" disabled={!level || !s.alive} onclick={share}>Share with an agent</button>
  {/if}
</footer>

<style>
  .scroll { flex: 1 1 0; min-height: 0; overflow: auto; }
  .status { display: flex; gap: 12px; padding: 20px 16px 22px; }
  .status h2 { font-size: 17px; line-height: 1.35; overflow-wrap: anywhere; }
  .dot { width: 9px; height: 9px; margin-top: 7px; flex: none; border-radius: 50%; border: 2px solid var(--mut); }
  .dot.waiting { border-color: var(--agent); }
  .dot.here { border-color: var(--agent); background: var(--agent); }
  .dot.paused { border-color: var(--ask); }
  p { text-wrap: pretty; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; }
  section { display: flex; flex-direction: column; gap: 10px; padding: 20px 16px; border-top: 1px solid var(--line); }
  section.open { padding-top: 0; border-top: 0; padding-bottom: 20px; }
  .card { border-radius: 12px; border: 1px solid var(--line); background: var(--bg); }
  .invite { padding: 14px; display: flex; flex-direction: column; gap: 10px; }
  .invite .row { gap: 10px; }
  .code { display: flex; gap: 0.4em; font-size: 22px; font-weight: 500; letter-spacing: 2px; }
  .agent { gap: 10px; padding: 12px 8px 12px 12px; }
  .tile { width: 34px; height: 34px; flex: none; border-radius: 9px; display: grid; place-items: center; background: var(--agent); color: var(--onagent); font-weight: 600; }
  .tile.held { background: var(--raise); color: var(--mut); }
  .name { font-weight: 600; }
  .remove { width: 28px; height: 28px; margin-left: -4px; }
  .running { gap: 8px; padding: 6px 6px 6px 12px; border-radius: 8px; background: var(--term); }
  .running .mono { font-size: 12px; color: var(--agent); }
  .more { align-self: flex-start; font-size: 13px; font-weight: 400; }
  .pick-level, .option { display: flex; align-items: center; gap: 12px; width: 100%; }
  .pick-level { padding: 10px 14px; border-radius: 10px; border: 1px solid var(--line); background: var(--bg); }
  .pick-level[aria-expanded="true"] { border-color: var(--mut); }
  b { display: block; font-weight: 600; }
  .note { display: block; }
  .turn { display: grid; transition: transform 120ms var(--ease); }
  .turn.open { transform: rotate(180deg); }
  .list { padding: 6px; border-radius: 12px; border: 1px solid var(--line); background: var(--bg); }
  .group { padding: 7px 10px 5px; }
  .option { min-height: 46px; padding: 6px 10px; border-radius: 8px; }
  .option b { font-weight: 500; }
  .option[aria-selected="true"] { background: var(--raise); }
  .risk { padding: 14px; border-radius: 10px; border: 1px solid var(--ask); display: flex; flex-direction: column; gap: 12px; }
  .risk .row { gap: 8px; flex-wrap: wrap; }
  .risk .btn:last-child { color: var(--ask); }
  dl { display: flex; flex-direction: column; gap: 9px; margin-top: 6px; }
  dl div { display: grid; grid-template-columns: 88px minmax(0, 1fr); gap: 10px; }
  dt { font-weight: 500; }
  .done { color: var(--ok); } .waiting { color: var(--ask); } .failed { color: var(--no); }
  .ends { display: flex; gap: 3px; padding: 3px; border-radius: 10px; border: 1px solid var(--line); background: var(--bg); }
  .ends button { flex: 1; height: 32px; border-radius: 7px; text-align: center; font-weight: 500; color: var(--mut); white-space: nowrap; }
  .ends button:hover { color: var(--fg); }
  .ends [aria-pressed="true"] { background: var(--raise); color: var(--fg); }
  .between { justify-content: space-between; gap: 8px; }
  .between .link { color: var(--fg); }
  .check { display: flex; gap: 9px; cursor: pointer; }
  .check input { width: 15px; height: 15px; margin: 3px 0 0; flex: none; accent-color: var(--agent); }
  footer { flex: none; padding: 14px 16px 16px; border-top: 1px solid var(--line); }
  .wide { width: 100%; height: 38px; }
</style>
