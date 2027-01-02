<script lang="ts">
  // Asks for the master password or PIN, once for each thing it is needed for.
  import Modal from "../ui/Modal.svelte";
  import type { Check } from "./check";

  let { check, close }: { check: Check; close: () => void } = $props();

  let typed = $state("");
  let error = $state("");
  let busy = $state(false);

  /** Gives the focus back to the button that opened this. */
  const opener = document.activeElement as HTMLElement | null;
  function done() {
    typed = "";
    close();
    requestAnimationFrame(() => opener?.focus());
  }

  async function submit() {
    busy = true;
    error = "";
    const proof = typed;
    typed = "";
    try {
      await check.run(proof);
      done();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
</script>

<Modal title={check.title} close={() => !busy && done()} {submit} action={check.action} disabled={busy || !typed} width={400}>
  <label class="labelled"><span>{check.word}</span>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="field" type="password" autocomplete="off" inputmode={check.word === "PIN" ? "numeric" : "text"} autofocus bind:value={typed} />
  </label>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</Modal>

<style>
  .error { color: var(--no); font-size: 13px; }
</style>
