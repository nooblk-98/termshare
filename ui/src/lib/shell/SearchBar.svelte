<script lang="ts">
  import { app } from "../app.svelte";
  import type { SessionTerminal } from "../terminal";
  import Icon from "../ui/Icon.svelte";

  let { terminal }: { terminal: SessionTerminal } = $props();
  let text = $state("");
  let found = $state({ at: -1, count: 0 });

  $effect(() => {
    const sub = terminal.onMatches((at, count) => (found = { at, count }));
    return () => (sub.dispose(), terminal.endSearch());
  });
  function find(back: boolean) {
    if (text) terminal.find(text, back);
    else terminal.endSearch(), (found = { at: -1, count: 0 });
  }
  function close() {
    app.searching = false;
    app.focusTerminal();
  }
  function keys(e: KeyboardEvent) {
    if (e.key === "Escape") close();
    else if (e.key === "Enter") find(!e.shiftKey);
  }
</script>

<div class="bar" role="search">
  <input class="field" aria-label="Search the terminal" placeholder="Search the terminal" spellcheck="false" bind:value={text} oninput={() => find(true)} onkeydown={keys} {@attach (el) => el.focus()} />
  <span class="note" role="status">{!text ? "" : found.count ? `${found.at + 1} of ${found.count}` : "No matches"}</span>
  <button class="h icon" aria-label="Older match" title="Older match (Enter)" onclick={() => find(true)}><Icon name="up" /></button>
  <button class="h icon" aria-label="Newer match" title="Newer match (Shift+Enter)" onclick={() => find(false)}><Icon name="down" /></button>
  <button class="h icon" aria-label="Close search" onclick={close}><Icon name="close" /></button>
</div>

<style>
  .bar { height: 44px; flex: none; display: flex; align-items: center; gap: 6px; padding: 0 12px; background: var(--side); border-bottom: 1px solid var(--line); }
  .field { max-width: 380px; }
  .note { min-width: 76px; padding-left: 6px; }
  .icon { width: 30px; height: 30px; }
</style>
