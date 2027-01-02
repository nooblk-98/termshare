<script lang="ts">
  // The fields of a credential. The window around it calls `save`.
  import { app } from "../app.svelte";
  import type { Auth } from "../bindings/Auth";
  import type { Credential } from "../bindings/Credential";
  import type { SecretPlace } from "../bindings/SecretPlace";
  import KeyInput from "./KeyInput.svelte";
  import SavedPassword from "../vault/SavedPassword.svelte";
  import { hostsApi, type SecretState } from "./api";
  import { SIGN_IN } from "./inherit";

  let { credential = null, global = false }: { credential?: Credential | null; /** Offer it to every host. */ global?: boolean } = $props();
  let pasted = $state("");

  const placeOf = (a: Auth): SecretPlace => (a.kind === "key" ? a.passphrase : a.kind === "password" ? a.secret : "ask");
  // Only the values at the start: the form is closed after saving.
  // svelte-ignore state_referenced_locally
  let saved = $state.raw(credential);
  // svelte-ignore state_referenced_locally
  let { name, user, auth } = $state(credential ?? { name: "", user: "", auth: { kind: "key", path: "", passphrase: "ask" } as Auth });
  // svelte-ignore state_referenced_locally
  let kind = $state(auth.kind);
  // svelte-ignore state_referenced_locally
  let file = $state(auth.kind === "key" ? auth.path : "");
  // svelte-ignore state_referenced_locally
  let place = $state(placeOf(auth));
  let secret = $state("");
  let replacing = $state(false);
  let error = $state("");
  let kept = $state<SecretState>("none");

  const word = $derived(kind === "key" ? "Passphrase" : "Password");
  const now = $derived<Auth>(kind === "key" ? { kind, path: file.trim(), passphrase: place } : kind === "password" ? { kind, secret: place } : { kind });
  /** The password that is kept still belongs to what the form says. */
  const same = $derived(!!saved && JSON.stringify(saved.auth) === JSON.stringify(now));
  const has = $derived(same && !replacing && (kept === "saved" || kept === "locked"));

  $effect(() => {
    if (!saved || placeOf(saved.auth) === "ask") return;
    hostsApi.secretState(saved.id).then((s) => (kept = s), () => (kept = "unavailable"));
  });

  async function forget() {
    if (!saved || (placeOf(saved.auth) === "vault" && !(await app.unlockVault()))) return;
    try {
      await hostsApi.forgetSecret(saved.id);
      kept = "none";
    } catch (e) {
      error = String(e);
    }
  }

  /** Returns the id, or undefined when something could not be saved; the form then says why. */
  export async function save(): Promise<number | undefined> {
    error = "";
    if (kind === "key" && pasted.trim()) {
      try {
        file = await hostsApi.saveKeyFile(name, pasted);
        pasted = "";
      } catch (e) {
        error = String(e);
        return undefined;
      }
    }
    const store = kind !== "agent" && place !== "ask" && secret !== "";
    const leavesVault = !!saved && !same && placeOf(saved.auth) === "vault";
    if (((store && place === "vault") || leavesVault) && !(await app.unlockVault())) {
      error = `Unlock the vault first. It holds the ${word.toLowerCase()}.`;
      return undefined;
    }
    const next = { id: saved?.id ?? 0, name, user, auth: now, global };
    try {
      next.id = await hostsApi.saveCredential(next);
      saved = next;
    } catch (e) {
      error = String(e);
      return undefined;
    }
    if (store)
      try {
        await hostsApi.saveSecret(next.id, secret);
      } catch (e) {
        error = `The credential is saved, but its ${word.toLowerCase()} is not: ${e}`;
        return undefined;
      }
    secret = "";
    return next.id;
  }
</script>

<label class="labelled"><span>Name</span><input class="field" placeholder="Web admin" maxlength="60" bind:value={name} /></label>
<div class="two">
  <label class="labelled"><span>User</span><input class="field" placeholder="admin" spellcheck="false" autocomplete="off" bind:value={user} /></label>
  <label class="labelled"><span>Sign in with</span><select class="field" bind:value={kind}>{#each Object.entries(SIGN_IN) as [id, label] (id)}<option value={id}>{label}</option>{/each}</select></label>
</div>
{#if kind === "agent"}
  <p class="note">Uses the keys that are loaded in the SSH agent of this PC.</p>
{:else}
  {#if kind === "key"}
    <KeyInput bind:path={file} bind:pasted name={name} />
  {/if}
  <label class="labelled">
    <span>Where to keep the {word.toLowerCase()}</span>
    <select class="field" bind:value={place}>
      <option value="ask">{kind === "key" ? "None, or ask each time" : "Ask each time"}</option>
      <option value="system">{app.windows ? "Windows Credential Manager" : "The system's password store"}</option>
      <option value="vault">TermShare vault</option>
    </select>
  </label>
  {#if place !== "ask"}
    {#if has}
      <div class="kept">
        <span class="grow">{word} saved{kept === "locked" ? " in the locked vault" : ""}</span>
        <SavedPassword credential={saved!.id} {word} inVault={place === "vault"} />
        <button type="button" class="link" onclick={() => (replacing = true)}>Replace</button><button type="button" class="link" onclick={forget}>Forget</button>
      </div>
    {:else}
      <label class="labelled"><span>{same && kept === "saved" ? `New ${word.toLowerCase()}` : word}</span><input class="field" type="password" autocomplete="new-password" placeholder="Leave empty to type it when you connect" bind:value={secret} /></label>
    {/if}
  {/if}
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .kept { min-height: 36px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 14px; }
  .error { color: var(--no); font-size: 13px; }
</style>
