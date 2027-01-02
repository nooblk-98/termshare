<script lang="ts">
  // The settings of a host. Changes to a saved host are kept at once; a new one is
  // kept when the user adds it.
  import { tick } from "svelte";
  import { app } from "../app.svelte";
  import type { Host } from "../bindings/Host";
  import type { HostKind } from "../bindings/HostKind";
  import { TERMINAL_THEMES } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import { count, defaultLogin, folderTree, offers, path } from "./inherit";

  let { host }: { host: Host } = $props();
  const isNew = $derived(host.id === 0);
  const themes = $derived([...TERMINAL_THEMES, ...app.settings.terminal_themes]);
  const lib = $derived(hosts.lib);
  const login = $derived(defaultLogin(lib, host).credential);

  type Section = "connection" | "access" | "look" | "options";
  // svelte-ignore state_referenced_locally
  let open = $state<Record<Section, boolean>>({ connection: true, access: !isNew, look: false, options: host.extra_args !== "" });
  let problem = $state<{ field: string; text: string } | null>(null);

  const KINDS: [HostKind, string][] = [["server", "Server"], ["database", "Database"], ["layers", "Cache or worker"], ["container", "Container"], ["home", "Home"], ["web", "Website"]];
  const TIMES: [number | null, string][] = [[60, "1 hour"], [15, "15 minutes"], [240, "4 hours"], [null, "Until I end it"]];
  const inherited = $derived(host.folder === null ? `App default: ${app.settings.default_profile}` : `Folder default: ${app.config.folder_profiles[host.folder]?.value}`);
  const sections = $derived<[Section, string, string][]>([
    ["connection", "Connection", `${host.address || "No address"}:${host.port}`],
    ["access", "Agent access", host.profile ?? inherited],
    ["look", "Terminal look", themes.find((t) => t.id === host.terminal_theme)?.name ?? "Same as app"],
    ["options", "Other SSH options", host.extra_args || "None"],
  ]);

  async function set(patch: Partial<Host>, field = ""): Promise<boolean> {
    const next = { ...host, ...patch };
    if (isNew) return (hosts.draft = { key: "", ...hosts.draft, host: next }), true;
    try {
      await hostsApi.saveHost(next);
      problem = null;
      return true;
    } catch (e) {
      problem = { field, text: String(e) };
      return false;
    }
  }
  /** A text field. A new host follows every key, a saved one is checked when the field is left. */
  async function typed(e: Event & { currentTarget: HTMLInputElement }, field: "name" | "address" | "user" | "extra_args" | "port") {
    if ((e.type === "input") !== isNew) return;
    const box = e.currentTarget;
    const port = Number(box.value);
    if (field === "port" && !(Number.isInteger(port) && port > 0 && port < 65536)) return (problem = { field, text: "The port is a number from 1 to 65535." });
    problem = null;
    if (!(await set({ [field]: field === "port" ? port : box.value }, field)) || isNew) return;
    await tick();
    box.value = String(host[field]);
  }
  async function add(e: SubmitEvent) {
    e.preventDefault();
    // A field the form refused was not taken over, so adding would save its old value.
    if (!isNew || problem?.field) return;
    try {
      hosts.select(await hostsApi.saveHost(host, hosts.draft?.key));
    } catch (e) {
      problem = { field: "", text: String(e) };
    }
  }
</script>

