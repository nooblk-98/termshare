<script lang="ts">
  import { app } from "../app.svelte";
  import Modal from "../ui/Modal.svelte";
  import { profilesApi } from "./api";

  let { close, done }: { close: () => void; done: (names: string[]) => void } = $props();
  let text = $state("");

  async function read(input: HTMLInputElement) {
    const file = input.files?.[0];
    if (!file) return;
    if (file.size > 1024 * 1024) return app.say("This file is too large to be a list of rules.");
    text = await file.text();
  }
  async function submit() {
    const names = await app.do(profilesApi.import(text));
    if (!names) return;
    app.say(names.length === 1 ? `Imported ${names[0]}` : `Imported ${names.length} profiles`);
    done(names);
  }
</script>

<Modal title="Import rules" {close} {submit} action="Import" disabled={!text.trim()} width={640}>
  <p class="mut">Paste rules exported as JSON or CSV, or choose a file. They are added as new profiles: nothing is replaced and no host uses them yet.</p>
  <input type="file" accept=".json,.csv,application/json,text/csv" aria-label="File with rules" onchange={(e) => read(e.currentTarget)} />
  <textarea aria-label="Rules to import" rows="10" spellcheck="false" bind:value={text}></textarea>
</Modal>

<style>
  textarea { width: 100%; min-height: 80px; resize: vertical; padding: 10px 12px; border-radius: 8px; border: 1px solid var(--line); background: var(--term); color: var(--fg); font: 400 12px/1.6 var(--mono); }
</style>
