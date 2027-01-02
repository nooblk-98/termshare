<script lang="ts">
  // Change a saved credential.
  import { untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import CredentialForm from "./CredentialForm.svelte";
  import { hosts } from "./hosts.svelte";

  let { id }: { id: number } = $props();
  const credential = untrack(() => hosts.lib.credentials.find((c) => c.id === id) ?? null);
  let global = $state(credential?.global ?? false);
  let form = $state<CredentialForm>();
  const close = () => (hosts.dialog = null);

  async function submit() {
    if ((await form?.save()) !== undefined) close();
  }
</script>

<Modal title="Edit credential" {close} {submit}>
  <CredentialForm bind:this={form} {credential} {global} />
  <label class="check"><input type="checkbox" bind:checked={global} />Global: offer it to every host</label>
</Modal>

<style>
  .check { display: flex; align-items: center; gap: 10px; }
  input { width: 16px; height: 16px; margin: 0; accent-color: var(--agent); }
</style>
