<script lang="ts">
  // The session as a conversation: what agents ran, how each command was decided and
  // what came back. The terminal stays underneath and keeps the keys.
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import type { Tone } from "../bindings/Tone";
  import type { Turn } from "../bindings/Turn";

  let { s }: { s: SessionView } = $props();
  let turns = $state.raw<Turn[] | null>(null);
  const MARK: Record<Tone, string> = { done: "✓", failed: "✕", waiting: "?", info: "" };

  $effect(() => {
    // Read again with every new line in the log and every approval.
    void [app.live.log_seq, app.live.approvals.length];
    const id = s.id;
    void api.sessionLog(id).then((t) => id === s.id && (turns = t), () => {});
  });

  /** Stays at the newest step unless the user scrolled up. */
  function follow(el: HTMLElement) {
    let end = true;
    const down = () => end && (el.scrollTop = el.scrollHeight);
    const scrolled = () => (end = el.scrollHeight - el.scrollTop - el.clientHeight < 40);
    const grown = new ResizeObserver(down);
    grown.observe(el);
    grown.observe(el.firstElementChild!);
    el.addEventListener("scroll", scrolled);
    return () => (grown.disconnect(), el.removeEventListener("scroll", scrolled));
  }
  /** A click that selected nothing gives the keys back to the terminal. */
  const back = () => !String(getSelection()) && app.terminals.get(s.id)?.focus();
  const who = (t: Turn) => t.agent?.split(" ")[0]?.toLowerCase() ?? (t.cmd ? "you" : "");
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (scrolled by keyboard; a click only moves the focus) -->
<div class="agentview" role="log" aria-label="What agents did in {s.name}" tabindex="0" style:font-size="{app.settings.font_size}px" onmouseup={back} {@attach follow}>
  <div class="steps">
    {#each turns ?? [] as t (t.id)}
      <div class="step">
        <span class={["who cut", { agent: t.agent }]} title={t.agent}>{who(t)}</span>
        <div class="pick">
          {#if t.cmd !== null}
            <div class="line">
              <span class="cmd"><span class="mut">$</span> <span class={{ agent: t.agent }}>{t.cmd}</span></span>
              <span class={["mark", t.tone]}>{MARK[t.tone]} {t.mark}</span>
            </div>
          {:else}
            <div class="mut">{t.text} <span class="time">{t.time.slice(0, 5)}</span></div>
          {/if}
          {#if t.output}<pre>{t.output}</pre>{/if}
          {#if t.note}<div class="mut">{t.note}</div>{/if}
        </div>
      </div>
    {:else}
      {#if turns}<p class="mut">Nothing yet. What agents do in this session shows up here.</p>{/if}
    {/each}
    <div class="step"><span class="who">you</span><span class="mut">Start typing to use the terminal.</span></div>
  </div>
</div>

<style>
  .agentview { position: absolute; z-index: 2; inset: 0; overflow: auto; padding: 14px 18px 20px; background: var(--term); font-family: var(--mono); line-height: 1.55; cursor: text; animation: in 180ms var(--ease); }
  .agentview:focus-visible { outline-offset: -2px; }
  .steps { display: flex; flex-direction: column; gap: 12px; }
  .step { display: grid; grid-template-columns: 60px minmax(0, 1fr); column-gap: 16px; }
  .who { text-align: right; color: var(--mut); }
  .agent { color: var(--agent); }
  .line { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 16px; }
  .cmd { flex: 1 1 200px; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .mark { font: 400 13px var(--ui); }
  .done { color: var(--ok); } .failed { color: var(--no); } .waiting { color: var(--ask); } .info { color: var(--mut); }
  pre { margin: 0; max-height: 16em; overflow: auto; font: inherit; color: var(--out); white-space: pre-wrap; overflow-wrap: anywhere; }
  .time { font-size: 12px; }
  @keyframes in { from { opacity: 0; } }
</style>
