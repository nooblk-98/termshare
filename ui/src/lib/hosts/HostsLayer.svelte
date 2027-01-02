<script lang="ts">
  // Dialogs and the command palette, over any screen.
  import { app } from "../app.svelte";
  import CredentialDialog from "./CredentialDialog.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import FolderDialog from "./FolderDialog.svelte";
  import { hosts } from "./hosts.svelte";
  import ImportDialog from "./ImportDialog.svelte";
  import KeyGen from "./KeyGen.svelte";
  import NewCredential from "./NewCredential.svelte";
  import Palette from "./Palette.svelte";

  app.addHost = (address, folder) => void hosts.add(address, folder);
  app.editHost = (id) => hosts.hostSettings(id);
  app.importHosts = () => {
    app.route = "hosts";
    hosts.dialog = { kind: "import" };
  };
  app.extra.palette = () => (hosts.palette = true);

  const d = $derived(hosts.dialog);
</script>

{#if d}
  {#key d}
    {#if d.kind === "import"}<ImportDialog />
    {:else if d.kind === "credential" && d.id === null}<NewCredential scope={d.scope} />
    {:else if d.kind === "credential"}<CredentialDialog id={d.id!} />
    {:else if d.kind === "keygen"}<KeyGen scope={d.scope} />
    {:else if d.kind === "put-key"}<KeyGen credential={d.id} />
    {:else if d.kind === "new-folder" || d.kind === "move-host" || d.kind === "move-folder"}<FolderDialog dialog={d} />
    {:else}<DeleteDialog dialog={d} />{/if}
  {/key}
{/if}
{#if hosts.palette}<Palette />{/if}
