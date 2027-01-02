<script lang="ts">
  // Picks a place for a new folder, or moves a host or folder to another one.
  import { untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import { hostsApi } from "./api";
  import { hosts, type HostsDialog } from "./hosts.svelte";
  import { folderTree, path, within } from "./inherit";

  let { dialog }: { dialog: Extract<HostsDialog, { kind: "new-folder" | "move-host" | "move-folder" }> } = $props();
  const lib = $derived(hosts.lib);
  const host = $derived(dialog.kind === "move-host" ? lib.hosts.find((h) => h.id === dialog.id) : undefined);
  const folder = $derived(dialog.kind === "move-folder" ? lib.folders.find((f) => f.id === dialog.id) : undefined);
  const places = $derived(folderTree(lib).filter(({ folder: f }) => !folder || !within(lib, f.id, folder.id)));

  let name = $state("");
  let error = $state("");
  let place = $state(untrack(() => String((dialog.kind === "new-folder" ? dialog.parent : (host?.folder ?? folder?.parent)) ?? "")));

  const close = () => (hosts.dialog = null);
  async function submit() {
    const to = place ? +place : null;
    try {
      if (host) await hostsApi.saveHost({ ...host, folder: to });
      else await hostsApi.saveFolder(folder ? { ...folder, parent: to } : { id: 0, name, parent: to, color: null, profile: null, credentials: [] });
      close();
    } catch (e) {
      error = String(e);
    }
  }
</script>

{#if dialog.kind === "new-folder" || host || folder}
  <Modal title={dialog.kind === "new-folder" ? "New folder" : `Move ${(host ?? folder)!.name}`} {close} {submit} action={dialog.kind === "new-folder" ? "Create folder" : "Move"} disabled={dialog.kind === "new-folder" && !name.trim()}>
    {#if dialog.kind === "new-folder"}
      <!-- svelte-ignore a11y_autofocus -->
      <label class="labelled"><span>Name</span><input class="field" maxlength="60" autofocus bind:value={name} /></label>
    {/if}
    <label class="labelled">
      <span>{dialog.kind === "new-folder" ? "Inside" : "To"}</span>
      <select class="field" bind:value={place}><option value="">Top level</option>{#each places as { folder: f } (f.id)}<option value={String(f.id)}>{path(lib, f.id)}</option>{/each}</select>
    </label>
    {#if dialog.kind !== "new-folder"}<p class="note">It takes over the credentials and agent access of the new place, unless it has its own.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </Modal>
{/if}

<style>
  .error { color: var(--no); }
</style>
