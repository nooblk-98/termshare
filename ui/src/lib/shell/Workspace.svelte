<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { ago } from "../text";
  import Icon from "../ui/Icon.svelte";
  import SessionPart from "./SessionPart.svelte";
  import StartScreen from "./StartScreen.svelte";
  import ViewSwitch from "./ViewSwitch.svelte";
  import { setView, toggleSplit, viewOf, views } from "./views.svelte";

  const s = $derived(app.current);
  const agents = $derived(s ? app.agentsIn(s) : []);
  const split = $derived(app.shown.length > 1);
  let width = $state(0);
  /** Terminals are made when first looked at, then kept. */
  let opened = $state<number[]>([]);
  $effect(() => {
    for (const id of app.shown) if (!opened.includes(id)) opened.push(id);
  });
  // A choice of view ends when the last agent leaves the session.
  $effect(() => {
    for (const x of app.live.sessions) if (views.picked[x.id] && !app.agentsIn(x).length) delete views.picked[x.id];
  });

  app.extra.split = () => {
    if (app.route !== "sessions" || !s) return false;
    void toggleSplit();
    return true;
  };
  app.extra.view = () => {
    if (app.route !== "sessions" || !s || !agents.length) return false;
    setView(s, viewOf(s) === "agent" ? "terminal" : "agent");
    return true;
  };
</script>

<main hidden={app.route !== "sessions"}>
  {#if s && !split}
    <div class="bar">
      <h1 class="cut">{s.address ?? "Local shell"}</h1>
      <span class={["grow cut", { no: !s.alive, mut: s.alive }]}>{s.alive ? `up ${ago(app.clock - s.started)}` : "Disconnected"}</span>
      <button class="h icon" aria-label="Search the terminal" title="Search the terminal" aria-pressed={app.searching} onclick={() => (app.searching = !app.searching)}><Icon name="search" /></button>
      <button class="h icon" aria-label="Split view" title="Split view" onclick={toggleSplit}><Icon name="split" size={15} /></button>
      {#if agents[0]}
        {const state = $derived(app.agentState(s))}
        <ViewSwitch {s} />
        <button class={["h chip", { on: app.panelShown }]} title="Show or hide the agent panel" aria-expanded={app.panelShown} onclick={() => app.togglePanel()}>
          <span class={["mark", { working: state === "working" }]}></span><b class="cut">{agents[0].name}{agents.length > 1 ? ` +${agents.length - 1}` : ""}</b><span class={state === "needs you" ? "ask" : "mut"}>{state}</span>
        </button>
      {:else}
        <button class={["btn share", { solid: !s.shared }]} onclick={() => (s.shared ? ((app.panelLog = false), app.togglePanel(true)) : app.openShare(s.id))}>{s.shared ? "Manage sharing" : "Share with agent"}</button>
      {/if}
    </div>
  {/if}

  <div class="stage" bind:clientWidth={width}>
    {#each app.live.sessions.filter((x) => opened.includes(x.id)) as x (x.id)}
      <SessionPart s={x} {width} />
    {/each}
    {#if !s}<StartScreen />{/if}
  </div>

  {#if s && !s.alive && !split}
    <div class="cards">
      <section class="lost" role="status">
        <div class="grow"><b>{s.ssh_args === null ? "The shell ended" : "Connection lost"}</b><p class="mut">{s.ssh_args === null ? "Start it again in this tab, or close it." : "What is on screen stays here. Reconnect to go on in this tab."}</p></div>
        <button class="btn solid tall" onclick={() => (app.do(api.reconnect(s.id)), app.focusTerminal())}>{s.ssh_args === null ? "Start again" : "Reconnect"}</button>
        <button class="btn tall" onclick={() => app.close(s.id)}>Close</button>
      </section>
    </div>
  {/if}
</main>

<style>
  main { flex: 1 1 0; min-width: 0; display: flex; flex-direction: column; background: var(--term); }
  main[hidden] { display: none; }
  .bar { height: 44px; flex: none; display: flex; align-items: center; gap: 12px; padding: 0 12px 0 16px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  h1 { font: 500 13px var(--mono); max-width: 45%; }
  .no { color: var(--no); }
  .ask { color: var(--ask); }
  .icon { width: 30px; height: 30px; }
  .share { height: 30px; padding: 0 11px; border-radius: 7px; }
  .chip { height: 30px; padding: 0 11px; border-radius: 7px; min-width: 0; display: flex; align-items: center; gap: 8px; }
  .chip.on { background: var(--raise); }
  .chip b { max-width: 180px; font-weight: 500; }
  .mark { width: 8px; height: 8px; flex: none; border-radius: 2px; background: var(--agent); }
  .working { animation: pulse 1.1s ease-in-out infinite alternate; }
  .stage { position: relative; flex: 1 1 0; min-height: 0; display: flex; }
  .cards { padding: 0 16px 16px; display: flex; flex-direction: column; gap: 8px; }
  .lost { padding: 12px 14px 12px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; border: 1px solid var(--line); border-radius: 10px; background: var(--side); animation: rise 180ms var(--ease); }
  .lost .grow { flex-basis: 260px; }
  .lost b { font-size: 15px; font-weight: 600; }
  @keyframes pulse { to { opacity: 0.3; } }
  @keyframes rise { from { opacity: 0; transform: translateY(14px); } }
</style>
