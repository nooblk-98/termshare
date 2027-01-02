<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import { status, waits } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";

  let { s, color, side = false }: { s: SessionView; color: string | null; side?: boolean } = $props();
  const on = $derived(app.shown.includes(s.id) && app.route === "sessions");
  const waiting = $derived(app.waitingIn(s.id));
  const working = $derived(s.running !== null);
  const wait = $derived(waits(s));
  const label = $derived(!s.alive || wait ? status(s).text : s.shared ? "Shared with agents" : "Private");

  function reveal(el: HTMLElement) {
    if (on) el.scrollIntoView({ inline: "nearest", block: "nearest" });
  }
  function menu(e: MouseEvent) {
    e.preventDefault();
    app.menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Rename", run: () => (app.dialog = { kind: "rename", id: s.id, name: s.name }) },
        { label: "Agent access", run: () => (app.show(s.id), (app.panelLog = false), app.togglePanel(true)) },
        ...(s.host === null ? [] : [{ label: "New session on this host", run: () => void app.open(api.openHost(s.host!, s.credential)) }]),
        ...(s.alive ? [] : [{ label: "Reconnect", run: () => void app.do(api.reconnect(s.id)) }]),
        "line",
        { label: "Close session", danger: true, run: () => app.close(s.id) },
      ],
    };
  }
</script>

<div class={["tab", { on, side }]} style:--top={on ? (color ?? "var(--mut)") : "transparent"} role="presentation" oncontextmenu={menu} onauxclick={(e) => e.button === 1 && app.close(s.id)} {@attach reveal}>
  <button class="pick" aria-current={on ? "page" : undefined} title={label} onclick={() => app.show(s.id)}>
    <span class={["dot", { gone: !s.alive, wait, agent: s.shared && s.alive, working }]}></span><span class="cut name">{s.name}</span>
    {#if !s.alive}<span class="state no">offline</span>
    {:else if s.connection?.question && !on}<span class="badge">asks you</span>
    {:else if waiting}<span class="badge">{waiting} waiting</span>
    {:else if working}<span class="state mut">running</span>{/if}
  </button>
  <button class="h icon x" aria-label="Close {s.name}" onclick={() => app.close(s.id)}><Icon name="close" size={8} /></button>
</div>

<style>
  .tab { flex: none; height: 36px; display: flex; align-items: center; border-radius: 8px 8px 0 0; color: var(--mut); box-shadow: inset 0 2px 0 var(--top); transition: background 90ms, color 90ms; }
  .tab:hover { color: var(--fg); background: color-mix(in srgb, var(--raise) 50%, transparent); }
  .tab.on { background: var(--term); color: var(--fg); }
  .pick { height: 36px; padding: 0 4px 0 12px; display: flex; align-items: center; gap: 8px; white-space: nowrap; cursor: pointer; }
  .name { max-width: 190px; }
  .dot { width: 8px; height: 8px; flex: none; border-radius: 50%; background: var(--ok); }
  .dot.agent { border-radius: 2px; background: var(--agent); }
  .dot.working { animation: pulse 1.2s ease-in-out infinite alternate; }
  .dot.gone { background: var(--no); }
  .dot.wait { background: var(--mut); animation: pulse 1.2s ease-in-out infinite alternate; }
  .state { font-size: 12px; }
  .no { color: var(--no); }
  .badge { padding: 1px 6px; border-radius: 4px; background: var(--ask); color: var(--onask); font-size: 11px; font-weight: 600; }
  .x { width: 22px; height: 22px; margin-right: 6px; border-radius: 4px; }
  /* In the column beside the terminal the mark is on the left edge. */
  .side { border-radius: 6px; box-shadow: inset 2px 0 0 var(--top); }
  .side.on { background: var(--raise); }
  .side .pick { flex: 1 1 0; min-width: 0; }
  .side .name { max-width: none; }
  @keyframes pulse { to { opacity: 0.35; } }
</style>
