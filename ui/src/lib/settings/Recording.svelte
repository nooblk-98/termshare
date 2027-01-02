<script lang="ts">
  import { onMount } from "svelte";
  import { activityApi } from "../activity/api";
  import { app } from "../app.svelte";
  import Modal from "../ui/Modal.svelte";
  import Switch from "./Switch.svelte";

  const s = $derived(app.settings);
  const keep = $derived([...new Set([7, 30, 90, ...(s.keep_recordings_days ? [s.keep_recordings_days] : [])])].sort((a, b) => a - b));
  let folder = $state("");
  /** A shorter time that would delete recordings at once, and how many. */
  let asking = $state.raw<{ days: number; count: number } | null>(null);
  let select = $state<HTMLSelectElement>();

  onMount(() => void app.do(activityApi.recordingsFolder()).then((f) => (folder = f ?? "")));

  async function pick(value: string) {
    const days = value ? Number(value) : null;
    const count = days === null ? 0 : ((await app.do(activityApi.oldRecordings(days))) ?? 0);
    if (count) asking = { days: days!, count };
    else void app.do(activityApi.keepRecordings(days));
  }
  function cancel() {
    asking = null;
    select!.value = String(s.keep_recordings_days ?? "");
  }
  function confirm() {
    void app.do(activityApi.keepRecordings(asking!.days));
    asking = null;
  }
</script>

<h1>Recording</h1>
<section>
  <Switch title="Record new sessions" text="Saves terminal output so you can replay it in Activity. Your keystrokes are never recorded." on={s.record_sessions} change={(v) => app.set({ record_sessions: v })} />
  <Switch title="Record only while an agent is connected" text="Starts when an agent joins and stops when its access ends." on={s.record_only_with_agent} change={(v) => app.set({ record_only_with_agent: v })} />
  <div class="line">
    <label class="grow" for="keep">Delete recordings after</label>
    <select id="keep" class="field" bind:this={select} value={String(s.keep_recordings_days ?? "")} onchange={(e) => pick(e.currentTarget.value)}>
      {#each keep as days (days)}<option value={String(days)}>{days === 1 ? "1 day" : `${days} days`}</option>{/each}
      <option value="">Never</option>
    </select>
  </div>
  <div class="line last">
    <div class="grow"><b>Saved in</b><p class="mono mut pick">{folder}</p></div>
    <button class="btn tall" onclick={() => app.do(activityApi.openRecordings())}>Open folder</button>
  </div>
</section>
<button class="link" onclick={() => (app.route = "activity")}>See recordings in Activity</button>

{#if asking}
  <Modal title="Delete old recordings?" close={cancel} submit={confirm} action="Delete" danger>
    <p>{asking.count === 1 ? "1 recording is" : `${asking.count} recordings are`} older than {asking.days === 1 ? "1 day" : `${asking.days} days`} and will be deleted now. This cannot be undone.</p>
  </Modal>
{/if}

<style>
  .line { display: flex; align-items: center; gap: 24px; padding: 16px 0; border-bottom: 1px solid var(--line); }
  .last { border-bottom: 0; }
  label, b { font-weight: 500; }
  select { width: 180px; flex: none; }
  p.mono { font-size: 13px; overflow-wrap: anywhere; }
  .link { align-self: flex-start; }
</style>
