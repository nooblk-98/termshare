<script lang="ts">
  import { app } from "../app.svelte";
  import type { Recording } from "../bindings/Recording";
  import { ago, clock } from "../text";
  import { activityApi } from "./api";
  import { Replay } from "./replay";

  let list = $state.raw<Recording[] | null>(null);
  let picked = $state<string | null>(null);
  let replay = $state.raw<Replay | null>(null);
  let at = $state(0);
  let playing = $state(false);
  let screen = $state.raw<string[]>([]);

  const current = $derived(list?.find((r) => r.file === picked) ?? list?.[0]);
  const file = $derived(current?.file);
  // A new recording appears when a session opens or an agent joins one.
  const changes = $derived(`${app.live.sessions.map((s) => `${s.id}${s.shared}${s.alive}`).join()} ${app.live.agents.length}`);

  $effect(() => {
    void changes;
    void app.do(activityApi.listRecordings()).then((r) => (list = r ?? []));
  });

  $effect(() => {
    if (!file) return;
    let gone = false;
    let made: Replay | undefined;
    void app.do(activityApi.readRecording(file)).then((data) => {
      if (gone || !data) return;
      made = replay = new Replay(new TextDecoder().decode(data));
      // Starts at the end, which is the most telling picture. Play goes back to the start.
      at = made.length;
    });
    return () => {
      gone = true;
      made?.dispose();
      replay = null;
      playing = false;
      screen = [];
    };
  });

  $effect(() => {
    const r = replay;
    const time = at;
    if (r) void r.show(time, 7).then((lines) => r === replay && (screen = lines));
  });

  $effect(() => {
    if (!playing || !replay) return;
    const r = replay;
    let last = performance.now();
    const timer = setInterval(() => {
      const now = performance.now();
      let to = at + (now - last) / 1000;
      last = now;
      // Long silences are skipped.
      const next = r.next(to);
      if (next !== undefined && next - to > 2) to = next - 1;
      at = Math.min(r.length, to);
      if (at >= r.length) playing = false;
    }, 100);
    return () => clearInterval(timer);
  });

  function play() {
    if (!replay) return;
    if (!playing && at >= replay.length) at = 0;
    playing = !playing;
  }

  function when(r: Recording): string {
    const day = new Date(r.started);
    const days = Math.round((new Date(app.clock).setHours(0, 0, 0, 0) - new Date(r.started).setHours(0, 0, 0, 0)) / 86_400_000);
    const date = days === 0 ? "Today" : days === 1 ? "Yesterday" : day.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
    return `${date} ${day.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12: false })}, ${ago(r.seconds * 1000)}`;
  }
</script>

<aside aria-label="Recordings">
  <h2>Recordings</h2>
  {#if current}
    <div class="player">
      <pre class="mono" aria-label="Recorded output">{screen.join("\n")}</pre>
      <div class="controls">
        <button class="h" aria-label={playing ? "Pause" : "Play"} disabled={!replay} onclick={play}>
          <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="currentColor"><path d={playing ? "M2 1h3v10H2zM7 1h3v10H7z" : "M2.5 1l8 5-8 5z"} /></svg>
        </button>
        <input type="range" aria-label="Position" min="0" max={replay?.length ?? 0} step="0.1" value={at} oninput={(e) => (at = +e.currentTarget.value)} />
        <span class="mut">{clock(at * 1000)}</span>
      </div>
    </div>
    <div class="list">
      {#each list! as r (r.file)}
        <button class={["h", { on: r.file === file }]} aria-pressed={r.file === file} onclick={() => (picked = r.file)}>
          <b class="cut" title={r.name}>{r.name}</b><span class="note">{when(r)}</span>
        </button>
      {/each}
    </div>
    <p class="mut">Only terminal output is recorded. Your keystrokes never are.</p>
  {:else if list}
    <p class="mut">No recordings yet.</p>
    <button class="link" onclick={() => app.openSettings("recording")}>Recording settings</button>
  {/if}
</aside>

<style>
  aside { width: 320px; flex: none; display: flex; flex-direction: column; gap: 16px; padding: 20px; overflow: auto; background: var(--side); border-left: 1px solid var(--line); }
  .player { flex: none; overflow: hidden; border: 1px solid var(--line); border-radius: 8px; }
  pre { margin: 0; height: 130px; overflow: hidden; padding: 12px; background: var(--term); color: var(--out); font-size: 11px; line-height: 1.6; white-space: pre; }
  .controls { display: flex; align-items: center; gap: 10px; padding: 8px 10px; }
  .controls button { width: 30px; height: 30px; flex: none; display: grid; place-items: center; border-radius: 6px; }
  input { flex: 1; min-width: 0; accent-color: var(--agent); }
  .list { display: flex; flex-direction: column; gap: 2px; }
  .list button { flex: none; padding: 9px 10px; border-radius: 6px; }
  .list b { display: block; font-weight: 500; }
  .list span { display: block; }
  .on { background: var(--raise); }
  .link { align-self: flex-start; }
  @media (max-width: 1100px) { aside { width: 270px; padding: 16px 12px; } }
</style>
