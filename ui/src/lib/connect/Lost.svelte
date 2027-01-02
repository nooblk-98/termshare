<script lang="ts">
  // The card under a terminal whose connection broke, froze or ended.
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import { connect } from "./api";
  import Rig from "./Rig.svelte";
  import { LOST } from "./words";

  let { s }: { s: SessionView } = $props();

  const phase = $derived(s.connection?.phase);
  /** Shown for a moment once the connection is back. */
  let back = $state<number | null>(null);
  let was: [number, string | undefined] = [0, undefined];
  $effect(() => {
    const now: [number, string | undefined] = [s.id, phase];
    if (was[0] === now[0] && was[1] === "retrying" && now[1] === "ready") back = s.id;
    was = now;
  });
  $effect(() => {
    if (back === null) return;
    const timer = setTimeout(() => (back = null), 4000);
    return () => clearTimeout(timer);
  });

  const shown = $derived(
    !s.connection ? (s.alive ? null : "shell") : back === s.id ? "up" : phase === "frozen" || phase === "lost" || phase === "down" || phase === "ended" || (phase === "retrying" && !s.connection.question) ? phase : null,
  );
  const name = $derived(s.connection?.host ?? s.name);
  const agent = $derived(app.agentsIn(s)[0]?.name);
  const seconds = $derived(Math.max(0, Math.ceil(((s.connection?.retry_at ?? 0) - app.clock) / 1000)));
  const words = $derived.by((): [string, string] => {
    const c = s.connection;
    const paused = agent ? ` ${agent} waits until you are back.` : "";
    switch (shown) {
      case "shell": return ["The shell ended", "Start it again in this tab, or close it."];
      case "frozen": return [`No response from ${name}`, `The network went quiet. SSH gives it a moment before giving up.${paused}`];
      case "lost": return [`Lost connection to ${name}`, `Try ${c!.attempt} of 3 starts in ${seconds} s. What is on screen stays.${paused}`];
      case "retrying": return [`Reconnecting to ${name}`, `Try ${c!.attempt} of 3.${paused}`];
      case "down": return [`${name} is disconnected`, `Your screen is still here to read and copy. Anything running on the server may have stopped.${paused}`];
      case "ended": return ["Session ended", `The session with ${name} was closed. What is on screen stays here.`];
      case "up": return [`Reconnected to ${name}`, "This is a new shell, so check anything that was running."];
      default: return ["", ""];
    }
  });
  const plug = $derived(shown === "frozen" ? "frozen" : shown === "retrying" ? "trying" : shown === "up" ? "up" : shown === "lost" || shown === "down" ? "lost" : null);

  const again = () => (void app.do(api.reconnect(s.id)), app.focusTerminal());
  const stop = () => void app.do(connect.stopRetrying(s.id));
</script>

{#if shown}
  <section class={["lost", shown]} role="status">
    {#if plug}
      <div class="rig"><Rig at={plug === "trying" ? 0 : plug === "lost" ? -1 : 5} scene={plug === "lost" ? LOST : null} {plug} label="The plug shows the state of the connection" /></div>
    {/if}
    <div class="text">
      <b>{words[0]}</b>
      <p class="mut">{words[1]}</p>
    </div>
    <div class="actions">
      {#if shown === "frozen"}<button class="btn tall" onclick={again}>Reconnect now</button>{/if}
      {#if shown === "lost"}<button class="btn solid tall" onclick={again}>Reconnect now</button>{/if}
      {#if shown === "lost" || shown === "retrying"}<button class="btn tall" onclick={stop}>Stop trying</button>{/if}
      {#if shown === "down" || shown === "ended" || shown === "shell"}
        <button class="btn solid tall" onclick={again}>{shown === "shell" ? "Start again" : "Reconnect"}</button>
        <button class="btn tall" onclick={() => app.close(s.id)}>Close tab</button>
      {/if}
    </div>
  </section>
{/if}

<style>
  .lost { padding: 10px 14px 10px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 10px 18px; border: 1px solid var(--line); border-radius: 10px; background: var(--side); animation: rise 180ms var(--ease); }
  .frozen, .retrying { border-color: var(--ask); }
  .lost.lost { border-color: var(--ask); }
  .down { border-color: var(--no); }
  .rig { width: 110px; aspect-ratio: 492 / 462; flex: none; }
  .text { flex: 1 1 240px; min-width: 0; overflow-wrap: anywhere; }
  b { font-size: 15px; font-weight: 600; }
  p { margin-top: 3px; text-wrap: pretty; }
  .actions { display: flex; gap: 8px; }
  @keyframes rise { from { opacity: 0; transform: translateY(14px); } }
</style>
