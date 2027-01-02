<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import { status, waits } from "../connect/state.svelte";
  import { KINDS } from "../hosts/newHost";
  import type { IconName } from "../icons";
  import { groupColor } from "../theme";
  import Icon from "../ui/Icon.svelte";

  let { s, color, side = false }: { s: SessionView; color: string | null; side?: boolean } = $props();
  const on = $derived(app.shown.includes(s.id) && app.route === "sessions");
  const waiting = $derived(app.waitingIn(s.id));
  const working = $derived(s.running !== null);
  const wait = $derived(waits(s));
  const label = $derived(!s.alive || wait ? status(s).text : s.shared ? "Shared with agents" : "Private");

  /** What is open: the kind of saved host, a shell on this PC, or an address that is not saved. */
  const host = $derived(s.host === null ? undefined : app.settings.library.hosts.find((h) => h.id === s.host));
  const what = $derived<[IconName, string]>(host ? [host.kind, KINDS.find(([k]) => k === host.kind)![1]] : s.ssh_args ? ["web", "SSH connection"] : ["terminal", "Local shell"]);
  /** Which part of the split view this is, or -1. */
  const part = $derived(app.split.indexOf(s.id));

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

<div class={["tab", { on, side, split: part >= 0 }]} style:--top={on ? (color ?? "var(--mut)") : "transparent"} role="presentation" oncontextmenu={menu} onauxclick={(e) => e.button === 1 && app.close(s.id)} {@attach reveal}>
  <button class="pick" aria-current={on ? "page" : undefined} title="{what[1]}, {label}{part >= 0 ? `, part ${part + 1} of the split view` : ''}" onclick={() => app.show(s.id)}>
    <span class="what" role="img" aria-label={what[1]} style:color={host && host.color !== null ? groupColor(host.color, app.tokens.dark) : undefined}><Icon name={what[0]} size={15} /><span class={["dot", { gone: !s.alive, wait, agent: s.shared && s.alive, working }]}></span></span><span class="cut name">{s.name}</span>
    {#if part >= 0}<span class="parts" role="img" aria-label="Part {part + 1} of the split view">{#each app.split as id (id)}<i class={{ me: id === s.id }}></i>{/each}</span>{/if}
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
  .what { position: relative; flex: none; }
  .dot { position: absolute; right: -3px; bottom: -2px; width: 7px; height: 7px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 1.5px var(--bg); }
  /* The sessions side by side are framed, and each shows which part it is. */
  .tab.split { background: color-mix(in srgb, var(--fg) 7%, transparent); outline: 1px dashed var(--mut); outline-offset: -3px; }
  .tab.split.on { background: var(--term); }
  .parts { display: flex; gap: 1px; padding: 1px; border: 1px solid var(--mut); border-radius: 3px; }
  .parts i { width: 4px; height: 8px; border-radius: 1px; }
  .parts .me { background: var(--fg); }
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
