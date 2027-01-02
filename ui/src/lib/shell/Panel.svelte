<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Agent } from "../bindings/Agent";
  import type { SessionView } from "../bindings/SessionView";
  import type { Turn } from "../bindings/Turn";
  import { clock } from "../text";
  import Icon from "../ui/Icon.svelte";

  let { s }: { s: SessionView } = $props();
  const profile = $derived(app.config.profiles.find((p) => p.name === s.profile));
  const agents = $derived(app.agentsIn(s));
  const left = $derived(s.access_until === null ? null : Math.max(0, Math.ceil((s.access_until - app.clock) / 60_000)));
  let copied = $state(false);
  let log = $state.raw<Turn[]>([]);

  $effect(() => {
    // Read again with every new line in the log and every approval.
    void [app.live.log_seq, app.live.approvals.length];
    const id = s.id;
    if (app.panelLog) void api.sessionLog(id).then((turns) => id === s.id && (log = turns.reverse()));
  });

  function copyCode() {
    const text = `Join my termshare terminal session with join code ${s.code} (call the join_session tool with code "${s.code}", then use the returned session id).`;
    void app.do(api.copyText(text));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
  function doing(a: Agent): string {
    if (a.paused || app.live.paused) return "Paused by you";
    if (app.live.approvals.some((x) => x.session === s.id && x.agent === a.name)) return "Waiting for your approval";
    if (s.running?.agent === a.name) return "Running a command";
    return a.idle ? "Idle" : "Connected";
  }
  async function end() {
    await app.do(api.setProfile(s.id, "Private"));
    app.say("Agents can no longer see this session");
  }
</script>

<aside aria-label="Session" class={{ left: app.settings.panel_side === "left" }}>
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={!app.panelLog} onclick={() => (app.panelLog = false)}>Access</button>
    <button role="tab" aria-selected={app.panelLog} onclick={() => (app.panelLog = true)}>Session log</button>
  </div>

  {#if app.panelLog}
    <div class="log">
      {#each log as t (t.id)}
        <div class="entry">
          <span class="mono pick">{t.cmd ?? (t.agent ? `${t.agent} ${t.text}` : t.text)}</span>
          <span class="row between"><span class={t.tone}>{t.mark}</span><span class="mut">{t.time.slice(0, 5)}</span></span>
        </div>
      {:else}
        <p class="mut">Nothing yet. What agents do in this session shows up here.</p>
      {/each}
      <button class="link full" onclick={() => (app.route = "activity")}>Open full activity</button>
    </div>
  {:else}
    <div class="body">
      <section>
        <label for="profile">What agents can do here</label>
        <select id="profile" value={s.profile} onchange={(e) => app.do(api.setProfile(s.id, e.currentTarget.value))}>
          {#each app.config.profiles as p}<option>{p.name}</option>{/each}
        </select>
        {#if profile}
          <p class="mut">{profile.description}</p>
          <dl>
            <div><dt class="done"><Icon name="check" size={13} />Allow</dt><dd>{profile.summary[0]}</dd></div>
            <div><dt class="waiting"><b>?</b>Prompt</dt><dd>{profile.summary[1]}</dd></div>
            <div><dt class="failed"><Icon name="close" size={8} />Not allowed</dt><dd>{profile.summary[2]}</dd></div>
          </dl>
        {/if}
        <button class="link" onclick={() => (app.route = "profiles")}>Edit command rules</button>
      </section>

      {#if s.shared}
        <section class="ruled">
          <h2>Temporary access</h2>
          <div class="row code"><span class="grow mono pick">{s.code}</span><button class="btn" title="Copy a message that lets an agent join" onclick={copyCode}><Icon name={copied ? "check" : "copy"} size={15} />{copied ? "Copied" : "Copy"}</button></div>
          <div class="row between mut">
            <span>{left === null ? "Works until you end access" : `Code stops working in ${left} min`}</span>
            <button class="link" onclick={() => app.do(api.setAccess(s.id, (left ?? 0) + 30))}>{left === null ? "End in 30 min" : "Add 30 min"}</button>
          </div>
        </section>

        <section class="ruled">
          <h2>Connected agents</h2>
          {#if s.running}
            <div class="row running"><span class="grow cut mono">{s.running.cmd.split("\n")[0]}</span><span class="note">{clock(app.clock - s.running.since)}</span><button class="btn small danger" title="Press Ctrl+C in this session" onclick={() => app.do(api.stopAgent(s.id))}>Stop</button></div>
          {/if}
          {#each agents as a (a.sid)}
            <div class="row agent">
              <span class="tile" aria-hidden="true">{a.name.charAt(0).toUpperCase()}</span>
              <div class="grow"><div class="cut name">{a.name}</div><div class="note">{doing(a)}</div></div>
              <button class="btn small" title={app.live.paused ? "Let all agents work again" : undefined} onclick={() => app.do(app.live.paused ? api.setPaused(false) : api.pauseAgent(a.sid, !a.paused))}>{a.paused || app.live.paused ? "Resume" : "Pause"}</button>
            </div>
          {:else}
            <p class="mut">None yet. Copy the code above and give it to your agent.</p>
          {/each}
          <button class="btn danger" onclick={end}>End agent access</button>
        </section>
      {/if}
    </div>
  {/if}
</aside>

<style>
  aside { width: 320px; flex: none; display: flex; flex-direction: column; background: var(--side); border-left: 1px solid var(--line); overflow: auto; }
  aside.left { order: -1; border-left: 0; border-right: 1px solid var(--line); }
  .tabs { position: sticky; top: 0; z-index: 1; display: flex; gap: 20px; padding: 0 16px; height: 44px; flex: none; background: var(--side); border-bottom: 1px solid var(--line); }
  .tabs button { font-weight: 500; color: var(--mut); }
  .tabs button:hover { color: var(--fg); }
  .tabs [aria-selected="true"] { color: var(--fg); box-shadow: inset 0 -2px 0 var(--fg); }
  .body { padding: 16px; display: flex; flex-direction: column; gap: 26px; }
  section { display: flex; flex-direction: column; gap: 12px; }
  section.ruled { gap: 10px; padding-top: 20px; border-top: 1px solid var(--line); }
  section > .link, .full { align-self: flex-start; }
  label { font-weight: 600; }
  select { height: 36px; padding: 0 8px; border-radius: 6px; border: 1px solid var(--line); background: var(--bg); font-weight: 500; }
  p { text-wrap: pretty; }
  dl { display: flex; flex-direction: column; gap: 6px; }
  dl div { display: flex; gap: 8px; }
  dt { width: 104px; height: 20px; flex: none; display: flex; align-items: center; white-space: nowrap; }
  dt > :global(:first-child) { width: 13px; margin-right: 5px; text-align: center; font-weight: 500; }
  .done { color: var(--ok); } .waiting { color: var(--ask); } .failed { color: var(--no); } .info { color: var(--mut); }
  .between { justify-content: space-between; }
  .between .link { color: var(--fg); }
  .code { gap: 12px; }
  .code .mono { font-size: 22px; font-weight: 500; letter-spacing: 2px; }
  .code .btn { height: 30px; padding: 0 12px; }
  .running { gap: 8px; padding: 6px 6px 6px 12px; border-radius: 6px; background: var(--term); }
  .running .mono { font-size: 12px; color: var(--agent); }
  .agent { gap: 10px; }
  .name { font-weight: 500; }
  .tile { width: 30px; height: 30px; flex: none; border-radius: 8px; display: grid; place-items: center; background: var(--agent); color: var(--onagent); font-weight: 600; }
  .log { padding: 8px 16px 16px; display: flex; flex-direction: column; }
  .log > p { padding: 8px 0; }
  .entry { padding: 10px 0; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 3px; font-size: 12px; }
  .entry .mono { overflow-wrap: anywhere; }
  .full { margin-top: 14px; }
</style>
