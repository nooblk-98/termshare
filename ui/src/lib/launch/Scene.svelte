<script lang="ts">
  // One scene: the figure, the steps beside it, and a question if one of them stops.
  import { onMount, untrack } from "svelte";
  import art from "./figure.svg?raw";
  import { Figure, OPEN, SHUT, type Pose } from "./figure";
  import type { Act, Resume, Scene } from "./scenes";

  let { scene, progress, finished }: {
    scene: Scene;
    /** Where the real work is. Without it the steps run on their own clock. */
    progress?: { step: number; part: number };
    /** The end was reached and there is nothing left to read. */
    finished?: () => void;
  } = $props();

  let step = $state(0);
  let mode = $state<"run" | "stop" | "done">("run");
  let part = $state(0);
  let skipped = $state(-1);
  let fresh = $state(false);
  /** The step that stops was answered. */
  let passed = false;
  let figure: Figure | undefined;
  let timer = 0;
  let counter = 0;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const later = (ms: number, run: () => void) => (timer = window.setTimeout(run, reduced ? ms * 0.3 : ms));
  const quiet = () => (clearTimeout(timer), clearInterval(counter));

  const from = untrack(() => scene.from ?? OPEN);
  const mix = (a: Pose, b: Pose, t: number) => a.map((x, i) => x + (b[i]! - x) * t);
  /** Without what is not brought back: the sessions, and after damaged settings the hosts too. */
  const without = (pose: Pose, how?: Resume) => (how === "fresh" ? pose.map((x, k) => (k === 5 || (scene.stop === 0 && k === 6) ? 0 : x)) : pose);

  function draw(el: HTMLElement) {
    el.innerHTML = art;
    const dark = !!(scene.lit || scene.from === SHUT);
    figure = new Figure(el.firstElementChild!, from);
    Object.assign(figure, { chip: !!scene.chip, lit: dark, lamp: dark ? "ok" : "", jolt: scene.jolt ?? "" });
    figure.move();
    return () => figure?.stop();
  }

  function pose(aim: Pose) {
    if (!figure) return;
    figure.aim = aim;
    figure.move();
  }

  /** Start on step `i`. Returns the step and where its parts go. */
  function enter(i: number, how?: Resume) {
    const st = scene.steps[i]!;
    const was = i ? scene.steps[i - 1]!.to : from;
    const to = without(st.to, how);
    step = i;
    mode = "run";
    part = 0;
    if (figure) {
      figure.lamp = scene.lit ? "ok" : "";
      figure.slide = st.even === undefined ? null : { k: st.even, from: was[st.even]!, at: performance.now(), ms: st.ms };
    }
    return { st, was, to };
  }

  function go(i: number, how?: Resume) {
    if (!scene.steps[i]) return finish(how);
    const { st, was, to } = enter(i, how);
    const stops = scene.stop === i && !passed;
    const ms = stops && scene.kind === "ask" ? 300 : st.ms;
    const part_way = mix(was, to, stops ? 0.7 : st.even === undefined ? 0.8 : 1);
    pose(stops ? scene.rest!.map((x, k) => Math.max(x, part_way[k]! * 0.6)) : part_way);
    const began = performance.now();
    clearInterval(counter);
    if (st.tally && !stops) counter = window.setInterval(() => (part = Math.min(1, (performance.now() - began) / ms)), 90);
    later(ms, () => {
      clearInterval(counter);
      if (figure) figure.slide = null;
      if (stops) return halt();
      if (st.chip !== undefined && skipped !== i && figure) figure.chip = st.chip;
      pose(to);
      go(i + 1, how);
    });
  }

  function halt() {
    quiet();
    mode = "stop";
    if (figure) {
      figure.lamp = scene.kind ?? "";
      if (scene.jolt) figure.shake();
    }
    pose(scene.rest!);
  }

  function finish(how?: Resume) {
    quiet();
    mode = "done";
    step = scene.steps.length;
    if (figure) {
      figure.lamp = scene.off ? "" : "ok";
      figure.lit = !scene.off;
      figure.slide = null;
    }
    pose(without(scene.end ?? SHUT, how));
    if (finished && !(scene.text && scene.stop === undefined)) later(520, finished);
  }

  /** Get to the end, or to the question. */
  export function skip() {
    if (mode !== "run" || progress) return;
    if (scene.stop !== undefined && !passed) return halt();
    finish(fresh ? "fresh" : undefined);
  }

  async function pick(act: Act) {
    const how = await act.run();
    if (!how) return;
    passed = true;
    fresh = how === "fresh";
    if (how === "skip") skipped = scene.stop!;
    go(scene.stop!, how);
  }

  onMount(() => {
    if (!scene.steps.length) halt();
    else if (!progress) later(500, () => go(0));
    return quiet;
  });

  // Follow the real work.
  $effect(() => {
    if (!progress) return;
    const { step: at, part: done } = progress;
    untrack(() => {
      if (at >= scene.steps.length) {
        if (mode !== "done") finish();
      } else if (at !== step || !figure?.aim.length) {
        const { was, to, st } = enter(at);
        if (figure && st.chip !== undefined) figure.chip = st.chip;
        pose(mix(was, to, st.even === undefined ? 0.8 : 1));
      }
      part = done;
    });
  });

  const title = $derived(mode === "stop" ? scene.said! : mode === "done" ? scene.done : scene.title);
  const listed = $derived(scene.steps.length > 0 && !(scene.brief && mode === "done"));
  const asks = $derived(mode === "stop" || (mode === "done" && scene.stop === undefined && !!scene.text));
  const focus = (el: HTMLElement) => el.focus();
