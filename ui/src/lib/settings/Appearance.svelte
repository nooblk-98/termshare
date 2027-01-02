<script lang="ts">
  import { app } from "../app.svelte";
  import type { CursorStyle } from "../bindings/CursorStyle";
  import type { Side } from "../bindings/Side";
  import { AGENT_COLORS, APP_THEMES, fontStack, TERMINAL_FONTS, TERMINAL_THEMES, terminalColors, tokens } from "../theme";
  import Segmented from "../ui/Segmented.svelte";
  import { settingsApi } from "./api";

  /** Narrower than this the preview goes under the choices. */
  const WIDE = 1180;
  const sides: [Side, string][] = [["left", "Left"], ["right", "Right"], ["hidden", "Hidden"]];
  const cursors: [CursorStyle, string][] = [["block", "Block"], ["bar", "Bar"], ["underline", "Underline"]];

  const s = $derived(app.settings);
  const wide = $derived(app.width - (app.hostsShown ? 250 : 0) >= WIDE);
  const own = $derived(s.terminal_themes);
  const colors = $derived(terminalColors(s.theme, app.tokens, own));
  const terms = $derived([{ id: "app", name: "Same as app" }, ...TERMINAL_THEMES, ...own]);
  const known = $derived(terms.some((t) => t.id === s.theme) ? s.theme : "app");
  const appTheme = $derived(APP_THEMES.some((t) => t.id === s.app_theme) ? s.app_theme : APP_THEMES[0]!.id);
  let files = $state<HTMLInputElement>();

  async function load(input: HTMLInputElement) {
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) return app.say("This file is too large for a theme.");
    const id = await app.do(settingsApi.importTheme(await file.text(), file.name.replace(/\.[^.]*$/, "")));
    if (id === undefined) return;
    app.set({ theme: id });
    app.say("Theme added");
  }
</script>

