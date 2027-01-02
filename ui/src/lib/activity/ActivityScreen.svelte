<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { LogFilter } from "../bindings/LogFilter";
  import type { LogRow } from "../bindings/LogRow";
  import type { Outcome } from "../bindings/Outcome";
  import type { Show } from "../bindings/Show";
  import Segmented from "../ui/Segmented.svelte";
  import { activityApi } from "./api";
  import Recordings from "./Recordings.svelte";

  /** Lines asked for at a time. More come when the end is scrolled to. */
  const PAGE = 200;
  const SHOWS: [Show, string][] = [["all", "All"], ["allowed", "Allowed"], ["prompted", "Prompted"], ["refused", "Not allowed"]];
  const DECISIONS: Record<Outcome, [mark: string, words: string, tone: string]> = {
    waiting: ["?", "Waiting for you", "ask"],
    allowed: ["✓", "Allowed", "ok"],
    "you-allowed": ["?", "You allowed", "ask"],
    refused: ["✕", "Not allowed", "no"],
    "you-refused": ["✕", "You denied", "no"],
    "no-answer": ["✕", "No answer", "no"],
  };

  let show = $state<Show>("all");
  let host = $state<string | null>(null);
  let agents = $state.raw<string[]>([]);
  let search = $state("");
  const filter = $derived<LogFilter>({ show, host, agents, search: search.trim() });

  let rows = $state.raw<LogRow[]>([]);
  let waiting = $state.raw<LogRow[]>([]);
  let hosts = $state.raw<string[]>([]);
  let names = $state.raw<string[]>([]);
  /** Where the next page starts; `null` when all are shown. */
  let next = $state<number | null>(null);
  let loaded = $state(false);
  /** Answers to older questions are dropped. */
  let asked = 0;
  let loadingMore = false;

  // Goes up when something was logged, asked or finished.
  const changes = $derived(`${app.live.log_seq} ${app.live.approvals.map((a) => a.id).join()} ${app.live.sessions.map((s) => s.running?.since ?? "").join()}`);

  async function load(fresh: boolean) {
    const n = ++asked;
    const page = await app.do(activityApi.activity(filter, null, PAGE));
    if (!page || n !== asked) return;
    loadingMore = false;
    // Keep the pages already scrolled to. Numbers start over when the log file is moved aside.
    const from = page.rows.at(-1)?.id;
    const keep = !fresh && page.next !== null && from !== undefined && rows[0] !== undefined && rows[0].id <= page.rows[0]!.id ? rows.filter((r) => r.id < from) : [];
    rows = [...page.rows, ...keep];
    if (!keep.length) next = page.next;
    ({ waiting, hosts, agents: names } = page);
    loaded = true;
  }

  async function more() {
    if (next === null || loadingMore) return;
    loadingMore = true;
    const n = asked;
    const page = await app.do(activityApi.activity(filter, next, PAGE));
    if (n !== asked) return;
    loadingMore = false;
    if (!page) return;
    rows = [...rows, ...page.rows];
    next = page.next;
  }

  let first = true;
  $effect(() => {
    void filter;
    const wait = first ? 0 : 120;
    first = false;
    const timer = setTimeout(() => void load(true), wait);
    return () => clearTimeout(timer);
  });
  // At most a few times a second while agents are busy.
  let pending = 0;
  $effect(() => {
    void changes;
    if (!untrack(() => loaded) || pending) return;
    pending = window.setTimeout(() => {
      pending = 0;
      void load(false);
    }, 300);
  });
  $effect(() => () => clearTimeout(pending));

  function end(el: HTMLElement) {
    // Looks again after every page, in case the end is still in view.
    void rows.length;
    const seen = new IntersectionObserver(([e]) => e!.isIntersecting && void more(), { rootMargin: "400px" });
    seen.observe(el);
    return () => seen.disconnect();
  }

  const time = (at: number) => new Date(at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12: false });
  function day(at: number): string {
    const days = Math.round((new Date(app.clock).setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86_400_000);
    return days === 0 ? "Today" : days === 1 ? "Yesterday" : new Date(at).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "long", year: "numeric" });
  }
  const all = $derived([...waiting, ...rows]);

  const toggle = (name: string) => (agents = agents.includes(name) ? agents.filter((a) => a !== name) : [...agents, name]);

  async function exportRunbook() {
    const path = await app.do(activityApi.exportRunbook(filter));
    // Only the name: a whole path does not fit in a notice.
    if (path) app.say(`Saved to your Documents folder as ${path.split(/[\\/]/).pop()}`);
  }
</script>