{#snippet wrong(field: string)}{#if problem?.field === field}<p class="error" role="alert">{problem.text}</p>{/if}{/snippet}
{#snippet text(field: "name" | "address" | "user" | "extra_args" | "port", label: string, placeholder = "", mono = false)}
  <label class="labelled"><span>{label}</span><input class={["field", { mono }]} value={host[field]} {placeholder} spellcheck="false" autocomplete="off" aria-invalid={problem?.field === field} oninput={(e) => typed(e, field)} onchange={(e) => typed(e, field)} /></label>
{/snippet}

<form onsubmit={add}>
  {#each sections as [id, name, sum] (id)}
    <section>
      <h3><button type="button" class="h" aria-expanded={open[id]} onclick={() => (open[id] = !open[id])}><span>{name}</span><span class="grow cut sum">{open[id] ? "" : sum}</span><span class={["turn mut", { open: open[id] }]}><Icon name="down" size={14} /></span></button></h3>
      {#if open[id]}
        <div class="fields">
          {#if id === "connection"}
            {@render text("name", "Name", host.address || "web-01")}{@render wrong("name")}
            <div class="address">{@render text("address", "Address", "10.0.0.1", true)}{@render text("port", "Port", "22", true)}</div>{@render wrong("address")}{@render wrong("port")}
            {@render text("user", login?.user ? "User, when no credential is used" : "User", login?.user || "root", true)}{@render wrong("user")}
            {#if isNew && hosts.draft?.key}<p class="note key">Signs in with {hosts.draft.key}</p>{/if}
            <label class="labelled">
              <span>Folder</span>
              <select class="field" value={String(host.folder ?? "")} onchange={(e) => set({ folder: e.currentTarget.value ? +e.currentTarget.value : null })}>
                <option value="">No folder</option>
                {#each folderTree(lib) as { folder } (folder.id)}<option value={String(folder.id)}>{path(lib, folder.id)}</option>{/each}
              </select>
            </label>
            {#if isNew && offers(lib, host).length}<p class="note">{count(offers(lib, host).length, "credential")} from this folder can be used.</p>{/if}
            <div class="labelled">
              <span id="kind">Icon</span>
              <div class="kinds" role="group" aria-labelledby="kind">{#each KINDS as [kind, label] (kind)}<button type="button" class="h" aria-label={label} title={label} aria-pressed={host.kind === kind} onclick={() => set({ kind })}><Icon name={kind} size={18} /></button>{/each}</div>
            </div>
          {:else if id === "access"}
            <label class="labelled">
              <span>Permission profile</span>
              <select class="field" value={host.profile ?? ""} onchange={(e) => set({ profile: e.currentTarget.value || null })}>
                <option value="">{inherited}</option>
                {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
              </select>
            </label>
            <label class="labelled">
              <span>Join code lasts</span>
              <select class="field" value={String(host.share_minutes ?? "")} onchange={(e) => set({ share_minutes: e.currentTarget.value ? +e.currentTarget.value : null })}>
                {#each TIMES as [minutes, label] (minutes)}<option value={String(minutes ?? "")}>{label}</option>{/each}
                {#if !TIMES.some(([m]) => m === host.share_minutes)}<option value={String(host.share_minutes)}>{host.share_minutes} minutes</option>{/if}
              </select>
            </label>
          {:else if id === "look"}
            <label class="labelled">
              <span>Theme</span>
              <select class="field" value={host.terminal_theme ?? ""} onchange={(e) => set({ terminal_theme: e.currentTarget.value || null })}>
                <option value="">Same as app</option>
                {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
              </select>
            </label>
          {:else}
            {@render text("extra_args", "Added to the ssh command", "-J jump-host", true)}{@render wrong("extra_args")}
          {/if}
        </div>
      {/if}
    </section>
  {/each}
  {@render wrong("")}
  <div class="actions">
    {#if isNew}
      <button class="btn solid tall grow" disabled={!host.address.trim()}>Add host</button>
      <button type="button" class="btn tall" onclick={() => hosts.closeDetails()}>Cancel</button>
    {:else}
      <button type="button" class="btn tall grow" onclick={() => hosts.duplicate(host)}><Icon name="copy" size={15} />Duplicate host</button>
      <button type="button" class="btn tall grow danger" onclick={() => (hosts.dialog = { kind: "delete-host", id: host.id })}><Icon name="trash" size={15} />Delete host</button>
    {/if}
  </div>
</form>

<style>
  section { border-bottom: 1px solid var(--line); }
  h3 { margin: 0; font-size: 14px; }
  h3 button { width: 100%; height: 48px; padding: 0 20px; display: flex; align-items: center; gap: 11px; font-weight: 600; }
  h3 button:focus-visible { outline-offset: -2px; }
  .sum { text-align: right; font-size: 13px; font-weight: 400; color: var(--mut); }
  .turn { transition: transform 120ms var(--ease); }
  .turn.open { transform: rotate(180deg); }
  .fields { padding: 4px 20px 20px; display: flex; flex-direction: column; gap: 14px; }
  .address { display: grid; grid-template-columns: 1fr 84px; gap: 10px; }
  .field.mono { font-size: 13px; }
  .key { overflow-wrap: anywhere; }
  .kinds { display: flex; gap: 6px; }
  .kinds button { width: 36px; height: 36px; display: grid; place-items: center; border: 1px solid var(--line); border-radius: 8px; color: var(--mut); }
  .kinds [aria-pressed="true"] { border-color: var(--fg); background: var(--raise); color: var(--fg); }
  .error { color: var(--no); font-size: 13px; }
  form > .error { padding: 14px 20px 0; }
  .actions { padding: 18px 20px; display: flex; gap: 8px; }
</style>
