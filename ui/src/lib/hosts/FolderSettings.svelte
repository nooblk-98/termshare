<script lang="ts">
  import { app } from "../app.svelte";
  import type { Folder } from "../bindings/Folder";
  import { groupColor } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import { folderCredential } from "./inherit";

  let { folder }: { folder: Folder } = $props();
  const lib = $derived(hosts.lib);
  const parent = $derived(lib.folders.find((f) => f.id === folder.parent));
  const above = $derived(parent ? (folderCredential(lib, parent.id)?.credential.name ?? "Ask each time") : "");
  const main = $derived(folder.credentials[0]);

  const save = (patch: Partial<Folder>) => void app.do(hostsApi.saveFolder({ ...folder, ...patch }));
  async function rename(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget;
    if ((await app.do(hostsApi.saveFolder({ ...folder, name: box.value }))) === undefined) box.value = folder.name;
  }
  const setDefault = (id: string) => save({ credentials: id ? [+id, ...folder.credentials.filter((c) => c !== +id)] : [] });
  const toggle = (id: number) => save({ credentials: folder.credentials.includes(id) ? folder.credentials.filter((c) => c !== id) : [...folder.credentials, id] });
</script>

<section aria-label="Folder settings">
  <label class="labelled"><b>Name</b><input class="field" value={folder.name} maxlength="60" onchange={rename} /></label>
  <label class="labelled">
    <b>Default credential</b>
    <select class="field" value={main === undefined ? "" : String(main)} onchange={(e) => setDefault(e.currentTarget.value)}>
      <option value="">{parent ? `Same as ${parent.name}: ${above}` : "Ask each time"}</option>
      {#each lib.credentials as c (c.id)}<option value={String(c.id)}>{c.name}</option>{/each}
    </select>
  </label>
  <label class="labelled">
    <b>Default agent access</b>
    <select class="field" value={folder.profile ?? ""} onchange={(e) => save({ profile: e.currentTarget.value || null })}>
      <option value="">{parent ? `Same as ${parent.name}: ${app.config.folder_profiles[parent.id]?.value}` : `App default: ${app.settings.default_profile}`}</option>
      {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
    </select>
  </label>
  {#if !parent}
    <div class="labelled">
      <b id="colour">Colour</b>
      <div class="chips colours" role="group" aria-labelledby="colour">
        {#each [null, 0, 1, 2, 3, 4, 5, 6, 7] as c (c)}
          <button class="swatch" aria-label={c === null ? "Grey" : `Colour ${c + 1}`} aria-pressed={folder.color === c} style:background={groupColor(c, app.tokens.dark)} onclick={() => save({ color: c })}></button>
        {/each}
      </div>
    </div>
  {/if}
  {#if main !== undefined && lib.credentials.length > 1}
    <div class="labelled wide">
      <b id="offered">Also offer these when connecting</b>
      <div class="chips" role="group" aria-labelledby="offered">
        {#each lib.credentials.filter((c) => c.id !== main) as c (c.id)}
          {const on = $derived(folder.credentials.includes(c.id))}
          <button class={["btn small", { on }]} aria-pressed={on} onclick={() => toggle(c.id)}>{#if on}<Icon name="check" size={14} />{/if}<span class="cut">{c.name}</span></button>
        {/each}
      </div>
    </div>
  {/if}
  <div class="row wide">
    <button class="btn tall" onclick={() => (hosts.dialog = { kind: "move-folder", id: folder.id })}><Icon name="folder" size={15} />Move folder</button>
    <button class="btn tall danger" onclick={() => (hosts.dialog = { kind: "delete-folder", id: folder.id })}><Icon name="trash" size={15} />Delete folder</button>
  </div>
</section>

<style>
  section { margin: 0 24px 20px; padding: 16px; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(240px, 100%), 1fr)); gap: 16px; border: 1px solid var(--line); border-radius: 12px; background: var(--side); }
  .labelled { gap: 8px; }
  b { font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-height: 36px; }
  .colours { gap: 6px; }
  .chips .btn { max-width: 100%; color: var(--mut); }
  .chips .on { background: var(--raise); color: var(--fg); }
  .swatch { width: 20px; height: 20px; border-radius: 6px; }
  .swatch[aria-pressed="true"] { box-shadow: 0 0 0 2px var(--side), 0 0 0 4px var(--fg); }
  .wide { grid-column: 1 / -1; }
  .row { gap: 8px; }
</style>