<main>
  <div class="head">
    <h1>Activity</h1>
    <input class="field" aria-label="Search commands" placeholder="Search commands" spellcheck="false" bind:value={search} />
    <button class="btn tall" title="Save the commands shown here as a file" onclick={exportRunbook}>Export as runbook</button>
  </div>
  <div class="filters">
    <Segmented label="Decision" value={show} options={SHOWS} change={(v) => (show = v)} />
    {#if hosts.length > 3}
      <select class="field" aria-label="Host" bind:value={host}>
        <option value={null}>All hosts</option>
        {#each hosts as h (h)}<option value={h}>{h}</option>{/each}
      </select>
    {:else if hosts.length}
      <Segmented label="Host" value={host ?? ""} options={[["", "All hosts"], ...hosts.map((h) => [h, h] as const)]} change={(v) => (host = v || null)} />
    {/if}
    {#if names.length}
      <div class="group" role="group" aria-label="Agents">
        <button aria-pressed={!agents.length} onclick={() => (agents = [])}>All agents</button>
        {#each names as n (n)}<button class="cut" aria-pressed={agents.includes(n)} onclick={() => toggle(n)}>{n}</button>{/each}
      </div>
    {/if}
  </div>

  {#if all.length}
    <table>
      <thead><tr><th scope="col" class="time">Time</th><th scope="col" class="host">Host</th><th scope="col">Command</th><th scope="col" class="decision">Decision</th></tr></thead>
      <tbody>
        {#each all as r, i (`${r.outcome === "waiting" ? "w" : ""}${r.id}`)}
          {const date = $derived(day(r.at))}
          {#if i === 0 || date !== day(all[i - 1]!.at)}<tr class="day"><th scope="colgroup" colspan="4">{date}</th></tr>{/if}
          <tr>
            <td class="mut" title={new Date(r.at).toLocaleString()}>{time(r.at)}</td>
            <td class="where">{r.host}</td>
            <td>
              <div class={["what pick", { mono: r.outcome }]} title={r.text.length > 300 ? r.text.slice(0, 2000) : undefined}>{r.text}</div>
              {#if r.agent && (agents.length || !r.outcome)}<div class="by">{r.agent}</div>{/if}
            </td>
            <td>
              {#if r.outcome}
                {const [mark, words, tone] = $derived(DECISIONS[r.outcome])}
                <div class={["verdict", tone]}>{mark} {words}</div>
              {/if}
              <div class="note">{r.why}</div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if next !== null}<p class="mut" {@attach end}>Loading more…</p>{/if}
  {:else if loaded}
    <p class="mut">{show !== "all" || host || agents.length || search ? "No commands match these filters." : "Nothing yet. What agents do shows up here."}</p>
  {/if}
</main>
<Recordings />

<style>
  main { flex: 1 1 0; min-width: 0; overflow: auto; display: flex; flex-direction: column; gap: 18px; padding: 20px 28px 28px; }
  main > * { flex: none; }
  .head, .filters { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  h1 { flex: 1; font-size: 22px; letter-spacing: -0.01em; }
  .head .field { width: 220px; }
  .filters { gap: 12px; }
  .filters select { width: 180px; height: 32px; }
  .group { display: flex; flex-wrap: wrap; gap: 2px; padding: 2px; border: 1px solid var(--line); border-radius: 7px; max-width: 100%; }
  .group button { max-width: 180px; height: 26px; padding: 0 11px; border-radius: 5px; color: var(--mut); font-weight: 500; }
  .group [aria-pressed="true"] { background: var(--raise); color: var(--fg); }
  table { width: 100%; table-layout: fixed; border-collapse: separate; border-spacing: 0; }
  th { height: 34px; padding: 0 12px; text-align: left; font-weight: 500; color: var(--mut); border-bottom: 1px solid var(--line); }
  .time { width: 72px; }
  .host { width: 14%; }
  .decision { width: 27%; }
  .day th { height: 30px; vertical-align: bottom; padding-bottom: 5px; font-size: 12px; }
  td { padding: 9px 12px; vertical-align: top; border-bottom: 1px solid var(--line); overflow-wrap: anywhere; }
  .what { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 6; line-clamp: 6; white-space: pre-wrap; }
  .what.mono { font-size: 12.5px; line-height: 1.5; }
  .by { color: var(--agent); font-size: 12px; }
  .verdict { font-weight: 500; }
  .ok { color: var(--ok); }
  .ask { color: var(--ask); }
  .no { color: var(--no); }
  @media (max-width: 1100px) {
    main { padding: 16px 16px 24px; }
    td, th { padding-left: 8px; padding-right: 8px; }
    .time { width: 60px; }
    .host { width: 17%; }
    .decision { width: 31%; }
  }
</style>
