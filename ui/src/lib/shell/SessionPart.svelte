<script lang="ts">
  // One session in the workspace: its terminal or Agent view, and the approval that waits
  // here. In a split there is one beside the other, each with its own title row.
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import Connect from "../connect/Connect.svelte";
  import Lost from "../connect/Lost.svelte";
  import SaveOffer from "../connect/SaveOffer.svelte";
  import { status } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";
  import AgentView from "./AgentView.svelte";
  import ApprovalCard from "./ApprovalCard.svelte";
  import TerminalPane from "./TerminalPane.svelte";
  import ViewSwitch from "./ViewSwitch.svelte";
  import { addToSplit, leaveSplit, MOST, viewOf, views } from "./views.svelte";

  let { s, width }: { s: SessionView; /** Width of the whole workspace. */ width: number } = $props();
  const at = $derived(app.shown.indexOf(s.id));
  const visible = $derived(at >= 0 && app.route === "sessions");
  const split = $derived(at >= 0 && app.shown.length > 1);
  const active = $derived(app.selected === s.id);
  const agents = $derived(app.agentsIn(s));
  const waiting = $derived(app.cards.filter((a) => a.session === s.id));
  const weight = (id: number) => views.weights[id] ?? 1;

  // A card must not resize the terminal: Windows would send the whole screen again, into the
  // output of the command the agent runs next. The terminal keeps its size, and moves up as
  // far as is needed to keep the cursor above the card.
  let shownHeight = $state(0);
  let cardHeight = $state(0);
  const covered = $derived(visible ? cardHeight : 0);
  const link = $derived(status(s));
  /** From the top of the pane to the top of the terminal itself. */
  const EDGE = 14;
  const lift = $derived.by(() => {
    void app.clock;
    return covered ? Math.max(0, Math.min(covered, (app.terminals.get(s.id)?.cursorBottom() ?? 0) + EDGE + 8 - shownHeight)) : 0;
  });

  function activate(e: Event) {
    // Moving a border does not pick the part it belongs to.
    if (split && !active && !(e.target as Element).matches(".sizer")) (app.selected = s.id), (app.searching = false);
  }
  function addMenu(e: MouseEvent & { currentTarget: HTMLElement }) {
    const r = e.currentTarget.getBoundingClientRect();
    const more = app.order.filter((id) => !app.split.includes(id));
    app.menu = {
      x: r.right - 220,
      y: r.bottom + 4,
      items: [
        ...more.map((id) => ({ label: app.live.sessions.find((x) => x.id === id)!.name, run: () => addToSplit(id) })),
        { label: "New local shell", run: () => void app.do(api.openShell()).then((id) => id !== undefined && addToSplit(id)) },
      ],
    };
  }

  /** Move the border with the part on the left by `px`. */
  function shift(part: HTMLElement, px: number) {
    const left = app.shown[at - 1]!;
    const before = app.shown.reduce((sum, id) => sum + weight(id), 0);
    const perPixel = before / width;
    const [a, b] = [weight(left), weight(s.id)];
    const least = Math.min(220 * perPixel, (a + b) / 2);
    const next = Math.max(least, Math.min(a + b - least, a + px * perPixel));
    views.weights[left] = next;
    views.weights[s.id] = a + b - next;
    part.focus();
  }
  function drag(e: PointerEvent & { currentTarget: HTMLElement }) {
    const el = e.currentTarget;
    let x = e.clientX;
    el.setPointerCapture(e.pointerId);
    el.onpointermove = (m) => (shift(el, m.clientX - x), (x = m.clientX));
    el.onlostpointercapture = () => (el.onpointermove = null);
    e.preventDefault();
  }
  function nudge(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    const by = e.key === "ArrowLeft" ? -40 : e.key === "ArrowRight" ? 40 : 0;
    if (by) (e.preventDefault(), shift(e.currentTarget, by));
  }
</script>

<section
  class={["part", { visible: at >= 0, split, active }]}
  aria-label={s.name}
  style:order={at}
  style:flex-grow={weight(s.id)}
  onpointerdown={activate}
  onfocusin={activate}
