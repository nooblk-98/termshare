<script lang="ts">
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { Folder } from "../bindings/Folder";
  import { folderColor } from "../library";
  import Icon from "../ui/Icon.svelte";
  import Swatches from "../ui/Swatches.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import { available, folderCredential, globalCredential, SIGN_IN } from "./inherit";

  let { folder }: { folder: Folder } = $props();
  const lib = $derived(hosts.lib);
  const parent = $derived(lib.folders.find((f) => f.id === folder.parent));
  const shared = $derived(globalCredential(lib));
  const above = $derived(parent ? (folderCredential(lib, parent.id)?.credential.name ?? shared?.name ?? "Ask each time") : "");
  const choices = $derived(available(lib, folder.id));
  const main = $derived(folder.credentials[0]);

  /** What a folder without a default of its own signs in with. */
  const fallback = $derived<[string, string]>(
    parent ? [`Same as ${parent.name}`, above] : shared ? ["Global credential", shared.name] : ["Ask each time", "No default for this folder"],
  );
  const meta = (c: Credential) => [c.user, SIGN_IN[c.auth.kind]].filter(Boolean).join(", ");

  const save = (patch: Partial<Folder>) => void app.do(hostsApi.saveFolder({ ...folder, ...patch }));
  async function rename(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget;
    if ((await app.do(hostsApi.saveFolder({ ...folder, name: box.value }))) === undefined) box.value = folder.name;
  }
  const setDefault = (id: number | null) => save({ credentials: id === null ? [] : [id, ...folder.credentials.filter((c) => c !== id)] });
  const toggle = (id: number) => save({ credentials: folder.credentials.includes(id) ? folder.credentials.filter((c) => c !== id) : [...folder.credentials, id] });
</script>

<section aria-label="Folder settings">
  <div class="side">
    <label class="labelled"><b>Name</b><input class="field" value={folder.name} maxlength="60" onchange={rename} /></label>
    <label class="labelled">
      <b>Default agent access</b>
      <select class="field" value={folder.profile ?? ""} onchange={(e) => save({ profile: e.currentTarget.value || null })}>
        <option value="">{parent ? `Same as ${parent.name}: ${app.config.folder_profiles[parent.id]?.value}` : `App default: ${app.settings.default_profile}`}</option>
        {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
      </select>
    </label>
    <div class="labelled">
      <b>Colour</b>
      <Swatches value={folder.color} inherited={folderColor(lib, folder.parent)} none={parent ? `Same as ${parent.name}` : "Grey"} pick={(color) => save({ color })} />
    </div>
    <div class="row actions">
      <button class="btn" onclick={() => (hosts.dialog = { kind: "move-folder", id: folder.id })}><Icon name="folder" size={15} />Move</button>
      <button class="btn danger" onclick={() => (hosts.dialog = { kind: "delete-folder", id: folder.id })}><Icon name="trash" size={15} />Delete</button>
    </div>
  </div>

  <div class="creds">
    <div class="head">
      <div class="grow">
        <b id="sign-in">Sign in with</b>
        <p class="note">Pick the default for hosts in this folder.</p>
      </div>
      <button class="btn small" onclick={() => (hosts.dialog = { kind: "credential", id: null, scope: { kind: "folder", id: folder.id } })}><Icon name="plus" size={14} />New</button>
    </div>
    <ul aria-labelledby="sign-in">
      <li class={{ on: main === undefined }}>
        <label>
          <input type="radio" name="default-{folder.id}" checked={main === undefined} onchange={() => setDefault(null)} />
          <span class="grow"><span class="name cut">{fallback[0]}</span><span class="note cut">{fallback[1]}</span></span>
        </label>
      </li>
      {#each choices as c (c.id)}
        {const isMain = $derived(main === c.id)}
        {const offered = $derived(folder.credentials.includes(c.id))}
        <li class={{ on: isMain }}>
          <label>
            <input type="radio" name="default-{folder.id}" checked={isMain} onchange={() => setDefault(c.id)} />
            <span class="grow"><span class="name cut">{c.name}</span><span class="note cut">{meta(c)}</span></span>
          </label>
          {#if isMain}
            <span class="tag">Default</span>
          {:else if c.global && !offered}
            <span class="tag" title="Offered to every host">Global</span>
          {:else if main !== undefined}
            <button class={["btn small offer", { picked: offered }]} aria-pressed={offered} title="Also offer it when connecting" onclick={() => toggle(c.id)}>
              {#if offered}<Icon name="check" size={13} />Offered{:else}Offer{/if}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
</section>

<style>
  /* The 1px gap shows as the divider, whether the two parts are beside or below each other. */
  section { margin: 0 24px 20px; display: flex; flex-wrap: wrap; gap: 1px; overflow: hidden; flex-shrink: 0; border: 1px solid var(--line); border-radius: 12px; background: var(--line); }
  .side, .creds { background: var(--side); }
  .side { flex: 1 1 250px; padding: 16px; display: flex; flex-direction: column; gap: 16px; }
  .creds { flex: 2 1 320px; min-width: 0; padding: 16px; display: flex; flex-direction: column; gap: 10px; }
  .labelled { gap: 8px; }
  b { font-weight: 600; }
  .actions { gap: 8px; margin-top: auto; }
  .head { display: flex; align-items: flex-start; gap: 12px; }
  ul { list-style: none; max-height: 260px; overflow: auto; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); }
  li { min-height: 52px; padding-right: 12px; display: flex; align-items: center; gap: 10px; }
  li + li { border-top: 1px solid var(--line); }
  li.on { background: var(--raise); }
  label:has(input[type="radio"]) { flex: 1; min-width: 0; padding: 8px 0 8px 14px; display: flex; align-items: center; gap: 12px; cursor: pointer; }
  input[type="radio"] { width: 16px; height: 16px; margin: 0; flex: none; accent-color: var(--agent); }
  label .grow { min-width: 0; display: flex; flex-direction: column; }
  .name { font-weight: 500; }
  .tag { flex: none; padding: 2px 8px; border: 1px solid var(--line); border-radius: 6px; font-size: 12px; color: var(--mut); }
  .offer { flex: none; color: var(--mut); }
  .offer.picked { color: var(--fg); background: var(--raise); }
</style>
