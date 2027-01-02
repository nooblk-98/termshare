<script lang="ts">
  // Approvals the user cannot see from here: say so, and offer the way there.
  import { app } from "../app.svelte";
  import ApprovalCard from "./ApprovalCard.svelte";

  const first = $derived(app.hidden[0]);
  const place = $derived(app.live.sessions.find((s) => s.id === first?.session));
</script>

{#if first && !place}
  <!-- Without a session to go to, the card itself is shown over any screen. -->
  <div class="float">{#key first.id}<ApprovalCard a={first} />{/key}</div>
{:else if first && place}
  <div class="popup" role="status">
    <span class="cut">{app.hidden.length === 1 ? `${first.agent} is waiting on ${place.name}` : `${app.hidden.length} approvals are waiting`}</span>
    <button class="btn solid small" onclick={() => app.show(place.id)}>Review</button>
    <button class="h later" onclick={() => app.later.push(...app.hidden.map((a) => a.id))}>Later</button>
  </div>
{/if}

<style>
  .float { position: fixed; z-index: 20; bottom: 20px; left: 50%; width: min(620px, calc(100vw - 40px)); transform: translateX(-50%); border-radius: 10px; box-shadow: 0 16px 50px rgb(0 0 0 / 0.45); }
  .popup { position: fixed; z-index: 20; top: 56px; left: 50%; max-width: calc(100vw - 40px); transform: translateX(-50%); padding: 7px 8px 7px 14px; display: flex; align-items: center; gap: 8px; border: 1px solid var(--ask); border-radius: 10px; background: var(--side); font-weight: 500; box-shadow: 0 10px 30px rgb(0 0 0 / 0.35); animation: drop 180ms var(--ease); }
  .later { height: 28px; padding: 0 10px; border-radius: 6px; color: var(--mut); }
  @keyframes drop { from { opacity: 0; transform: translate(-50%, -10px); } }
</style>
