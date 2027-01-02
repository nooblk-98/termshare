<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { ConnectionView } from "../bindings/ConnectionView";
  import type { SessionView } from "../bindings/SessionView";
  import { chain } from "../library";
  import { connect } from "./api";
  import QuestionCard from "./QuestionCard.svelte";
  import Rig from "./Rig.svelte";
  import { terminalShown } from "./state.svelte";
  import { failurePage, questionPage, sceneOf, stepNames, type Action } from "./words";

  let { s, c }: { s: SessionView; c: ConnectionView } = $props();

  const lib = $derived(app.settings.library);
  const host = $derived(lib.hosts.find((h) => h.id === s.host));
  /** Other logins this host or its folders offer. */
  const logins = $derived.by(() => {
    if (!host) return [];
    const ids = new Set([...host.credentials, ...chain(lib, host.folder).reverse().flatMap((f) => f.credentials)]);
    return lib.credentials.filter((x) => ids.has(x.id) && x.id !== s.credential);
  });
  const credential = $derived(lib.credentials.find((x) => x.id === s.credential));

  const done = $derived(c.phase === "ready");
  const q = $derived(c.question);
  const f = $derived(c.failure);
  const failed = $derived(f && failurePage(c, f, app.settings.auto_reconnect, logins[0]?.name ?? null, credential?.auth.kind === "password"));
  const page = $derived(q ? questionPage(c, q) : failed);
  const scene = $derived(sceneOf(c));
  const running = $derived(!done && !page);
  const left = $derived(c.give_up_at ? Math.ceil((c.give_up_at - app.clock) / 1000) : 0);

  async function loginAs(id: number) {
    const old = s.id;
    await app.open(api.openHost(s.host!, id));
    app.close(old);
  }

  function run(action: Action) {
    switch (action) {
      case "retry": return void app.do(api.reconnect(s.id));
      case "cancel": return app.close(s.id);
      case "edit": return host ? app.editHost(host.id) : app.addHost(s.address ?? undefined);
      case "other-login": return void loginAs(logins[0]!.id);
      case "allow": return void app.do(connect.allowWeak(s.id));
      case "terminal": return void terminalShown.add(s.id);
    }
  }

  const id = $props.id();
  let typed = $state("");
  const matches = $derived(typed.trim() === c.host);
  async function replace(e: SubmitEvent) {
    e.preventDefault();
    if (matches) await app.do(connect.replaceKey(s.id, typed));
  }

</script>

