<script lang="ts">
  // Opening and closing scenes over the whole window, the "update ready" card, and
  // where a click on a notification leads.
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, tick, untrack } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Goto } from "../bindings/Goto";
  import type { Interrupted } from "../bindings/Interrupted";
  import type { LaunchView } from "../bindings/LaunchView";
  import Icon from "../ui/Icon.svelte";
  import { launchApi } from "./api";
  import { question } from "./closing";
  import Scene from "./Scene.svelte";
  import { askClose, closing, crashed, damaged, portTaken, starting, updating, welcome, type Scene as Def } from "./scenes";
  import { updates } from "./updates.svelte";

  type Kind = "start" | "first" | "crash" | "damaged" | "port" | "update" | "ask" | "closing";
  const win = getCurrentWindow();

  /** "boot" covers the window until the first scene is chosen. */
  let stage = $state.raw<{ kind: Kind; def: Def; n: number } | "boot" | null>("boot");
  let player = $state<Scene>();
  let count = 0;
  let portSeen = false;

  const show = (kind: Kind, def: Def) => (stage = { kind, def, n: ++count });
  function close() {
    stage = null;
    updates.watching = false;
    void tick().then(() => app.focusTerminal());
  }

  const hosts = () => app.settings.library.hosts.length;

  function welcomed(then: () => void) {
    app.set({ welcomed: true });
    close();
    then();
  }

  function first() {
    show("first", welcome([
      { label: "Add a host", run: () => welcomed(() => app.addHost()) },
      { label: "Import from SSH config", run: () => welcomed(() => (app.route = "hosts")) },
      { label: app.windows ? "Open PowerShell" : "Open a terminal", run: () => welcomed(() => void app.open(api.openShell())) },
    ]));
  }

  function broken(state: LaunchView) {
    const { detail, copy_from } = state.damage!;
    const use = (copy: boolean) => async () => {
      if ((await app.do(launchApi.replaceSettings(copy))) === undefined) return;
      return copy ? "go" : "fresh";
    };
    const day = copy_from === null ? "" : dayOf(copy_from);
    show("damaged", damaged(
      hosts(),
      app.live.sessions.length,
      copy_from === null
        ? "The file is damaged, and nothing has been deleted. A copy of it is kept beside it."
        : `The file is damaged, and nothing has been deleted. You can go back to the copy from ${day} at ${new Date(copy_from).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}, with your hosts and rules.`,
      detail,
      [...(copy_from === null ? [] : [{ label: `Use ${day}’s copy`, run: use(true) }]), { label: "Start with defaults", run: use(false) }],
    ));
  }

  /** "today", "yesterday", or a date such as "3 January". */
  function dayOf(ms: number) {
    const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 86_400_000);
    return days === 0 ? "today" : days === 1 ? "yesterday" : new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "long" });
  }

  function afterCrash(state: LaunchView) {
    const answer = (yes: boolean) => async () => {
      await app.do(launchApi.reopenSessions(yes));
      return yes ? "go" : "fresh";
    };
    show("crash", crashed(hosts(), state.reopen, state.log, [
      { label: state.reopen === 1 ? "Reopen the session" : `Reopen ${state.reopen} sessions`, run: answer(true) },
      { label: "Start fresh", run: answer(false) },
    ]));
  }

  async function portProblem(server: string) {
    portSeen = true;
    const port = Number(/127\.0\.0\.1:(\d+)/.exec(server)?.[1] ?? app.settings.port);
    const next = await app.do(launchApi.suggestPort());
    const use = next
      ? [{
          label: `Use port ${next}`,
          run: async () => {
            if ((await app.do(launchApi.usePort(next))) === undefined) return;
            portSeen = false;
            return "go" as const;
          },
        }]
      : [];
    show("port", portTaken(hosts(), app.live.sessions.length, port, server.replace("FAILED to open ", "bind "), [...use, { label: "Continue without agents", run: () => "skip" }]));
  }

  async function begin() {
    const state = await app.do(launchApi.state());
    // A test instance that asks for a screen goes straight to it.
    const straight = !!app.screen && app.screen !== "launch";
    if (app.screen === "launch") app.route = "sessions";
    if (state?.damage) broken(state);
    else if (state?.reopen) afterCrash(state);
    else if (!app.settings.welcomed && !straight) first();
    else if (!straight) show("start", starting(hosts(), app.live.sessions.length));
    else stage = null;
    if (app.crashed && !state?.damage && !state?.reopen) app.say("TermShare closed unexpectedly last time.");
  }

  // The agent server may fail at any moment of the start.
  $effect(() => {
    const server = app.live.server;
    if (!server.startsWith("FAILED") || portSeen || stage === "boot") return;
    if (!stage || stage.kind === "start") void untrack(() => portProblem(server));
  });

  // The user asked to install an update.
  $effect(() => {
    if (!updates.watching || stage) return;
    untrack(() => {
      const { version, size } = updates.view;
      show("update", updating(version, size / 1e6, [
        { label: "Continue", run: close },
        { label: "What’s new", run: () => (void app.do(launchApi.openProject(version)), close()) },
      ]));
    });
  });
  const progress = $derived.by(() => {
    if (stage === "boot" || stage?.kind !== "update") return undefined;
    const { step, done, size } = updates.view;
    const at = step === "installed" ? 3 : step === "installing" ? 2 : step === "verifying" ? 1 : 0;
    return { step: at, part: size ? done / size : 0 };
  });
  $effect(() => {
    if (updates.watching && updates.view.step === "failed") {
      untrack(() => {
        app.say(updates.view.error);
        close();
      });
    }
  });

  async function ask(n: number, cut: Interrupted) {
    const { said, text } = question(cut, Date.now());
    show("ask", askClose(said, text, [
      { label: "Keep running in background", run: () => (close(), void app.do(launchApi.keepRunning())) },
      { label: "Close anyway", run: () => void app.do(launchApi.closeAnyway()) },
      { label: "Cancel", run: close },
    ]));
    await tick();
    void launchApi.closeQuestionShown(n);
  }

  function goto({ session, profiles }: Goto) {
    if (stage && stage !== "boot" && stage.kind === "start") close();
    const waiting = app.live.approvals[0]?.session;
    if (profiles) app.route = "profiles";
    else if (session !== null) app.show(session);
    else if (waiting != null) app.show(waiting);
  }

  function skip(e: Event) {
    if (stage === "boot" || !stage || (stage.kind !== "start" && stage.kind !== "first")) return;
    if (e instanceof KeyboardEvent && e.key === "Tab") return;
    if (e.target instanceof Element && e.target.closest("button, header, details")) return;
    e.preventDefault();
    if (stage.kind === "start") close();
    else player?.skip();
  }

  function cancel(e: Event) {
    e.preventDefault();
    if (stage !== "boot" && (stage?.kind === "ask" || stage?.kind === "update" || stage?.kind === "start")) close();
  }

  const dismissed = $derived(app.settings.dismissed_update);
  const card = $derived(
    !stage && !updates.watching && updates.view.version !== dismissed && (updates.view.step === "installed" || (updates.view.step === "available" && !app.settings.auto_update)),
  );

  $effect(() => {
    app.covered = stage !== null;
  });

  onMount(() => {
    const heard = [
      listen<Goto>("goto", (e) => goto(e.payload)),
      listen<[number, Interrupted]>("close-asked", (e) => void ask(...e.payload)),
      listen<number>("closing", (e) => show("closing", closing(e.payload))),
    ];
    void updates.start();
    void begin();
    return () => heard.forEach((h) => void h.then((stop) => stop()));
  });

  /** Focus on the scene itself, so no button lights up before the user reaches for one. */
  const modal = (el: HTMLDialogElement) => (el.showModal(), el.focus());
