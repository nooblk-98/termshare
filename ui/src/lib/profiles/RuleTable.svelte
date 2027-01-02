<script lang="ts">
  import { tick } from "svelte";
  import type { Hint } from "../bindings/Hint";
  import type { ProfileView } from "../bindings/ProfileView";
  import type { Rule } from "../bindings/Rule";
  import Icon from "../ui/Icon.svelte";
  import Decision from "./Decision.svelte";
  import { AGENTS } from "./words";

  let { p, hints, hit, edit }: {
    p: ProfileView;
    hints: Hint[];
    /** Rules that decide the command being tried. */
    hit: number[];
    edit: (change: Partial<ProfileView>) => void;
  } = $props();

  /** The rule whose list of agents is open. */
  let open = $state<number | null>(null);

  const setRules = (rules: Rule[]) => edit({ rules });
  const change = (i: number, c: Partial<Rule>) => setRules(p.rules.map((r, n) => (n === i ? { ...r, ...c } : r)));
  function move(i: number, to: number) {
    const rules = [...p.rules];
    const [r] = rules.splice(i, 1);
    rules.splice(to, 0, r!);
    open = null;
    setRules(rules);
    void follow(to, i > to);
  }
  /** The keyboard focus goes with the moved rule, so it can be moved again. */
  async function follow(at: number, up: boolean) {
    await tick();
    const arrow = (dir: string) => document.querySelector<HTMLButtonElement>(`[aria-label="Move rule ${at + 1} ${dir}"]:enabled`);
    (arrow(up ? "up" : "down") ?? arrow(up ? "down" : "up"))?.focus();
  }
  function remove(i: number) {
    open = null;
    setRules(p.rules.filter((_, n) => n !== i));
  }
  function toggle(i: number, agent: string) {
    const have = p.rules[i]!.agents;
    const next = have.includes(agent) ? have.filter((a) => a !== agent) : [...have, agent];
    change(i, { agents: next.length === AGENTS.length ? [] : next });
  }
  const who = (r: Rule) => (r.agents.length === 0 ? "All" : r.agents.length === 1 ? r.agents[0] : `${r.agents.length} agents`);

  function leave(e: FocusEvent & { currentTarget: HTMLElement }) {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) open = null;
  }
  function escape(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    if (e.key !== "Escape" || open === null) return;
    e.stopPropagation();
    open = null;
    e.currentTarget.querySelector("button")?.focus();
  }
</script>

