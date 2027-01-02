<script lang="ts">
  // Updates, help with problems, and what this app is.
  import { onMount } from "svelte";
  import { app } from "../app.svelte";
  import { launchApi } from "../launch/api";
  import Loader from "../launch/Loader.svelte";
  import { updates } from "../launch/updates.svelte";
  import Icon from "../ui/Icon.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let platform = $state("");
  let copied = $state(false);
  onMount(async () => (platform = (await app.do(launchApi.platform())) ?? ""));

  const view = $derived(updates.view);
  const busy = $derived(["checking", "downloading", "verifying", "installing"].includes(view.step));

  /** "just now", a time of today, or a date. */
  function when(ms: number) {
    if (app.clock - ms < 60_000) return "just now";
    const d = new Date(ms);
    const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return d.toDateString() === new Date(app.clock).toDateString() ? `at ${time}` : `on ${d.toLocaleDateString("en-GB", { day: "numeric", month: "long" })}`;
  }

  const status = $derived.by(() => {
    switch (view.step) {
      case "idle": return "Updates have not been checked yet.";
      case "checking": return "Checking for updates…";
      case "latest": return `You have the latest version. Checked ${when(view.checked!)}.`;
      case "available": return `Version ${view.version} is available.`;
      case "downloading": return `Downloading ${view.version}: ${view.size ? Math.min(100, Math.round((view.done / view.size) * 100)) : 0}%`;
      case "verifying": return `Checking that ${view.version} is genuine…`;
      case "installing": return `Installing ${view.version}…`;
      case "installed": return `Version ${view.version} is installed. It starts the next time you open TermShare.`;
      case "failed": return view.error;
    }
  });

  async function copy() {
    const text = await app.do(launchApi.diagnostics());
    if (text === undefined) return;
    await app.copy(text, "Diagnostics copied");
    copied = true;
    setTimeout(() => (copied = false), 3000);
  }

  const REPO = "github.com/nooblk-98/termshare";
</script>

<h1>Updates and about</h1>

<section class="version">
  <div class="grow">
    <div class="name">TermShare {app.version}</div>
    <div class={view.step === "failed" ? "failed" : "mut"} role="status">{status}</div>
  </div>
  {#if view.step === "available"}
    {#if app.windows}<button class="btn tall solid" onclick={() => updates.install()}>Install {view.version}</button>
    {:else}<button class="btn tall solid" onclick={() => app.do(launchApi.openProject(view.version))}>Open the download page</button>{/if}
  {:else if view.step !== "installed"}
    <button class="btn tall" disabled={busy} onclick={() => app.do(launchApi.checkUpdate())}>
      {#if busy}<Loader />{/if}{view.step === "failed" ? "Try again" : "Check for updates"}
    </button>
  {/if}
</section>

{#if app.windows}
  <section>
    <div class="line">
      <div class="grow"><div class="strong">Install updates automatically</div><div class="mut">New versions install in the background. Open sessions stay open.</div></div>
      <Toggle on={app.settings.auto_update} label="Install updates automatically" change={(auto_update) => app.set({ auto_update })} />
    </div>
  </section>
{/if}

<section>
  <h2>If something goes wrong</h2>
  <p class="mut">Copy a summary for a bug report. It never includes your token.</p>
  <div class="buttons">
    <button class="btn tall" onclick={copy}><Icon name="copy" size={15} />{copied ? "Copied" : "Copy diagnostics"}</button>
    <button class="btn tall" onclick={() => app.do(launchApi.openCrashLog())}>Open crash log</button>
    <button class="btn tall" onclick={() => app.do(launchApi.openDataFolder())}>Open data folder</button>
  </div>
</section>

<section>
  <h2>About</h2>
  <dl>
    <div class="line"><dt>Developer</dt><dd>Lahiru S Liyanage</dd></div>
    <div class="line"><dt>Source code</dt><dd><button class="link" onclick={() => app.do(launchApi.openProject())}>{REPO}</button></dd></div>
    <div class="line"><dt>Platform</dt><dd>{platform}</dd></div>
    <div class="line"><dt>Built with</dt><dd>Rust, Tauri, Svelte and xterm.js</dd></div>
  </dl>
</section>

<style>
  .version { display: flex; align-items: center; gap: 16px; }
  .name { font-size: 16px; font-weight: 600; }
  .strong { font-weight: 500; }
  .mut { text-wrap: pretty; }
  .failed { color: var(--no); overflow-wrap: anywhere; }
  .line { display: flex; align-items: center; gap: 24px; padding: 16px 0; border-bottom: 1px solid var(--line); }
  h2 { margin-bottom: 4px; }
  p { margin-bottom: 14px; }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  dl .line { padding: 12px 0; }
  dt { width: 150px; flex: none; color: var(--mut); }
  dd { min-width: 0; overflow-wrap: anywhere; }
</style>
