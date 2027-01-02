<script lang="ts">
  // Sits over a terminal: the way to its server, what it asks, and why it failed.
  import { untrack } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import Scene from "./Scene.svelte";
  import { covered, terminalShown } from "./state.svelte";

  /** `active`: this session has the keys. */
  let { s, active }: { s: SessionView; active: boolean } = $props();
  const phase = $derived(s.connection?.phase);
  const over = $derived(covered(s));
  /** The drawing reaches its socket before the terminal takes over. */
  let arrived = $state(false);
  let seen = false;

  $effect(() => {
    if (over) {
      seen = true;
      arrived = false;
      return;
    }
    if (!seen || phase !== "ready") return;
    seen = false;
    arrived = true;
    const timer = setTimeout(() => {
      arrived = false;
      untrack(() => active && app.focusTerminal());
    }, 500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    // The terminal has the keys when it is what the user sees.
    if (active && (terminalShown.has(s.id) || s.connection?.unclear)) requestAnimationFrame(() => app.focusTerminal());
  });

  // Once signed in, the next failure starts on the progress again.
  $effect(() => {
    if (phase === "ready") terminalShown.delete(s.id);
  });
</script>

{#if s.connection}
  {#if over || arrived}
    <Scene {s} c={s.connection} />
  {:else if terminalShown.has(s.id) ? s.connection.phase === "connecting" || s.connection.phase === "failed" : s.connection.unclear}
    <div class="strip" role="status">
      <span class="grow">{s.connection.unclear ? "SSH is asking something TermShare does not know. Answer it here in the terminal." : "You are looking at the terminal."}</span>
      {#if !s.connection.unclear}<button class="btn small" onclick={() => terminalShown.delete(s.id)}>Show progress</button>{/if}
      {#if s.connection.phase === "failed"}
        <button class="btn small" onclick={() => app.do(api.reconnect(s.id))}>Try again</button>
      {/if}
      <button class="btn small" onclick={() => app.close(s.id)}>Close tab</button>
    </div>
  {/if}
{/if}

<style>
  .strip { position: absolute; right: 16px; bottom: 12px; left: 16px; z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 8px 8px 8px 14px; border: 1px solid var(--line); border-radius: 9px; background: var(--side); }
  .strip .grow { flex-basis: 220px; }
</style>
