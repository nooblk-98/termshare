<script lang="ts">
  // How a new host signs in: as its folder says, a password, an SSH key or the SSH agent.
  // Each can be a saved credential, and a password or key can be new.
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import Segmented from "../ui/Segmented.svelte";
  import { hosts } from "./hosts.svelte";
  import { available, folderCredential, globalCredential } from "./inherit";
  import KeyInput from "./KeyInput.svelte";
  import { method, type Filled, type Method } from "./newHost";

  let { f, folder, set, passphrase = $bindable(), pasted = $bindable() }: {
    f: Filled;
    folder: number | null;
    set: (patch: Partial<Filled>) => void;
    passphrase: string;
    /** Text of a key that is not a file yet. */
    pasted: string;
  } = $props();

  const WAYS = [["folder", "Default"], ["password", "Password"], ["key", "SSH key"], ["agent", "SSH agent"]] as const;
  const id = $props.id();
  const lib = $derived(hosts.lib);
  const way = $derived(method(f.cred, lib.credentials));
  const saved = $derived(available(lib, folder).filter((c) => c.auth.kind === way));
  const inFolder = $derived(folderCredential(lib, folder)?.credential);
  const fallback = $derived(inFolder ?? globalCredential(lib));
  const place = $derived(app.settings.vault.keep_new === "vault" ? "the TermShare vault" : app.windows ? "Windows Credential Manager" : "the system's password store");
  let shown = $state(false);

  const about = (c: Credential) => [c.name, c.auth.kind === "key" ? c.auth.path.split(/[\\/]/).pop() : c.user].filter((x, i) => x && (!i || x !== c.name)).join(" · ");
  function choose(next: Method) {
    const first = available(lib, folder).find((c) => c.auth.kind === next);
    // A password is usually typed anew; a key is usually one already saved.
    set({ cred: next === "folder" ? "folder" : next === "password" ? "password" : first ? String(first.id) : next });
  }
</script>

<div class="labelled ways">
  <span>Sign in with</span>
  <Segmented label="Sign in with" value={way} options={WAYS} change={choose} />
</div>

{#if way === "folder"}
  <p class="note">{fallback ? `Uses the ${inFolder ? "folder’s" : "global"} credential, ${fallback.name}.` : "Uses your SSH keys, or asks when connecting."}</p>
{:else}
  {#if saved.length || way === "agent"}
    <label class="labelled">
      <span>{way === "password" ? "Password from" : way === "key" ? "Key" : "Agent login"}</span>
      <select class="field" value={f.cred} onchange={(e) => set({ cred: e.currentTarget.value })}>
        {#if way === "password"}<option value="password">A new password</option>{/if}
        {#if way === "key"}<option value="key">A key file not saved yet</option>{/if}
        {#if way === "agent"}<option value="agent">Any key the agent holds</option>{/if}
        {#each saved as c (c.id)}<option value={String(c.id)}>{about(c)}</option>{/each}
      </select>
    </label>
  {/if}

  {#if f.cred === "password"}
    <div class="labelled">
      <span class="row"><label class="grow" for="{id}-pw">Password</label><button type="button" class="link" aria-pressed={shown} onclick={() => (shown = !shown)}>{shown ? "Hide" : "Show"}</button></span>
      <input id="{id}-pw" class="field" type={shown ? "text" : "password"} autocomplete="new-password" spellcheck="false" placeholder="Leave empty to type it when you connect" value={f.password} oninput={(e) => set({ password: e.currentTarget.value })} />
    </div>
    {#if f.password}<p class="note">Saved in {place}. Agents never see it.</p>{/if}
  {:else if f.cred === "key"}
    <KeyInput path={f.key} change={(key) => set({ key })} bind:pasted name={f.name || f.address} />
    <label class="labelled"><span>Passphrase</span><input class="field" type="password" autocomplete="new-password" placeholder="Only if the key has one" bind:value={passphrase} /></label>
    {#if passphrase}<p class="note">Saved in {place}. Agents never see it.</p>{/if}
  {:else if way === "agent"}
    <p class="note">Uses the keys loaded in the SSH agent of this PC.</p>
  {/if}
{/if}

<style>
  .ways :global([role="group"]) { display: flex; }
  .ways :global([role="group"] button) { flex: 1; padding: 0 4px; text-align: center; }
</style>
