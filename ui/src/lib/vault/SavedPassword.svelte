<script lang="ts">
  // "View" and "Copy" for a saved password. What is shown goes away after 30 seconds, when
  // the window loses focus, and when this is closed.
  import { app } from "../app.svelte";
  import { vault } from "./api";
  import CheckDialog from "./CheckDialog.svelte";
  import { checked, type Check } from "./check";

  let { credential, word, inVault }: { credential: number; word: string; inVault: boolean } = $props();

  let shown = $state("");
  let check = $state.raw<Check | null>(null);
  let timer = 0;

  /** The window lost focus while the check ran. */
  let left = false;

  function hide() {
    clearTimeout(timer);
    shown = "";
  }
  function blur() {
    left = true;
    hide();
  }
  $effect(() => hide);

  const what = $derived(word.toLowerCase());

  async function view() {
    if (shown) return hide();
    if (inVault && !(await app.unlockVault())) return;
    check = await checked(`View the ${what}`, "View", async (proof) => {
      left = false;
      const password = await vault.reveal(credential, proof);
      // Windows takes the focus for a passkey. After typing, losing it means they left.
      if (left && proof !== null) return;
      hide();
      shown = password;
      timer = window.setTimeout(hide, 30_000);
    });
  }

  async function copy() {
    if (inVault && !(await app.unlockVault())) return;
    check = await checked(`Copy the ${what}`, "Copy", async (proof) => {
      await vault.copy(credential, proof);
      app.say("Copied. It is taken off the clipboard in 30 seconds.");
    });
  }
</script>

<svelte:window onblur={blur} />

<button type="button" class="link" aria-label="{shown ? 'Hide' : 'View'} the {what}" onclick={view}>{shown ? "Hide" : "View"}</button>
<button type="button" class="link" aria-label="Copy the {what}" onclick={copy}>Copy</button>
{#if shown}<output class="mono pick" aria-label={word}>{shown}</output>{/if}
{#if check}
  <CheckDialog {check} close={() => (check = null)} />
{/if}

<style>
  output { order: 1; width: 100%; padding: 7px 10px; border: 1px solid var(--line); border-radius: 6px; overflow-wrap: anywhere; white-space: pre-wrap; user-select: text; }
</style>
