<script lang="ts">
  // Offered once a typed password has worked. It waits beside the terminal and takes no keys.
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import { connect } from "./api";

  let { s }: { s: SessionView } = $props();

  const offer = $derived(s.connection?.offer ?? null);
  let busy = $state(false);

  // Ticked on the question: it is saved already, so say so and be done.
  const told = new Set<number>();
  $effect(() => {
    const saved = app.live.sessions.filter((x) => x.connection?.offer?.saved && !told.has(x.id));
    untrack(() => {
      for (const x of saved) {
        told.add(x.id);
        app.say("Password saved");
        void app.do(connect.dismissOffer(x.id));
      }
    });
  });

  async function save() {
    const id = s.id;
    busy = true;
    // Without the vault open nothing is made or saved.
    if (!offer?.vault || (await app.unlockVault())) await app.do(connect.saveOffered(id));
    busy = false;
  }
</script>

{#if offer && !offer.saved}
  <section class="offer" aria-label="Save password">
    <div class="text">
      <b>Save this password for {offer.user}@{offer.host}?</b>
      <p class="mut">It goes into {offer.vault ? "your vault" : app.windows ? "Windows Credential Manager" : "the system store"}.{offer.adds_host ? " The server is added to Hosts too." : ""}</p>
    </div>
    <div class="actions">
      <button class="btn solid tall" disabled={busy} onclick={save}>Save</button>
      <button class="btn tall" onclick={() => app.do(connect.dismissOffer(s.id))}>Not now</button>
    </div>
  </section>
{/if}

<style>
  .offer { padding: 10px 14px 10px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 10px 18px; border: 1px solid var(--line); border-radius: 10px; background: var(--side); }
  .text { flex: 1 1 240px; min-width: 0; overflow-wrap: anywhere; }
  b { font-weight: 600; }
  .actions { display: flex; gap: 8px; }
</style>
