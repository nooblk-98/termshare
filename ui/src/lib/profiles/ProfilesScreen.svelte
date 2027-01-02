<script module lang="ts">
  /** The profile on screen. Kept while other screens are looked at. */
  let selected = "";
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { Hint } from "../bindings/Hint";
  import type { Judgement } from "../bindings/Judgement";
  import type { ProfileView } from "../bindings/ProfileView";
  import type { Verdict } from "../bindings/Verdict";
  import Icon from "../ui/Icon.svelte";
  import Modal from "../ui/Modal.svelte";
  import { profilesApi } from "./api";
  import ExportDialog from "./ExportDialog.svelte";
  import ImportDialog from "./ImportDialog.svelte";
  import RuleTable from "./RuleTable.svelte";
  import SidePanel from "./SidePanel.svelte";
  import { VERDICTS } from "./words";

  const NOTES: Record<string, string> = { Private: "Agents see nothing", "Read-only": "Look, never change", "Hand-off": "Agent types, you run", Auto: "Runs without asking", Unrestricted: "Never asks" };

  let picked = $state(selected || app.config.profiles.find((p) => !p.built_in)?.name || "Read-only");
  $effect(() => void (selected = picked));

  const own = $derived(app.config.profiles.filter((p) => !p.built_in));
  const builtIn = $derived(app.config.profiles.filter((p) => p.built_in));
  const stored = $derived(app.config.profiles.find((p) => p.name === picked) ?? app.config.profiles[0]!);

  // Edits show at once and are saved one after the other, so a quick second click builds on the first.
  let draft = $state.raw<ProfileView | null>(null);
  let saving = 0;
  let queue: Promise<unknown> = Promise.resolve();
  const p = $derived(draft?.name === stored.name ? draft : stored);
  $effect(() => {
    void app.config;
    untrack(() => saving || (draft = null));
  });
  function edit(change: Partial<ProfileView>) {
    const next = { ...p, ...change };
    draft = next;
    saving++;
    const { built_in: _, summary: __, ...profile } = next;
    queue = queue.then(async () => {
      const refused = await profilesApi.save(profile).then(() => false, (e) => (app.say(String(e)), true));
      saving--;
      if (refused) draft = null;
    });
  }

  let hints = $state.raw<Hint[]>([]);
  let command = $state("");
  let agent = $state("Claude Code");
  let result = $state.raw<Judgement | null>(null);
  // Both are answered by the same code that judges agents, so they are asked again after every change.
  $effect(() => {
    const [name, line, who] = [p.name, command, agent];
    void app.config;
    void Promise.all([profilesApi.hints(name), profilesApi.try(name, line, who)]).then(([h, r]) => {
      if (name !== p.name || line !== command || who !== agent) return;
      hints = h;
      result = line.trim() ? r : null;
    });
  });

  let settings = $state(false);
  let naming = $state(false);
  let newName = $state("");
  let draftRule = $state("");
  let draftVerdict = $state<Verdict>("prompt");
  let dialog = $state<"export" | "import" | "delete" | null>(null);

  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  const used = $derived.by(() => {
    const folders = app.settings.library.folders.filter((f) => f.profile === p.name).length;
    const hosts = Object.values(app.config.host_profiles).filter((h) => h?.value === p.name).length;
    const sessions = app.live.sessions.filter((s) => s.profile === p.name).map((s) => s.name);
    const parts = [
      folders || hosts ? [folders && count(folders, "folder"), hosts && count(hosts, "host")].filter(Boolean).join(", ") : "",
      sessions.length ? `Open in ${sessions.length > 3 ? count(sessions.length, "session") : sessions.join(", ")}` : "",
      app.settings.default_profile === p.name ? "New sessions start with it" : "",
      app.settings.agent_session_profile === p.name ? "Used when an agent connects by itself" : "",
    ].filter(Boolean);
    return [p.built_in ? "Built in" : "", ...(parts.length ? parts : [p.built_in ? "" : "Not used by any host yet"])].filter(Boolean).join(". ");
  });

  function pick(name: string) {
    picked = name;
    draft = null;
    draftRule = "";
  }
  async function add(e: SubmitEvent) {
    e.preventDefault();
    const pattern = draftRule.trim();
    if (!pattern) return;
    draftRule = "";
    // First, so it wins over the rules below it.
    edit({ rules: [{ pattern, verdict: draftVerdict, agents: [] }, ...p.rules] });
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    const name = await app.do(profilesApi.create(newName));
    if (name === undefined) return;
    naming = false;
    newName = "";
    pick(name);
  }
  async function duplicate() {
    const name = await app.do(profilesApi.duplicate(p.name));
    if (name !== undefined) pick(name);
  }
  async function rename(to: string) {
    await queue;
    const name = await app.do(profilesApi.rename(p.name, to));
    if (name !== undefined) pick(name);
  }
  async function remove() {
    await queue;
    const name = p.name;
    dialog = null;
    await app.do(profilesApi.remove(name));
    settings = false;
    pick(own.find((x) => x.name !== name)?.name ?? "Private");
  }
  const focus = (el: HTMLInputElement) => el.focus();
</script>

