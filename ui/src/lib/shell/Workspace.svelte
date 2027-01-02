<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { ago } from "../text";
  import Icon from "../ui/Icon.svelte";
  import ApprovalCard from "./ApprovalCard.svelte";
  import StartScreen from "./StartScreen.svelte";
  import TerminalPane from "./TerminalPane.svelte";

  const s = $derived(app.current);
  const agents = $derived(s ? app.agentsIn(s) : []);
  /** Terminals are made when first looked at, then kept. */
  let opened = $state<number[]>([]);
  $effect(() => {
    if (app.selected !== null && !opened.includes(app.selected)) opened.push(app.selected);
  });
</script>

<main hidden={app.route !== "sessions"}>
  {#if s}
    <div class="bar">
      <h1 class="cut">{s.address ?? "Local shell"}</h1>
      <span class={["grow cut", { no: !s.alive, mut: s.alive }]}>{s.alive ? `up ${ago(app.clock - s.started)}` : "Disconnected"}</span>
      <button class="h icon" aria-label="Search the terminal" title="Search the terminal" aria-pressed={app.searching} onclick={() => (app.searching = !app.searching)}><Icon name="search" /></button>
      {#if agents[0]}
        {const state = $derived(app.agentState(s))}
        <button class={["h chip", { on: app.panelShown }]} title="Show or hide the agent panel" aria-expanded={app.panelShown} onclick={() => app.togglePanel()}>
          <span class={["mark", { working: state === "working" }]}></span><b class="cut">{agents[0].name}{agents.length > 1 ? ` +${agents.length - 1}` : ""}</b><span class={state === "needs you" ? "ask" : "mut"}>{state}</span>
        </button>
      {:else}
        <button class={["btn share", { solid: !s.shared }]} onclick={() => ((app.panelLog = false), app.togglePanel(true))}>{s.shared ? "Manage sharing" : "Share with agent"}</button>
      {/if}
    </div>
  {/if}

  <div class="stage">
    {#each app.live.sessions.filter((x) => opened.includes(x.id)) as x (x.id)}
      <TerminalPane s={x} visible={x.id === app.selected && app.route === "sessions"} />
    {/each}
    {#if !s}<StartScreen />{/if}
  </div>

  {#if s && (!s.alive || app.cards.length)}
    <div class="cards">
      {#if !s.alive}
        <section class="lost" role="status">
          <div class="grow"><b>{s.ssh_args === null ? "The shell ended" : "Connection lost"}</b><p class="mut">{s.ssh_args === null ? "Start it again in this tab, or close it." : "What is on screen stays here. Reconnect to go on in this tab."}</p></div>
          <button class="btn solid tall" onclick={() => (app.do(api.reconnect(s.id)), app.focusTerminal())}>{s.ssh_args === null ? "Start again" : "Reconnect"}</button>
          <button class="btn tall" onclick={() => app.close(s.id)}>Close</button>
        </section>
      {/if}
      {#if app.cards[0]}{#key app.cards[0].id}<ApprovalCard a={app.cards[0]} more={app.cards.length - 1} />{/key}{/if}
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
  .chip { height: 30px; padding: 0 11px; border-radius: 7px; flex: none; display: flex; align-items: center; gap: 8px; }
  .chip.on { background: var(--raise); }
  .chip b { max-width: 180px; font-weight: 500; }
  .mark { width: 8px; height: 8px; border-radius: 2px; background: var(--agent); }
  .working { animation: pulse 1.1s ease-in-out infinite alternate; }
  .stage { position: relative; flex: 1 1 0; min-height: 0; }
  .cards { padding: 0 16px 16px; display: flex; flex-direction: column; gap: 8px; }
  .lost { padding: 12px 14px 12px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; border: 1px solid var(--line); border-radius: 10px; background: var(--side); animation: rise 180ms var(--ease); }
  .lost .grow { flex-basis: 260px; }
  .lost b { font-size: 15px; font-weight: 600; }
  @keyframes pulse { to { opacity: 0.3; } }
  @keyframes rise { from { opacity: 0; transform: translateY(14px); } }
</style>
