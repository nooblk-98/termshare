<script lang="ts">
  import { app } from "../app.svelte";
  import type { Settings } from "../bindings/Settings";
  import { ACTIONS, assign, clash, comboFor, comboOf, isUsable, stealsFromShell, type ActionId, type Changed } from "../shortcuts";

  const show = (combo: string) => (combo ? combo.split("+").join(" + ").replace("Escape", "Esc") : "Not set");
  const nameOf = (id: ActionId) => ACTIONS.find((a) => a.id === id)!.name;

  const changed = $derived(app.settings.shortcuts);
  let query = $state("");
  /** The shortcut that waits for new keys. */
  let waiting = $state<ActionId | null>(null);
  let message = $state("");
  /** New keys that another action already has. */
  let taken = $state.raw<{ id: ActionId; other: ActionId; combo: string } | null>(null);

  const q = $derived(query.trim().toLowerCase());
  const matches = $derived(ACTIONS.filter((a) => `${a.name} ${comboFor(changed, a.id)} ${show(comboFor(changed, a.id))}`.toLowerCase().includes(q)));
  const groups = $derived([...new Set(matches.map((a) => a.group))].map((name) => ({ name, rows: matches.filter((a) => a.group === name) })));

  $effect(() => {
    app.capturing = waiting !== null;
    return () => (app.capturing = false);
  });

  // Only keys that are set are in there.
  const save = (keys: Changed) => app.set({ shortcuts: keys as Settings["shortcuts"] });

  function clear() {
    message = "";
    taken = null;
  }

  function set(id: ActionId, combo: string) {
    clear();
    const other = clash(changed, id, combo);
    if (other) {
      taken = { id, other, combo };
      message = `${show(combo)} already does “${nameOf(other)}”.`;
      return;
    }
    save(assign(changed, id, combo));
    if (combo !== ACTIONS.find((a) => a.id === id)!.combo && stealsFromShell(combo))
      message = `${show(combo)} now belongs to TermShare, so programs in your shell no longer receive it.`;
  }

  function move() {
    const { id, other, combo } = taken!;
    save(assign(assign(changed, other, ""), id, combo));
    clear();
  }

  function keys(e: KeyboardEvent, id: ActionId) {
    if (waiting !== id) return;
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
    // Tab alone still moves on, so nobody gets stuck here.
    if (plain && e.key === "Tab") return void (waiting = null);
    e.preventDefault();
    e.stopPropagation();
    const combo = comboOf(e);
    if (!combo) return;
    waiting = null;
    if (plain && !e.shiftKey && e.key === "Escape") return;
    if (plain && !e.shiftKey && (e.key === "Backspace" || e.key === "Delete")) return set(id, "");
    if (!isUsable(combo)) {
      waiting = id;
      message = `${show(combo)} is needed for typing. Use Ctrl or Alt with it, or a function key.`;
      return;
    }
    set(id, combo);
  }
</script>

<div class="head">
  <h1>Shortcuts</h1>
  <input class="field" aria-label="Search shortcuts" placeholder="Search by action or key" spellcheck="false" bind:value={query} />
  <button class="btn tall" disabled={!Object.keys(changed).length} onclick={() => (clear(), app.set({ shortcuts: {} }))}>Reset all</button>
</div>
<p class="mut">Select a shortcut, then press the new keys. Esc cancels and Backspace removes it.</p>
{#if message}
  <div class="message" role="status">
    <span>{message}</span>
    {#if taken}<button class="btn solid tall" onclick={move}>Move it here</button>{/if}
    <button class="btn tall" onclick={clear}>{taken ? "Keep as it was" : "OK"}</button>
  </div>
{/if}

{#each groups as g (g.name)}
  <section>
    <h2>{g.name}</h2>
    {#each g.rows as a (a.id)}
      {const combo = $derived(comboFor(changed, a.id))}
      {const on = $derived(waiting === a.id)}
      <div class="line">
        <span class="name">{a.name}</span>
        <span class="keys">
          <button
            class={["h key", { on, unset: !combo }]}
            aria-label="Change shortcut for {a.name}, now {show(combo)}"
            onclick={() => (clear(), (waiting = a.id))}
            onkeydown={(e) => keys(e, a.id)}
            onkeyup={(e) => e.preventDefault()}
            onblur={() => on && (waiting = null)}
          >{on ? "Press keys" : show(combo)}</button>
        </span>
        <span class="reset">{#if a.id in changed}<button class="link mut" aria-label="Reset shortcut for {a.name}" onclick={() => set(a.id, a.combo)}>Reset</button>{/if}</span>
      </div>
    {/each}
  </section>
{:else}
  <p class="mut">No shortcut matches.</p>
{/each}

<style>
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  h1 { flex: 1; }
  .head .field { width: 230px; }
  section { display: flex; flex-direction: column; }
  section h2 { margin-bottom: 4px; }
  .message { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; padding: 10px 14px; border: 1px solid var(--ask); border-radius: 8px; background: var(--side); }
  .message span { flex: 1; min-width: 220px; }
  .line { display: flex; align-items: center; gap: 12px; min-height: 36px; border-bottom: 1px solid var(--line); }
  .name { flex: 1 1 0; min-width: 0; }
  .keys { width: 220px; flex: none; }
  .key { min-width: 168px; height: 28px; padding: 0 11px; border: 1px solid var(--line); border-radius: 6px; background: var(--side); font: 500 12px var(--mono); }
  .key.on { border-color: var(--agent); color: var(--agent); }
  .key.unset:not(.on) { color: var(--mut); }
  .reset { width: 44px; flex: none; text-align: right; }
</style>