<main aria-label="Permission profiles">
  <nav class="list" aria-label="Profiles">
    <div class="row top">
      <h2 class="grow">Profiles</h2>
      <button class="h icon tool" aria-label="Import rules" title="Import rules" onclick={() => (dialog = "import")}><Icon name="import" size={16} /></button>
      <button class="h icon tool" aria-label="New profile" title="New profile" aria-expanded={naming} onclick={() => (naming = !naming)}><Icon name="plus" size={15} /></button>
    </div>
    {#if naming}
      <form class="naming" onsubmit={create}>
        <input class="field" aria-label="Profile name" placeholder="Profile name" maxlength="40" autocomplete="off" bind:value={newName} onkeydown={(e) => e.key === "Escape" && (naming = false)} {@attach focus} />
        <button class="btn solid tall" disabled={!newName.trim()}>Create profile</button>
      </form>
    {/if}
    {#each [["Yours", own], ["Built in", builtIn]] as const as [head, list] (head)}
      {#if list.length}<div class="note head">{head}</div>{/if}
      {#each list as x (x.name)}
        <button class={["h item", { on: x.name === p.name }]} aria-current={x.name === p.name ? "true" : undefined} onclick={() => pick(x.name)}>
          <span class="cut name">{x.name}</span><span class="note cut">{x.built_in ? NOTES[x.name] : count(x.rules.length, "rule")}</span>
        </button>
      {/each}
    {/each}
  </nav>

  <div class="wrap">
    <div class="content">
      <div class="rules">
        <div class="title">
          <div class="grow text">
            <h1 class="cut" title={p.name}>{p.name}</h1>
            <p class="mut">{used}</p>
          </div>
          <button class="btn" disabled={p.name === "Private"} title={p.name === "Private" ? "Private cannot be copied" : "Make your own copy"} onclick={duplicate}><Icon name="copy" size={15} />Duplicate</button>
          <button class="btn" onclick={() => (dialog = "export")}><Icon name="export" size={15} />Export rules</button>
          <button class={["h icon tool", { pressed: settings }]} aria-pressed={settings} aria-label="Profile settings" title="Profile settings" onclick={() => (settings = !settings)}><Icon name="gear" size={17} /></button>
        </div>
        {#if p.built_in}
          <p class="mut">{p.description} Built-in profiles cannot be changed{p.name === "Private" ? "." : ": duplicate this one to make your own."}</p>
        {:else}
          <form class="add" onsubmit={add}>
            <input class="field mono grow" aria-label="New command pattern" placeholder="Add a command, such as docker restart *" maxlength="300" spellcheck="false" autocomplete="off" bind:value={draftRule} />
            <select class="field" aria-label="Decision for the new rule" bind:value={draftVerdict}>{#each VERDICTS as [v, n] (v)}<option value={v}>{n}</option>{/each}</select>
            <button class="btn solid" disabled={!draftRule.trim()}><Icon name="plus" />Add rule</button>
          </form>
        {/if}
        <RuleTable {p} {hints} hit={result?.parts.flatMap((x) => (x.rule === null ? [] : [x.rule])) ?? []} {edit} />
        {#if p.built_in && p.allow_known_reads}<p class="note">Commands known to only read, such as ls and df, also run. Anything that writes does not.</p>{/if}
        {#if p.built_in && p.hand_off}<p class="note">Where a command would prompt, the agent types it and you press Enter.</p>{/if}
      </div>
      <aside aria-label={settings ? "Profile settings" : "Try a command"}>
        <SidePanel {p} {settings} bind:command bind:agent {result} {edit} {rename} remove={() => (dialog = "delete")} />
      </aside>
    </div>
  </div>
</main>

{#if dialog === "export"}<ExportDialog name={p.name} close={() => (dialog = null)} />{/if}
{#if dialog === "import"}<ImportDialog close={() => (dialog = null)} done={(names) => ((dialog = null), pick(names[0]!))} />{/if}
{#if dialog === "delete"}
  <Modal title="Delete {p.name}?" close={() => (dialog = null)} submit={remove} action="Delete" danger>
    <p class="mut">Hosts, folders and open sessions that use this profile become Private: agents can no longer see them until you choose another one.</p>
  </Modal>
{/if}

<style>
  main { flex: 1 1 0; min-width: 0; display: flex; }
  .list { width: 216px; flex: none; overflow: auto; padding: 16px 8px; display: flex; flex-direction: column; gap: 1px; background: var(--side); border-right: 1px solid var(--line); }
  .top { padding: 0 0 8px 8px; gap: 2px; }
  .tool { width: 34px; height: 34px; border-radius: 8px; }
  .pressed { background: var(--raise); color: var(--fg); }
  .naming { display: flex; flex-direction: column; gap: 6px; padding: 0 8px 10px; }
  .naming .field { height: 36px; }
  .head { padding: 12px 10px 4px; }
  .item { flex: none; padding: 8px 10px; border-radius: 8px; display: flex; flex-direction: column; }
  .item.on { background: var(--raise); }
  .name { font-weight: 500; }
  .wrap { flex: 1 1 0; min-width: 0; display: flex; container-type: inline-size; }
  .content { flex: 1 1 0; min-width: 0; display: flex; animation: page-in 180ms var(--ease); }
  .rules { flex: 1 1 0; min-width: 0; overflow: auto; padding: 18px 20px 20px; display: flex; flex-direction: column; gap: 14px; }
  .title { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .text { flex-basis: 220px; }
  h1 { font-size: 22px; letter-spacing: -0.01em; }
  .text p { margin-top: 2px; }
  .add { display: flex; flex-wrap: wrap; gap: 8px; }
  .add input { flex-basis: 200px; height: 34px; font-size: 13px; }
  .add select { width: 122px; height: 34px; }
  .add .btn { height: 34px; }
  aside { width: 320px; flex: none; overflow: auto; padding: 18px 20px; display: flex; flex-direction: column; gap: 28px; background: var(--side); border-left: 1px solid var(--line); }
  /* Too narrow for both side by side: the second part moves under the rules. */
  @container (max-width: 880px) {
    .content { flex-direction: column; overflow: auto; }
    .rules { flex: none; overflow: visible; }
    aside { width: auto; overflow: visible; border-left: 0; border-top: 1px solid var(--line); }
  }
</style>
