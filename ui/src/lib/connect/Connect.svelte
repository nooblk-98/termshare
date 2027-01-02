<script lang="ts">
  // Sits over the terminals: the way to a server, what it asks, and why it failed.
  import { untrack } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { connect } from "./api";
  import Scene from "./Scene.svelte";
  import { covered, saveAfterSignIn, terminalShown } from "./state.svelte";

  const s = $derived(app.route === "sessions" ? app.current : undefined);
  const phase = $derived(s?.connection?.phase);
  const over = $derived(!!s && covered(s));
  /** The drawing reaches its socket before the terminal takes over. */
  let arrived = $state<number | null>(null);
  let seen: number | null = null;

  $effect(() => {
    const id = s?.id ?? null;
    if (over) {
      seen = id;
      arrived = null;
      return;
    }
    if (id === null || seen !== id || phase !== "ready") return;
    seen = null;
    arrived = id;
    const timer = setTimeout(() => {
      arrived = null;
      untrack(() => app.focusTerminal());
    }, 500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    // The terminal has the keys when it is what the user sees.
    if (s && (terminalShown.has(s.id) || s.connection?.unclear)) requestAnimationFrame(() => app.focusTerminal());
  });

  // A password the user asked to keep is saved only once it has worked.
  $effect(() => {
    for (const x of app.live.sessions) {
      const p = x.connection?.phase;
      if (p === "ready") terminalShown.delete(x.id);
      const secret = saveAfterSignIn.get(x.id);
      if (!secret || (p !== "ready" && p !== "failed")) continue;
      saveAfterSignIn.delete(x.id);
      if (p === "ready") void connect.saveSecret(secret.credential, secret.secret).then(() => app.say("Password saved"), () => app.say("The password was not saved. Saving is not ready yet."));
    }
  });
</script>

{#if s?.connection}
  {#if over || arrived === s.id}
    {#key s.id}<Scene {s} c={s.connection} />{/key}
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