</script>

<div class="figure" role="img" aria-label="TermShare shown as stacked layers. {title}" {@attach draw}></div>
<div class="words">
  <h1 role="status">{title}</h1>
  {#if listed}
    <ol>
      {#each scene.steps as s, i (s.name)}
        {const now = $derived(i === step && mode === "run")}
        {const hit = $derived(i === step && mode === "stop")}
        {const past = $derived(i < step)}
        {const none = $derived(fresh && (i === 3 || (i === 1 && scene.stop === 0)))}
        {const off = $derived(past && (none || skipped === i))}
        <li class={{ on: now || hit }}>
          <svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class={{ spin: now, ok: past && !off, bad: hit && scene.kind === "bad", ask: hit && scene.kind === "ask" }}>
            {#if now}<path d="M8 1.8a6.2 6.2 0 1 1-6.2 6.2" />
            {:else if off}<path d="M3.5 8h9" />
            {:else if past}<path d="M2.5 8.5l3.7 3.7 7.3-8" />
            {:else if hit && scene.kind === "bad"}<path d="M3.5 3.5l9 9M12.5 3.5l-9 9" />
            {:else if hit}<path d="M5.3 5.6a2.7 2.7 0 1 1 4 2.4c-.9.5-1.3 1-1.3 2M8 13h.01" />
            {:else}<circle cx="8" cy="8" r="1" />{/if}
          </svg>
          <span class="grow">{s.name}</span>
          <span class="tally">{off ? (none ? "None" : "Off") : !none && now && s.tally ? s.tally(part) : ""}</span>
        </li>
      {/each}
    </ol>
  {/if}
  {#if asks}
    <div class={["says", { under: listed }]}>
      <p>{scene.text}</p>
      {#if scene.acts}
        <div class="acts">
          {#each scene.acts as act, i (act.label)}
            {#if i}<button class="btn tall" onclick={() => pick(act)}>{act.label}</button>
            {:else}<button class="btn tall solid" {@attach focus} onclick={() => pick(act)}>{act.label}</button>{/if}
          {/each}
        </div>
      {/if}
      {#if scene.details && mode === "stop"}
        <details><summary>Details</summary><code class="pick">{scene.details}</code></details>
      {/if}
    </div>
  {/if}
</div>

<style>
  .figure { flex: 0 1 440px; min-width: 0; max-height: min(590px, 100%); display: flex; justify-content: center; }
  .figure :global(svg) { width: 100%; height: auto; max-height: min(590px, calc(100vh - 100px)); overflow: visible; }
  .words { flex: 0 1 360px; min-width: 280px; }
  h1 { margin-bottom: 14px; font-size: 20px; line-height: 1.3; letter-spacing: -0.01em; text-wrap: balance; }
  ol { margin: 0; padding: 0; list-style: none; }
  li { min-height: 34px; display: flex; align-items: center; gap: 12px; color: var(--mut); transition: color 200ms; }
  li.on { color: var(--fg); font-weight: 600; }
  li svg { flex: none; }
  .tally { font-size: 13px; font-weight: 400; font-variant-numeric: tabular-nums; color: var(--mut); }
  .ok { stroke: var(--ok); }
  .bad { stroke: var(--no); }
  .ask { stroke: var(--ask); }
  .spin { animation: turn 900ms linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
  .says { display: flex; flex-direction: column; gap: 16px; animation: in 220ms ease-out; }
  .says.under { margin-top: 16px; padding-top: 16px; border-top: 1px solid var(--line); }
  @keyframes in { from { opacity: 0; } }
  p { text-wrap: pretty; overflow-wrap: anywhere; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; }
  details { font-size: 13px; color: var(--mut); }
  summary { width: max-content; cursor: pointer; }
  code { display: block; max-height: 90px; overflow: auto; margin-top: 8px; font: 400 12px/1.5 var(--mono); overflow-wrap: anywhere; }
  @media (prefers-reduced-motion: reduce) {
    .spin, .says { animation: none; }
  }

  /* The drawing's greys follow the theme's quiet colour, its lights the theme's colours. */
  .figure :global([fill="#A3ACBB"]) { fill: var(--mut); }
  .figure :global([fill="#8A93A4"]) { fill: color-mix(in srgb, var(--mut) 88%, black); }
  .figure :global([fill="#727B8C"]) { fill: color-mix(in srgb, var(--mut) 74%, black); }
  .figure :global([fill="#5D6676"]) { fill: color-mix(in srgb, var(--mut) 60%, black); }
  .figure :global([fill="#4B5361"]) { fill: color-mix(in srgb, var(--mut) 48%, black); }
  .figure :global([fill="#3A414D"]) { fill: color-mix(in srgb, var(--mut) 37%, black); }
  .figure :global([fill="#2B313B"]) { fill: color-mix(in srgb, var(--mut) 27%, black); }
  .figure :global([fill="#1B2027"]) { fill: color-mix(in srgb, var(--mut) 15%, black); }
  .figure :global([fill="#0F1217"]) { fill: var(--term); }
  .figure :global([fill="#272C36"]) { fill: var(--raise); }
  .figure :global([fill="#E8EBF1"]) { fill: var(--fg); }
  .figure :global([fill="#6FD3A0"]) { fill: var(--ok); }
  .figure :global([fill="#F2C14E"]) { fill: var(--ask); }
  .figure :global([fill="#FF7A6E"]) { fill: var(--no); }
  .figure :global([fill="#8FA8FF"]) { fill: var(--agent); }
  .figure :global([stroke="#B4BCC9"]) { stroke: color-mix(in srgb, var(--mut) 78%, white); }
  .figure :global([stroke="#A3ACBB"]) { stroke: var(--mut); }
  .figure :global([stroke="#8A93A4"]) { stroke: color-mix(in srgb, var(--mut) 88%, black); }
  .figure :global([stroke="#727B8C"]) { stroke: color-mix(in srgb, var(--mut) 74%, black); }
  .figure :global([stroke="#5D6676"]) { stroke: color-mix(in srgb, var(--mut) 60%, black); }
  .figure :global([stroke="#4B5361"]) { stroke: color-mix(in srgb, var(--mut) 48%, black); }
  .figure :global([stroke="#3A414D"]) { stroke: color-mix(in srgb, var(--mut) 37%, black); }
  .figure :global([stroke="#2B313B"]) { stroke: color-mix(in srgb, var(--mut) 27%, black); }
  .figure :global([stroke="#E8EBF1"]) { stroke: var(--fg); }
  .figure :global([stroke="#6FD3A0"]) { stroke: var(--ok); }
  .figure :global([stroke="#C7D3FF"]) { stroke: color-mix(in srgb, var(--agent) 55%, white); }
  .figure :global([stroke="#10162B"]) { stroke: var(--onagent); }
  .figure :global([stroke="#FF7A6E"]) { stroke: var(--no); }
</style>
