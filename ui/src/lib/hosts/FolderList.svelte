<script lang="ts">
  import { app } from "../app.svelte";
  import { chain } from "../library";
  import { groupColor } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import { folderTree, path, within } from "./inherit";

  let { hidden }: { hidden: boolean } = $props();
  let naming = $state(false);
  let name = $state("");
  const lib = $derived(hosts.lib);
  const tree = $derived(folderTree(lib));
  const inside = (id: number) => lib.hosts.filter((h) => within(lib, h.folder, id)).length;

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const id = await app.do(hostsApi.saveFolder({ id: 0, name, parent: hosts.folder, color: null, profile: null, credentials: [] }));
    if (id === undefined) return;
    naming = false;
    hosts.pickFolder(id);
  }
</script>

<aside aria-label="Folders" {hidden}>
  <div class="top">
    <h2 class="grow">Folders</h2>
    <button class="h icon" aria-label="New folder" title="New folder" aria-expanded={naming} onclick={() => ((naming = !naming), (name = ""))}><Icon name="addfolder" size={17} /></button>
  </div>
  {#if naming}
    <form onsubmit={create}>
      <label class="labelled">
        <span class="cut">{hosts.folder === null ? "At the top level" : `Inside ${path(lib, hosts.folder)}`}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="field" placeholder="Folder name" maxlength="60" autofocus bind:value={name} onkeydown={(e) => e.key === "Escape" && (naming = false)} />
      </label>
      <button class="btn solid tall" disabled={!name.trim()}>Create folder</button>
    </form>
  {/if}
  <div class="tree">
    <button class={["h", { on: hosts.folder === null }]} aria-current={hosts.folder === null ? "true" : undefined} onclick={() => hosts.pickFolder(null)}>
      <span class="mut"><Icon name="grid" size={17} /></span><span class="grow">All hosts</span><span class="n">{lib.hosts.length}</span>
    </button>
    {#each tree as { folder: f, depth } (f.id)}
      <button class={["h", { on: hosts.folder === f.id }]} style:padding-left="{10 + depth * 18}px" aria-current={hosts.folder === f.id ? "true" : undefined} onclick={() => hosts.pickFolder(f.id)} oncontextmenu={(e) => hosts.menu(e, hosts.folderMenu(f))}>
        <span style:color={groupColor(chain(lib, f.id)[0]?.color ?? null, app.tokens.dark)}><Icon name="folder" size={17} /></span><span class="grow cut">{f.name}</span><span class="n">{inside(f.id)}</span>
      </button>
    {/each}
  </div>
  <button class="h foot" onclick={() => (hosts.dialog = { kind: "credentials" })}><span class="mut"><Icon name="key" size={17} /></span><span class="grow">Credentials</span><span class="n">{lib.credentials.length}</span></button>
</aside>

<style>
  aside { width: 232px; flex: none; padding: 16px 10px; display: flex; flex-direction: column; gap: 2px; background: var(--side); border-right: 1px solid var(--line); }
  aside[hidden] { display: none; }
  .top { display: flex; align-items: center; padding: 0 4px 10px 10px; }
  .icon { width: 34px; height: 34px; border-radius: 8px; }
  form { display: flex; flex-direction: column; gap: 8px; padding: 0 8px 12px; }
  .tree { flex: 1 1 0; min-height: 0; margin: -3px; padding: 3px; overflow: auto; display: flex; flex-direction: column; gap: 2px; }
  .tree button, .foot { height: 36px; flex: none; padding: 0 10px; display: flex; align-items: center; gap: 10px; border-radius: 8px; }
  .tree .on { background: var(--raise); font-weight: 600; }
  .tree button > .grow { min-width: 48px; }
  .n { font-size: 13px; font-weight: 400; color: var(--mut); }
  .foot { margin-top: 6px; }
</style>