>
  {#if split}
    {#if at > 0}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (a separator that can be moved) -->
      <div class="sizer" role="separator" aria-orientation="vertical" aria-label="Resize {s.name}" aria-valuenow={Math.round((weight(s.id) / app.shown.reduce((n, id) => n + weight(id), 0)) * 100)} tabindex="0" onpointerdown={drag} onkeydown={nudge}></div>
    {/if}
    <header>
      <h2 class="cut" title={s.address ?? s.name}>{s.address ?? s.name}</h2>
      <button class="profile cut" title="Agent access" onclick={(e) => (activate(e), (app.panelLog = false), app.togglePanel(true))}>{s.profile}</button>
      <span class="grow"></span>
      {#if link.bad || (s.connection && s.connection.phase !== "ready")}<span class={["cut", link.bad ? "no" : "mut"]}>{link.text}</span>{/if}
      {#if agents[0]}
        <span class="agent cut" title="{agents[0].name}: {app.agentState(s)}"><span class="mark"></span><span class="cut">{agents[0].name}</span></span>
        <ViewSwitch {s} />
      {/if}
      {#if active && app.split.length < MOST && width / (app.split.length + 1) >= 240}
        <button class="h icon tool" aria-label="Add a session beside" title="Add a session beside" onclick={addMenu}><Icon name="plus" /></button>
      {/if}
      <button class="h icon tool" aria-label="Take {s.name} out of the split view" title="Take out of the split view" onclick={() => leaveSplit(s.id)}><Icon name="close" /></button>
    </header>
  {/if}

  <div class="screen" bind:clientHeight={shownHeight}>
    <div class="full" style:top="{-lift}px" style:bottom="{lift - covered}px"><TerminalPane {s} {visible} {active} /></div>
    {#if visible && viewOf(s) === "agent"}<AgentView {s} />{/if}
    {#if visible}<Connect {s} {active} />{/if}
  </div>

  {#if visible}
    <div class="cards" bind:offsetHeight={cardHeight}>
      <Lost {s} />
      <SaveOffer {s} />
      {#if waiting[0]}{#key waiting[0].id}<ApprovalCard a={waiting[0]} more={waiting.length - 1} compact={split} keys={waiting[0].id === app.cards[0]?.id} />{/key}{/if}
    </div>
  {/if}
</section>

<style>
  .part { position: absolute; inset: 0; display: flex; flex-direction: column; visibility: hidden; min-width: 0; }
  .visible { position: relative; inset: auto; flex-basis: 0; visibility: visible; }
  .split { border-left: 1px solid var(--line); margin-left: -1px; container-type: inline-size; }
  .sizer { position: absolute; z-index: 4; top: 0; bottom: 0; left: -4px; width: 8px; cursor: col-resize; touch-action: none; }
  .sizer:hover, .sizer:focus-visible { background: color-mix(in srgb, var(--agent) 45%, transparent); }
  header { height: 40px; flex: none; display: flex; align-items: center; gap: 10px; padding: 0 8px 0 16px; border-bottom: 1px solid var(--line); white-space: nowrap; color: var(--mut); }
  .active header { box-shadow: inset 0 2px 0 var(--fg); color: var(--fg); }
  h2 { font: 500 13px var(--mono); min-width: 40px; }
  .profile { color: var(--mut); }
  .profile:hover { color: var(--fg); }
  .no { color: var(--no); }
  .agent { display: flex; align-items: center; gap: 7px; }
  .mark { width: 8px; height: 8px; flex: none; border-radius: 2px; background: var(--agent); }
  .tool { width: 26px; height: 26px; }
  .screen { position: relative; flex: 1 1 0; min-height: 60px; overflow: hidden; }
  .full { position: absolute; left: 0; right: 0; }
  .cards { padding: 0 16px 16px; display: flex; flex-direction: column; gap: 8px; min-height: 0; overflow: auto; }
  .cards:empty { display: none; }
  .split .cards { padding: 0 10px 10px; flex: 0 1 auto; }
  @container (max-width: 520px) {
    header { gap: 6px; padding-left: 10px; }
    .agent > .cut { display: none; }
  }
  @container (max-width: 420px) {
    .profile, .agent { display: none; }
    header :global([role="group"] button) { padding: 0 7px; }
  }
</style>