{#snippet preview()}
  {const noHosts = $derived(s.hosts_side === "hidden")}
  <h2>Preview</h2>
  <div class={["window", { side: s.tabs_on_side }]} aria-hidden="true">
    <div class="tabs"><span class="on" style:background={colors.bg} style:color={colors.fg}>web-01</span><span>db-primary</span></div>
    <div class="cols">
      {#if !noHosts}<div class="hosts" style:order={s.hosts_side === "right" ? 5 : 1}>web-01<br />web-02<br />db-primary</div>{/if}
      {#if s.panel_side !== "hidden"}<div class="panel" style:order={s.panel_side === "right" ? 4 : 2}>Access<br /><span class="ok">✓ Allow</span><br /><span class="ask">? Prompt</span></div>{/if}
      <div class={["term", { compact: s.compact }]} style:background={colors.bg} style:color={colors.fg} style:font-family={fontStack(s.font_family)} style:font-size="{s.font_size}px" style:line-height={s.line_spacing}>
        <div><span style:color={colors.palette[2]}>web-01:~$</span> df -h /</div>
        <div>/dev/sda1  40G  31G  78%</div>
        <div><span style:color={app.tokens.agent}>claude</span> tail api.log</div>
        <div style:color={colors.palette[1]}>ERROR heap out of memory</div>
        <div style:color={colors.palette[3]}>WARN restarting worker</div>
        <div><span style:color={colors.palette[2]}>web-01:~$</span> <span class={["cursor", s.cursor_style]} style:--cursor={colors.cursor}></span></div>
      </div>
    </div>
  </div>
  <p class="mut">Any host can use its own terminal theme, so a production server never looks like a test one. Set it in the host's details.</p>
{/snippet}

<main class="page">
  <div class="page-body">
    <div class="head">
      <h1>Appearance</h1>
      <input bind:this={files} type="file" accept=".json,.itermcolors" hidden onchange={(e) => load(e.currentTarget)} />
      <button class="btn tall" title="A Windows Terminal (.json) or iTerm2 (.itermcolors) theme" onclick={() => files?.click()}>Import theme</button>
      <button class="btn tall" onclick={() => app.do(settingsApi.resetAppearance())}>Reset</button>
    </div>

    <section>
      <h2>App theme</h2>
      <div class="cards">
        {#each APP_THEMES as t (t.id)}
          {const look = $derived(tokens(t.id, s.agent_color))}
          <button class="card app" aria-pressed={appTheme === t.id} style:background={look.bg} style:color={look.fg} onclick={() => app.set({ app_theme: t.id })}>
            <span class="mini" aria-hidden="true" style:border-color={look.line}>
              <span style:background={look.side}></span>
              <span style:background={look.term}><i style:background={look.fg}></i><i style:background={look.agent}></i></span>
            </span>
            <span class="label">{t.name}</span>
          </button>
        {/each}
      </div>
    </section>

    <section>
      <h2>Terminal theme</h2>
      <div class="cards">
        {#each terms as t (t.id)}
          {const look = $derived(terminalColors(t.id, app.tokens, own))}
          <div class="holder">
            <button class="card term" aria-pressed={known === t.id} style:background={look.bg} style:color={look.fg} onclick={() => app.set({ theme: t.id })}>
              <span class="sample">~$ ls</span>
              <span class="dots" aria-hidden="true">{#each [1, 2, 3, 4] as i}<i style:background={look.palette[i]}></i>{/each}</span>
              <span class="cut name" title={t.name}>{t.name}</span>
            </button>
            {#if own.some((o) => o.id === t.id)}
              <button class="remove" style:color={look.fg} aria-label="Remove the theme {t.name}" title="Remove this theme" onclick={() => app.do(settingsApi.removeTheme(t.id))}>✕</button>
            {/if}
          </div>
        {/each}
      </div>
    </section>

    <div class="columns">
      <section>
        <h2>Terminal text</h2>
        <div class="setting">
          <label class="grow" for="font">Font</label>
          <select id="font" class="field" value={s.font_family} onchange={(e) => app.set({ font_family: e.currentTarget.value })}>
            {#each TERMINAL_FONTS as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
          </select>
        </div>
        <div class="setting">
          <label class="grow" for="size">Size</label>
          <input id="size" type="range" min="11" max="20" value={s.font_size} oninput={(e) => app.set({ font_size: +e.currentTarget.value })} />
          <output>{s.font_size}</output>
        </div>
        <div class="setting">
          <label class="grow" for="spacing">Line spacing</label>
          <input id="spacing" type="range" min="1.2" max="2" step="0.05" value={s.line_spacing} oninput={(e) => app.set({ line_spacing: +e.currentTarget.value })} />
          <output>{s.line_spacing.toFixed(2)}</output>
        </div>
        <div class="setting"><span class="grow">Cursor</span><Segmented label="Cursor" value={s.cursor_style} options={cursors} change={(v) => app.set({ cursor_style: v })} /></div>
      </section>
      <section>
        <h2>Layout</h2>
        <div class="setting"><span class="grow">Hosts sidebar</span><Segmented label="Hosts sidebar" value={s.hosts_side} options={sides} change={(v) => app.set({ hosts_side: v, hosts_collapsed: false })} /></div>
        <div class="setting"><span class="grow">Session panel</span><Segmented label="Session panel" value={s.panel_side} options={sides} change={(v) => app.set({ panel_side: v, panel_collapsed: false })} /></div>
        <div class="setting"><span class="grow">Session tabs</span><Segmented label="Session tabs" value={s.tabs_on_side ? "side" : "top"} options={[["top", "Top"], ["side", "Side"]]} change={(v) => app.set({ tabs_on_side: v === "side" })} /></div>
        <div class="setting"><span class="grow">Density</span><Segmented label="Density" value={s.compact ? "compact" : "roomy"} options={[["compact", "Compact"], ["roomy", "Comfortable"]]} change={(v) => app.set({ compact: v === "compact" })} /></div>
      </section>
      <section>
        <h2>Agent color</h2>
        <p class="mut">Marks everything an agent does: its tab, its name and its commands.</p>
        <div class="swatches">
          {#each AGENT_COLORS as a (a.id)}
            <button aria-label={a.name} title={a.name} aria-pressed={s.agent_color === a.id} style:background={app.tokens.dark ? a.dark : a.light} onclick={() => app.set({ agent_color: a.id })}></button>
          {/each}
        </div>
      </section>
    </div>

    {#if !wide}<section class="under">{@render preview()}</section>{/if}
  </div>
</main>
{#if wide}<aside aria-label="Preview">{@render preview()}</aside>{/if}

<style>
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  h1 { flex: 1; }
  section { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 10px; }
  .card { width: 100%; border: 2px solid var(--line); border-radius: 9px; transition: border-color 90ms; }
  .card[aria-pressed="true"] { border-color: var(--agent); }
  .app { padding: 6px; }
  .mini { display: flex; height: 56px; overflow: hidden; border: 1px solid; border-radius: 5px; }
  .mini > :first-child { width: 26%; }
  .mini > :last-child { flex: 1; display: flex; flex-direction: column; gap: 6px; padding: 9px; }
  .mini i { height: 4px; border-radius: 2px; width: 70%; }
  .mini i + i { width: 48%; }
  .label { display: block; padding: 7px 4px 2px; font-weight: 500; }
  .holder { position: relative; min-width: 0; }
  .term.card { padding: 11px 12px; }
  .sample { display: block; font: 400 12px var(--mono); }
  .dots { display: flex; gap: 5px; padding: 9px 0; }
  .dots i { width: 10px; height: 10px; border-radius: 50%; }
  .name { display: block; font-weight: 500; }
  .remove { position: absolute; top: 6px; right: 6px; width: 24px; height: 24px; display: grid; place-items: center; border-radius: 5px; opacity: 0.7; }
  .remove:hover { opacity: 1; background: var(--raise); color: var(--fg) !important; }
  .columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(300px, 100%), 1fr)); gap: 32px; }
  .columns section { gap: 8px; }
  select { width: 180px; }
  .setting select { height: 32px; }
  input[type="range"] { width: 138px; accent-color: var(--agent); }
  output { width: 34px; text-align: right; }
  .swatches { display: flex; gap: 10px; }
  .swatches button { width: 36px; height: 36px; border: 3px solid var(--bg); border-radius: 10px; }
  .swatches [aria-pressed="true"] { box-shadow: 0 0 0 2px var(--fg); }

  aside { width: 400px; flex: none; display: flex; flex-direction: column; gap: 12px; padding: 20px; overflow: auto; background: var(--side); border-left: 1px solid var(--line); }
  .under { gap: 12px; }
  .window { display: flex; flex-direction: column; flex: none; height: 330px; overflow: hidden; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); }
  .window.side { flex-direction: row; }
  .tabs { display: flex; flex: none; gap: 2px; padding: 6px; font-size: 12px; color: var(--mut); }
  .side .tabs { flex-direction: column; }
  .tabs span { padding: 5px 10px; border-radius: 6px; white-space: nowrap; }
  .tabs .on { font-weight: 500; }
  .cols { flex: 1; display: flex; min-width: 0; min-height: 0; }
  .hosts, .panel { flex: none; overflow: hidden; padding: 10px 8px; font-size: 11px; line-height: 2; white-space: nowrap; background: var(--side); color: var(--mut); }
  .hosts { width: 78px; }
  .panel { width: 66px; }
  .ok { color: var(--ok); }
  .ask { color: var(--ask); }
  .cols .term { order: 3; flex: 1; min-width: 0; overflow: hidden; display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; white-space: pre; }
  .cols .term.compact { padding: 8px 10px; gap: 4px; }
  .cursor { display: inline-block; vertical-align: -2px; width: 0.6em; height: 1.2em; background: var(--cursor); }
  .cursor.bar { width: 2px; }
  .cursor.underline { height: 2px; }
</style>