</script>

{#if stage}
  <dialog {@attach modal} tabindex="-1" aria-label="TermShare" oncancel={cancel} onkeydown={skip} onpointerdown={skip} out:fade={{ duration: 220 }}>
    <header data-tauri-drag-region>
      <span class="mark" aria-hidden="true"><Icon name="sessions" size={12} /></span>
      <span class="grow" data-tauri-drag-region>TermShare</span>
      <button class="h" aria-label="Minimise" onclick={() => win.minimize()}><Icon name="minimise" /></button>
      <button class="h" aria-label="Maximise" onclick={() => win.toggleMaximize()}><Icon name="maximise" /></button>
      <button class="shut" aria-label="Close" onclick={() => win.close()}><Icon name="close" /></button>
    </header>
    <main>
      {#if stage !== "boot"}
        {#key stage.n}<Scene bind:this={player} scene={stage.def} {progress} finished={stage.kind === "closing" ? undefined : close} />{/key}
      {/if}
    </main>
    {#if stage !== "boot" && stage.kind === "update" && updates.view.step !== "installed"}
      <button class="link away" onclick={close}>Keep working while it installs</button>
    {/if}
  </dialog>
{/if}

{#if card}
  <aside aria-label="Update" transition:fly={{ y: 12, duration: 180 }}>
    {#if updates.view.step === "installed"}
      <p><strong>TermShare {updates.view.version} is installed.</strong> It starts the next time you open TermShare.</p>
    {:else}
      <p><strong>TermShare {updates.view.version} is ready.</strong> Your sessions stay open while it installs.</p>
    {/if}
    <div>
      {#if updates.view.step === "available" && app.windows}<button class="btn small solid" onclick={() => updates.install()}>Install</button>{/if}
      <button class="btn small" onclick={() => app.do(launchApi.openProject(updates.view.version))}>What’s new</button>
      <button class="btn small" onclick={() => app.set({ dismissed_update: updates.view.version })}>{updates.view.step === "installed" ? "OK" : "Not now"}</button>
    </div>
  </aside>
{/if}

<style>
  dialog { width: 100vw; height: 100vh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; display: flex; flex-direction: column; overflow: hidden; background: var(--bg); color: var(--fg); }
  dialog:focus-visible { outline: none; }
  header { height: 44px; flex: none; display: flex; align-items: center; gap: 9px; padding-left: 14px; color: var(--mut); font-size: 13px; }
  .mark { width: 18px; height: 18px; border-radius: 4px; display: grid; place-items: center; background: var(--term); box-shadow: inset 0 0 0 1px var(--line); }
  header button { width: 42px; height: 43px; display: grid; place-items: center; margin-left: -9px; }
  header .grow + button { margin-left: 0; }
  header button:hover { color: var(--fg); }
  .shut:hover { background: #c42b1c; color: #fff; }
  main { flex: 1 1 0; min-height: 0; display: flex; align-items: center; justify-content: center; gap: clamp(24px, 4vw, 48px); padding: 0 40px 36px; overflow: auto; }
  .away { position: absolute; bottom: 14px; left: 50%; translate: -50% 0; color: var(--mut); font-size: 13px; }
  aside { position: fixed; z-index: 40; right: 16px; bottom: 16px; width: 340px; padding: 14px; display: flex; flex-direction: column; gap: 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--side); box-shadow: 0 12px 32px rgb(0 0 0 / 0.3); }
  aside div { display: flex; flex-wrap: wrap; gap: 8px; }
  strong { font-weight: 600; }
</style>
