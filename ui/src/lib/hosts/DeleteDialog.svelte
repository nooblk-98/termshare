<script lang="ts">
  // Asks before something is deleted, and says what happens to the rest.
  import { app } from "../app.svelte";
  import Modal from "../ui/Modal.svelte";
  import { hostsApi } from "./api";
  import { hosts, type HostsDialog } from "./hosts.svelte";
  import { count, path, within } from "./inherit";

  let { dialog }: { dialog: Extract<HostsDialog, { kind: "delete-host" | "delete-folder" | "delete-credential" }> } = $props();
  const lib = $derived(hosts.lib);
  const host = $derived(dialog.kind === "delete-host" ? lib.hosts.find((h) => h.id === dialog.id) : undefined);
  const folder = $derived(dialog.kind === "delete-folder" ? lib.folders.find((f) => f.id === dialog.id) : undefined);
  const credential = $derived(dialog.kind === "delete-credential" ? lib.credentials.find((c) => c.id === dialog.id) : undefined);
  let contents = $state(false);

  const hostsIn = $derived(folder ? lib.hosts.filter((h) => within(lib, h.folder, folder.id)).length : 0);
  const foldersIn = $derived(folder ? lib.folders.filter((f) => f !== folder && within(lib, f.id, folder.id)).length : 0);
  const inside = $derived([hostsIn && count(hostsIn, "host"), foldersIn && count(foldersIn, "folder")].filter(Boolean).join(" and "));
  const up = $derived(folder?.parent != null ? path(lib, folder.parent) : "the top level");
  /** Agent access of what moves up, when it changes. */
  const access = $derived(folder?.profile && (folder.parent === null ? app.settings.default_profile : app.config.folder_profiles[folder.parent]?.value));
  const users = $derived(credential ? lib.hosts.filter((h) => h.credentials.includes(credential.id)).length : 0);
  const givers = $derived(credential ? lib.folders.filter((f) => f.credentials.includes(credential.id)).length : 0);

  const close = () => (hosts.dialog = null);
  async function submit() {
    const kept = credential && (credential.auth.kind === "key" ? credential.auth.passphrase : credential.auth.kind === "password" ? credential.auth.secret : "ask");
    // Its password is in the vault and goes too.
    if (kept === "vault" && !(await app.unlockVault())) return;
    const call = host ? hostsApi.deleteHost(host.id) : folder ? hostsApi.deleteFolder(folder.id, contents) : hostsApi.deleteCredential(credential!.id);
    if ((await app.do(call)) === undefined) return;
    if (folder && hosts.folder !== null && !lib.folders.some((f) => f.id === hosts.folder)) hosts.pickFolder(folder.parent);
    close();
  }
</script>

{#if host || folder || credential}
  <Modal title="Delete {(host ?? folder ?? credential)!.name}?" {close} {submit} action="Delete" danger>
    {#if host}
      <p class="mut">It is removed from TermShare. Nothing changes on the server, and its credentials stay saved.{hosts.sessionOf(host.id) ? " The open session keeps running." : ""}</p>
    {:else if credential}
      <p class="mut">
        {credential.global ? "It is global, so no host will be offered it any more. " : ""}{users || givers ? `It is used by ${[givers && count(givers, "folder"), users && count(users, "host")].filter(Boolean).join(" and ")}. Hosts without another credential will ask when you connect.` : credential.global ? "" : "No host or folder uses it."}
        {credential.auth.kind === "key" ? "The key file stays on this PC. A saved passphrase is forgotten." : "A saved password is forgotten."}
      </p>
    {:else if inside}
      <p class="mut">{contents ? `${inside} inside it will be deleted too. Nothing changes on the servers.` : `The ${inside} inside move to ${up}.`}{!contents && access && access !== folder?.profile ? ` Hosts that follow this folder then use the ${access} profile for agents.` : ""}{!contents && folder?.credentials.length ? " They no longer get its credentials." : ""}</p>
      <label><input type="checkbox" bind:checked={contents} />Also delete what is inside</label>
    {:else}
      <p class="mut">It is empty.</p>
    {/if}
  </Modal>
{/if}

<style>
  p { text-wrap: pretty; }
  label { display: flex; align-items: center; gap: 10px; }
  input { width: 16px; height: 16px; margin: 0; accent-color: var(--agent); }
</style>
