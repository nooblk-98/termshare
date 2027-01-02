<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import type { Turn } from "../bindings/Turn";
  import Access from "./Access.svelte";

  let { s }: { s: SessionView } = $props();
  let log = $state.raw<Turn[]>([]);

  $effect(() => {
    // Read again with every new line in the log and every approval.
    void [app.live.log_seq, app.live.approvals.length];
    const id = s.id;
    if (app.panelLog) void api.sessionLog(id).then((turns) => id === s.id && (log = turns.reverse()));
  });
</script>

<aside aria-label="Agents in this session" class={{ left: app.settings.panel_side === "left" }}>
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={!app.panelLog} onclick={() => (app.panelLog = false)}>Access</button>
    <button role="tab" aria-selected={app.panelLog} onclick={() => (app.panelLog = true)}>Session log</button>
  </div>

  {#if app.panelLog}
    <div class="log">
      {#each log as t (t.id)}
        <div class="entry">
          <div class="row by"><span class={["grow cut", { agent: t.agent }]}>{t.agent ?? "You"}</span><span class="mut">{t.time.slice(0, 5)}</span></div>
          <div class="mono pick">{t.cmd ?? t.text}</div>
          {#if t.mark || t.note}<div class={t.tone}>{[t.mark, t.note].filter(Boolean).join(" · ")}</div>{/if}
        </div>
      {:else}
        <p class="mut">Nothing yet. What agents do in this session shows up here.</p>
      {/each}
      <button class="link full" onclick={() => (app.route = "activity")}>Open full activity</button>
    </div>
  {:else}
    {#key s.id}<Access {s} />{/key}
  {/if}
</aside>

<style>
  aside { width: 340px; flex: none; display: flex; flex-direction: column; min-height: 0; background: var(--side); border-left: 1px solid var(--line); }
  aside.left { order: -1; border-left: 0; border-right: 1px solid var(--line); }
  .tabs { display: flex; gap: 22px; padding: 0 16px; height: 46px; flex: none; border-bottom: 1px solid var(--line); }
  .tabs button { font-weight: 500; color: var(--mut); }
  .tabs button:hover { color: var(--fg); }
  .tabs [aria-selected="true"] { color: var(--fg); box-shadow: inset 0 -2px 0 var(--fg); }
  .log { flex: 1 1 0; min-height: 0; overflow: auto; padding: 4px 16px 16px; }
  .log > p { padding: 12px 0; }
  .entry { padding: 12px 0; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 3px; font-size: 13px; }
  .by { gap: 10px; }
  .agent { color: var(--agent); }
  .entry .mono { overflow-wrap: anywhere; }
  .done { color: var(--ok); } .waiting { color: var(--ask); } .failed { color: var(--no); } .info { color: var(--mut); }
  .full { margin-top: 14px; }
</style>
