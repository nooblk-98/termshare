<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import { covered } from "../connect/state.svelte";
  import { SessionTerminal, type Look } from "../terminal";
  import { terminalColors } from "../theme";
  import SearchBar from "./SearchBar.svelte";

  /** `active`: this one takes the search bar and the keys. */
  let { s, visible, active }: { s: SessionView; visible: boolean; active: boolean } = $props();
  const theme = $derived(app.settings.library.hosts.find((h) => h.id === s.host)?.terminal_theme ?? app.settings.theme);
  const look = $derived<Look>({
    colors: terminalColors(theme, app.tokens, app.settings.terminal_themes),
    font: app.settings.font_family,
    size: app.settings.font_size,
    spacing: app.settings.line_spacing,
    cursor: app.settings.cursor_style,
    agent: app.tokens.agent,
  });
  let terminal = $state.raw<SessionTerminal>();

  function mount(el: HTMLElement) {
    // The font must be there before the size of a letter is measured.
    let gone = false;
    const id = s.id;
    let t: SessionTerminal | undefined;
    void document.fonts.load(`${app.settings.font_size}px "JetBrains Mono"`).finally(() => {
      if (gone) return;
      t = terminal = new SessionTerminal(id, el, look);
      app.terminals.set(id, t);
      if (app.selected === id && !app.dialog) t.focus();
    });
    const sizes = new ResizeObserver(() => t?.fit());
    sizes.observe(el);
    return () => {
      gone = true;
      sizes.disconnect();
      app.terminals.delete(id);
      t?.dispose();
    };
  }
  $effect(() => terminal?.apply(look));
  $effect(() => terminal?.setVisible(visible));

  function menu(e: MouseEvent) {
    e.preventDefault();
    // As in the Windows console: copy what is selected, otherwise paste.
    if (!terminal?.copy()) void terminal?.paste();
  }
</script>

<div class={["pane", { visible, compact: app.settings.compact }]} style:background={look.colors.bg}>
  {#if visible && active && app.searching && terminal}<SearchBar {terminal} />{/if}
  <div class={["box", { gone: !s.alive || s.connection?.phase === "retrying" }]} inert={covered(s)} role="presentation" oncontextmenu={menu}><div class="term" {@attach (el) => untrack(() => mount(el))}></div></div>
</div>

<style>
  .pane { position: absolute; inset: 0; display: flex; flex-direction: column; visibility: hidden; }
  .visible { visibility: visible; }
  .box { flex: 1 1 0; min-height: 0; padding: 14px 4px 8px 18px; transition: opacity 250ms; }
  .compact .box { padding: 8px 2px 4px 10px; }
  .gone { opacity: 0.55; }
  .term { height: 100%; }
  .term :global(.xterm-scrollable-element > .scrollbar > .slider) { border-radius: 5px; }
</style>