<div class={["scene", { page }]}>
  <section class="body" aria-label="Connection">
    <div class="rig">
      <Rig at={done ? 5 : page ? -1 : c.done} {scene} label={page ? `The drawing shows where the connection stopped: ${page.title}` : "A plug running along rails into a socket. It moves one part for each connection step."} />
    </div>
    <div class="side">
      <h2>{done ? `Connected to ${c.host}` : (page?.title ?? `Connecting to ${c.host}`)}</h2>
      <p class="target mono mut">{c.user ? `${c.user}@` : ""}{c.host}</p>
      <ol>
        {#each stepNames(c) as name, i (i)}
          {const state = $derived(i < c.done || done ? "ok" : i !== c.done ? "wait" : q ? "ask" : f ? "bad" : "now")}
          <li class={state}>
            <svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16">
              {#if state === "wait"}<circle cx="8" cy="8" r="2" />
              {:else if state === "now"}<path class="spin" d="M8 1.8a6.2 6.2 0 1 1-6.2 6.2" />
              {:else if state === "ok"}<path d="M2.5 8.5l3.7 3.7 7.3-8" />
              {:else if state === "bad"}<path d="M3.5 3.5l9 9M12.5 3.5l-9 9" />
              {:else}<path d="M5.3 5.6a2.7 2.7 0 1 1 4 2.4c-.9.5-1.3 1-1.3 2M8 13h.01" />{/if}
            </svg>
            <span class="grow">{name}<span class="sr">{state === "ok" ? ", done" : state === "now" ? ", under way" : state === "bad" ? ", failed" : state === "ask" ? ", waiting for you" : ""}</span></span>
            <span class="time">{state === "ok" && c.times[i] !== undefined ? `${(c.times[i]! / 1000).toFixed(1)} s` : ""}</span>
          </li>
        {/each}
      </ol>
      {#if running && left > 0 && left <= 10}<p class="hint mut" role="status">Still trying. Gives up in {left} s.</p>{/if}

      {#if page}
        <div class="stopped" role={f ? "alert" : "status"}>
          <p>{page.text}</p>
          {#if q}
            {#key q.id}<QuestionCard {s} {q} {credential} {logins} {loginAs} />{/key}
          {:else if f}
            {#if f.received}
              <dl>
                {#if f.saved}<div><dt>Saved</dt><dd class="mono pick">{f.saved}</dd></div>{/if}
                <div><dt>Received now</dt><dd class="mono pick no">{f.received}</dd></div>
              </dl>
            {/if}
            <div class="actions">
              {#each failed!.actions as [label, action], i (action)}
                <button class={["btn tall", { solid: i === 0 }]} onclick={() => run(action)}>{label}</button>
              {/each}
            </div>
            {#if f.kind === "changed"}
              <form onsubmit={replace}>
                <label for={id}>If you know it was rebuilt, type <b>{c.host}</b> to replace the saved identity</label>
                <div class="field-row">
                  <input {id} class="field mono" autocomplete="off" spellcheck="false" bind:value={typed} />
                  <button class="btn tall" disabled={!matches}>Replace</button>
                </div>
              </form>
            {/if}
            {#if f.report.length}
              <details><summary>What SSH reported</summary><code class="mono pick">{#each f.report as line, i (i)}<span>{line}</span>{/each}</code></details>
            {/if}
            <button class="link quiet" onclick={() => run("terminal")}>Show terminal</button>
          {/if}
        </div>
      {/if}

      {#if running}
        <div class="actions running">
          <button class="btn tall" onclick={() => app.close(s.id)}>Cancel</button>
          <button class="link quiet" onclick={() => run("terminal")}>Show terminal</button>
        </div>
      {/if}
    </div>
  </section>
</div>

<style>
  .scene { position: absolute; inset: 0; z-index: 2; overflow: auto; background: var(--term); container-type: size; animation: in 160ms var(--ease); }
  .body { min-height: 100%; padding: 24px; display: flex; flex-wrap: wrap; align-items: center; justify-content: center; align-content: center; gap: 24px 40px; }
  .rig { flex: 1 1 360px; max-width: 470px; aspect-ratio: 492 / 462; min-width: 0; }
  .side { flex: 1 1 330px; max-width: 380px; min-width: 0; }
  /* Stacked: the drawing makes room for what has to be read and answered. */
  @container (max-width: 760px) {
    .rig { flex: none; width: min(100%, 300px, 36cqh * 1.06); }
    .side { flex: 1 1 100%; }
    .body { gap: 14px; }
    .page .rig { width: min(100%, 300px, 22cqh * 1.06); }
  }
  /* Too short to stack: a small drawing beside the card. */
  @container (max-width: 760px) and (max-height: 600px) {
    .body { padding: 16px; gap: 14px; }
    .rig { flex: 1 1 140px; width: auto; max-width: 220px; }
    .side { flex: 1000 1 290px; }
  }
  h2 { font-size: 18px; line-height: 1.3; text-wrap: balance; overflow-wrap: anywhere; }
  .target { margin: 3px 0 14px; font-size: 13px; overflow-wrap: anywhere; }
  ol { margin: 0; padding: 0; list-style: none; }
  li { min-height: 34px; display: flex; align-items: center; gap: 12px; transition: color 200ms; overflow-wrap: anywhere; }
  li.wait { color: var(--mut); }
  li.now, li.bad, li.ask { font-weight: 600; }
  li svg { flex: none; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  li circle { fill: currentColor; stroke: none; }
  li.ok svg { stroke: var(--ok); }
  li.bad svg { stroke: var(--no); }
  li.ask svg { stroke: var(--ask); }
  .spin { transform-origin: 8px 8px; animation: turn 900ms linear infinite; }
  .time { font-size: 13px; font-weight: 400; font-variant-numeric: tabular-nums; color: var(--mut); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .hint { margin-top: 10px; }
  .stopped { margin-top: 14px; padding-top: 16px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 14px; }
  .stopped p { text-wrap: pretty; overflow-wrap: anywhere; }
  dl { padding: 11px 13px; border-radius: 8px; border: 1px solid var(--line); background: var(--side); display: flex; flex-direction: column; gap: 8px; }
  dt { font-size: 12px; color: var(--mut); }
  dd { font-size: 12.5px; overflow-wrap: anywhere; }
  .no { color: var(--no); }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .running { margin-top: 18px; gap: 16px; }
  form { display: flex; flex-direction: column; gap: 6px; }
  label { font-size: 13px; color: var(--mut); overflow-wrap: anywhere; }
  .field-row { display: flex; gap: 8px; }
  .field-row .field { flex: 1; min-width: 0; height: 34px; }
  details { font-size: 13px; color: var(--mut); }
  summary { width: max-content; cursor: pointer; }
  code { display: flex; flex-direction: column; margin-top: 8px; font-size: 12px; overflow-wrap: anywhere; }
  .quiet { align-self: flex-start; font-size: 13px; color: var(--mut); }
  @keyframes turn { to { transform: rotate(360deg); } }
  @keyframes in { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none !important; } }
</style>
