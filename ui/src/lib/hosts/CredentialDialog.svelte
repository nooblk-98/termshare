<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import CredentialForm from "./CredentialForm.svelte";
  import { hosts } from "./hosts.svelte";

  let { id }: { id: number | null } = $props();
  const credential = untrack(() => hosts.lib.credentials.find((c) => c.id === id) ?? null);
  let form = $state<CredentialForm>();
  const close = () => (hosts.dialog = null);
  const submit = async () => (await form?.save()) !== undefined && close();
</script>

<Modal title={credential ? "Edit credential" : "New credential"} {close} {submit}>
  <CredentialForm bind:this={form} {credential} />
</Modal>
