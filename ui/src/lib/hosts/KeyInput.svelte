<script lang="ts">
  // The private key of a credential: a file on this PC, or text to paste that is kept as one.
  import { app } from "../app.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { hostsApi } from "./api";

  let { path = $bindable(), change, pasted = $bindable(), name }: {
    path: string;
    change?: (path: string) => void;
    /** The pasted key. The form saves it as a file when it is saved. */
    pasted: string;
    /** What the file of a pasted key is named after. */
    name: string;
  } = $props();
  const id = $props.id();

  let way = $state<"file" | "paste">("file");
  let files = $state.raw<string[]>([]);
  void hostsApi.keyFiles().then((k) => (files = k), () => {});

  function set(next: string) {
    path = next;
    change?.(next);
  }
  function pick(next: "file" | "paste") {
    way = next;
    // What is not shown must not be saved.
    if (next === "file") pasted = "";
  }
  async function browse() {
    const chosen = await app.do(hostsApi.pickKeyFile());
    if (chosen) set(chosen);
  }
</script>

<div class="labelled">
  <span class="row"><label class="grow" for="{id}-key">{way === "file" ? "Key file" : "Private key"}</label><Segmented label="Where the key is" value={way} options={[["file", "File"], ["paste", "Paste"]]} change={pick} /></span>
  {#if way === "file"}
    <div class="row pickrow">
      <input id="{id}-key" class="field mono grow" list="{id}-files" placeholder={app.windows ? "C:\\Users\\you\\.ssh\\id_ed25519" : "~/.ssh/id_ed25519"} autocomplete="off" spellcheck="false" value={path} oninput={(e) => set(e.currentTarget.value)} />
      <button type="button" class="btn tall" onclick={browse}>Browse…</button>
    </div>
    <datalist id="{id}-files">{#each files as k (k)}<option value={k}></option>{/each}</datalist>
    {#if files.length && !path}
      <div class="found">{#each files.slice(0, 4) as k (k)}<button type="button" class="btn small" title={k} onclick={() => set(k)}>{k.split("/").pop()}</button>{/each}</div>
    {/if}
  {:else}
    <textarea id="{id}-key" class="field mono" rows="6" placeholder={"-----BEGIN OPENSSH PRIVATE KEY-----\n…\n-----END OPENSSH PRIVATE KEY-----"} autocomplete="off" spellcheck="false" bind:value={pasted}></textarea>
    <p class="note">Saved as a file in the .ssh\termshare folder of this PC. Agents never see it.</p>
  {/if}
</div>

<style>
  .row { gap: 8px; }
  label { font-size: 13px; color: var(--mut); }
  .field.mono { font-size: 13px; }
  textarea.field { height: auto; padding: 8px 10px; resize: vertical; font-size: 12px; white-space: pre; user-select: text; }
  .found { display: flex; flex-wrap: wrap; gap: 6px; }
</style>
