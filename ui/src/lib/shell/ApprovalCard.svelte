<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Approval } from "../bindings/Approval";
  import { comboFor } from "../shortcuts";
  import { clock, sentence } from "../text";

  let { a, more = 0 }: { a: Approval; more?: number } = $props();
  const place = $derived(app.live.sessions.find((s) => s.id === a.session)?.name);
  let edit = $state<string | null>(null);

  function shown() {
    const id = a.id;
    app.shownAt.set(id, performance.now());
    return () => app.shownAt.delete(id);
  }
  function send(e: SubmitEvent) {
    e.preventDefault();
    if (edit?.trim()) void app.do(api.answer(a.id, { kind: "edited", text: edit.trim() }));
  }
  function cancel() {
    edit = null;
    app.focusTerminal();
  }
  function focus(el: HTMLTextAreaElement) {
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }
  function keys(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    if (e.key === "Escape") cancel();
    else if (e.key === "Enter" && !e.shiftKey) e.preventDefault(), e.currentTarget.form?.requestSubmit();
  }
</script>

<form class={["card", { danger: a.danger !== null }]} aria-label="Approval needed" onsubmit={send} {@attach shown}>
  <div class="what">
    <div class="head"><strong role="status">{a.agent} wants to {a.editable ? "run" : "do"} this{place ? ` on ${place}` : ""}</strong><span class="mut">{more ? `${more} more after this · ` : ""}Waiting {clock(app.clock - a.since)}</span></div>
    {#if edit === null}
      <code class="pick">{a.what}</code>
    {:else}
      <textarea class="mono" aria-label="Command" rows={Math.min(6, edit.split("\n").length)} spellcheck="false" bind:value={edit} onkeydown={keys} {@attach focus}></textarea>
    {/if}
    <div class="mut">
      {#if a.danger}<span class="why">{sentence(a.danger)}.</span>{/if}
      {#if a.profile}
        Your <button type="button" class="link" onclick={() => (app.route = "profiles")}>{a.profile} profile</button>
        {#if a.rule}asks for anything matching <span class="mono rule">{a.rule}</span>{:else if a.editable}asks when no rule matches a command.{:else}asks before this.{/if}
      {:else}This always needs your answer.{/if}
    </div>
  </div>
  <div class="acts">
    {#if edit !== null}
      <button class="btn solid tall" disabled={!edit.trim()}>Run this instead</button>
      <button type="button" class="btn tall" onclick={cancel}>Cancel</button>
    {:else}
      <button type="button" class="btn solid tall" onclick={() => app.answer(a, true)}>Allow once {#if a.session !== null}<kbd>{comboFor(app.settings.shortcuts, "allow")}</kbd>{/if}</button>
      {#if a.session !== null && a.editable && a.danger === null}<button type="button" class="btn tall" onclick={() => app.do(api.answer(a.id, { kind: "session" }))}>Allow for this session</button>{/if}
      {#if a.editable}<button type="button" class="btn tall" onclick={() => (edit = a.what)}>Edit command</button>{/if}
      <span class="grow"></span>
      <button type="button" class="btn tall danger" onclick={() => app.answer(a, false)}>Deny {#if a.session !== null}<kbd class="mut">{comboFor(app.settings.shortcuts, "deny")}</kbd>{/if}</button>
    {/if}
  </div>
</form>

<style>
  .card { flex: none; border-radius: 10px; border: 1px solid var(--ask); background: var(--side); animation: rise 180ms var(--ease); }
  .card.danger { border-color: var(--no); }
  .what { padding: 14px 16px 12px; display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; justify-content: space-between; gap: 16px; }
  .head span { white-space: nowrap; font-variant-numeric: tabular-nums; }
  strong { font-weight: 600; overflow-wrap: anywhere; }
  code, textarea { font: 500 15px/1.5 var(--mono); padding: 10px 12px; border-radius: 6px; background: var(--term); }
  code { max-height: 150px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; }
  textarea { width: 100%; border: 1px solid var(--line); color: inherit; resize: none; }
  .why { color: var(--no); font-weight: 500; }
  .link, .rule { color: var(--fg); }
  .acts { padding: 10px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; border-top: 1px solid var(--line); }
  @keyframes rise { from { opacity: 0; transform: translateY(14px); } }
</style>