<table>
  <thead>
    <tr><th scope="col" class="n">Priority</th><th scope="col">Command</th><th scope="col" class="who">Agents</th><th scope="col" class="d">Decision</th><th scope="col" class="x"><span class="sr">Remove</span></th></tr>
  </thead>
  <tbody>
    {#each p.rules as r, i (i)}
      {const h = $derived(hints[i])}
      <tr class={{ hit: hit.includes(i) }}>
        <td>
          <div class="row num">
            <span>{p.strictest ? "–" : i + 1}</span>
            {#if !p.built_in}
              <div class="moves">
                <button class="h" aria-label="Move rule {i + 1} up" title="Move up" disabled={p.strictest || i === 0} onclick={() => move(i, i - 1)}><Icon name="up" size={11} /></button>
                <button class="h" aria-label="Move rule {i + 1} down" title="Move down" disabled={p.strictest || i === p.rules.length - 1} onclick={() => move(i, i + 1)}><Icon name="down" size={11} /></button>
              </div>
            {/if}
          </div>
        </td>
        <th scope="row">
          <div class="pattern pick">{r.pattern}</div>
          {#if h?.several}
            <div class="warn">Never matches: each command in a line is checked on its own.</div>
          {:else if h && h.dead !== null}
            <div class="warn">Never used after {p.rules[h.dead]?.pattern}
              {#if !p.built_in && !p.strictest}<button class="link lift" onclick={() => move(i, h.dead!)}>Move up</button>{/if}
            </div>
          {:else if h?.beats.length}
            <div class="note">Beats {h.beats.map((b) => p.rules[b]?.pattern).join(", ")}</div>
          {/if}
        </th>
        <td>
          {#if p.built_in}
            <span class="mut" title={r.agents.join(", ") || "All agents"}>{who(r)}</span>
          {:else}
            <div class="agents" onfocusout={leave} onkeydown={escape} role="presentation">
              <button class={["h pickwho", { mut: !r.agents.length }]} aria-expanded={open === i} title={r.agents.join(", ") || "All agents"} onclick={() => (open = open === i ? null : i)}>
                <span class="cut">{who(r)}</span><span class="turn"><Icon name="chevron" size={9} /></span>
              </button>
              {#if open === i}
                <div class={["list", { above: i > 2 && i > p.rules.length - 5 }]} role="group" aria-label="Agents this rule applies to" tabindex="-1">
                  <label class="h all"><input type="checkbox" checked={!r.agents.length} onchange={(e) => (change(i, { agents: [] }), (e.currentTarget.checked = true))} />All agents</label>
                  {#each AGENTS as a (a)}<label class="h"><input type="checkbox" checked={r.agents.includes(a)} onchange={() => toggle(i, a)} />{a}</label>{/each}
                  <button class="btn solid done" onclick={() => (open = null)}>Done</button>
                </div>
              {/if}
            </div>
          {/if}
        </td>
        <td><Decision label="Decision for {r.pattern}" value={r.verdict} locked={p.built_in} change={(verdict) => change(i, { verdict })} /></td>
        <td>{#if !p.built_in}<button class="h icon del" aria-label="Remove the rule {r.pattern}" title="Remove rule" onclick={() => remove(i)}><Icon name="close" size={10} /></button>{/if}</td>
      </tr>
    {/each}
    <tr>
      <td class="mut">Last</td>
      <th scope="row" class="rest">Everything else</th>
      <td class="mut">All agents</td>
      <td><Decision label="Decision for everything else" value={p.everything_else} locked={p.built_in} change={(everything_else) => edit({ everything_else })} /></td>
      <td></td>
    </tr>
  </tbody>
</table>

<style>
  table { width: 100%; border-collapse: separate; border-spacing: 0; table-layout: fixed; }
  th, td { padding: 4px 6px; height: 47px; text-align: left; vertical-align: middle; font-weight: 400; border-bottom: 1px solid var(--line); }
  thead th { height: 32px; font-weight: 500; color: var(--mut); }
  .n { width: 66px; }
  .who { width: 104px; }
  .d { width: 238px; }
  .x { width: 40px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .hit > * { background: var(--side); }
  .num { gap: 6px; }
  .num > span { width: 20px; text-align: right; font-weight: 500; }
  .moves { display: flex; flex-direction: column; }
  .moves button { width: 20px; height: 18px; border-radius: 4px; display: grid; place-items: center; color: var(--mut); }
  .moves button:disabled { opacity: 0.25; }
  .pattern { font: 500 13px/1.4 var(--mono); overflow-wrap: anywhere; }
  .warn { font-size: 12px; color: var(--ask); }
  .lift { margin-left: 4px; color: var(--fg); }
  .rest { font-weight: 600; }
  .agents { position: relative; }
  .pickwho { max-width: 100%; height: 30px; margin-left: -6px; padding: 0 6px; border-radius: 6px; display: flex; align-items: center; gap: 6px; }
  .turn { display: grid; flex: none; rotate: 90deg; }
  .list { position: absolute; z-index: 5; left: -6px; top: 34px; width: 210px; padding: 6px; display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 9px; background: var(--raise); box-shadow: 0 10px 28px rgb(0 0 0 / 0.35); }
  .list.above { top: auto; bottom: 34px; }
  .list label { height: 32px; flex: none; padding: 0 8px; display: flex; align-items: center; gap: 9px; border-radius: 6px; cursor: pointer; }
  .list label:hover { background: var(--side); }
  .list .all { font-weight: 500; }
  .list input { width: 15px; height: 15px; margin: 0; accent-color: var(--agent); }
  .done { width: 100%; height: 30px; margin-top: 6px; }
  .del { width: 28px; height: 28px; }
</style>
