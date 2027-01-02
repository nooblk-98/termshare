<script lang="ts">
  // Unlocking or creating the vault, over any screen. Other areas call `app.unlockVault`.
  import { app } from "../app.svelte";
  import Modal from "../ui/Modal.svelte";
  import { vault } from "./api";
  import NewPassword from "./NewPassword.svelte";

  let ask = $state.raw<{ create: boolean; done: (open: boolean) => void } | null>(null);
  let password = $state("");
  let again = $state("");
  let error = $state("");
  let busy = $state(false);
  /** Windows Hello is set up for this vault. */
  let hello = $state(false);
  /** This PC has Windows Hello, and it does not open the vault yet. */
  let offerHello = $state(false);
  let useHello = $state(true);
  let waiting: Promise<boolean> | null = null;

  app.unlockVault = () => (waiting ??= open().finally(() => (waiting = null)));

  async function open(): Promise<boolean> {
    const state = await app.do(vault.state());
    if (!state) return false;
    if (state.exists && state.open) return true;
    const from = document.activeElement as HTMLElement | null;
    hello = state.exists && state.hello;
    offerHello = state.hello_available && !hello;
    useHello = true;
    const opened = await new Promise<boolean>((done) => {
      ask = { create: !state.exists, done };
      if (hello) void withHello();
    });
    requestAnimationFrame(() => from?.focus());
    return opened;
  }

  function finish(opened: boolean) {
    const done = ask?.done;
    ask = null;
    password = again = error = "";
    done?.(opened);
  }

  async function withHello() {
    busy = true;
    error = "";
    try {
      await vault.unlockHello();
      finish(true);
    } catch (e) {
      // The master password still works.
      error = String(e);
    }
    busy = false;
  }

  async function submit() {
    if (!ask) return;
    if (ask.create && password !== again) {
      error = "The two passwords are not the same.";
      return;
    }
    busy = true;
    error = "";
    try {
      await (ask.create ? vault.create(password) : vault.unlock(password));
      // The vault is open whatever Windows Hello says to this.
      if (offerHello && useHello) void app.do(vault.enableHello());
      finish(true);
    } catch (e) {
      error = String(e);
      if (!ask.create) password = "";
    }
    busy = false;
  }
</script>

{#if ask}
  <!-- Cancel waits for a running check: it would open the vault anyway. -->
  <Modal title={ask.create ? "Create your vault" : "Unlock the vault"} close={() => busy || finish(false)} {submit}
    action={ask.create ? (busy ? "Creating…" : "Create vault") : busy ? "Unlocking…" : "Unlock"} disabled={busy || !password || (ask.create && !again)}>
    {#if ask.create}
      <p class="mut">The vault is one encrypted file on this PC. A master password of your choice opens it.</p>
      <NewPassword bind:value={password} bind:again focus />
    {:else}
      <!-- svelte-ignore a11y_autofocus -->
      <input class="field" type="password" aria-label="Master password" placeholder="Master password" autocomplete="off" autofocus bind:value={password} />
    {/if}
    {#if offerHello}<label class="offer"><input type="checkbox" bind:checked={useHello} />Unlock with Windows Hello from now on</label>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if hello}<button type="button" class="btn tall" disabled={busy} onclick={withHello}>Use Windows Hello</button>{/if}
  </Modal>
{/if}

<style>
  .error { color: var(--no); }
  .offer { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .offer input { margin: 0; accent-color: var(--agent); }
</style>
