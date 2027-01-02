<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { Auth } from "../bindings/Auth";
  import type { KeyInfo } from "../bindings/KeyInfo";
  import Icon from "../ui/Icon.svelte";
  import Modal from "../ui/Modal.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { hostsApi } from "./api";
  import { hosts, type Scope } from "./hosts.svelte";
  import KeepIn from "./KeepIn.svelte";
  import { attach, scopeKey, scopeName } from "./scope";
  import ScopeSelect from "./ScopeSelect.svelte";

  let { scope = { kind: "global" } }: { scope?: Scope } = $props();
  const id = $props.id();

  let kind = $state<Auth["kind"]>("password");
  let to = $state(untrack(() => scopeKey(scope)));
  let name = $state("");
  let user = $state("");
  let secret = $state("");
  let show = $state(false);
  let made = $state(false);
  let place = $state<"system" | "vault">(app.settings.vault.keep_new === "vault" ? "vault" : "system");
  let ask = $state(false);
  let error = $state("");
  let busy = $state(false);

  // The key: pasted text, or a file of this PC.
  let pasted = $state("");
  let file = $state("");
  let key = $state.raw<KeyInfo | null>(null);
  let files = $state.raw<string[]>([]);
  void hostsApi.keyFiles().then((k) => (files = k), () => {});

  const close = () => (hosts.dialog = null);
  const login = $derived(user.trim() || (kind === "password" ? "root" : "deploy"));
  const auto = $derived([login, scopeName(to)].filter(Boolean).join(", ").slice(0, 60));
  /** There is something that could be kept. */
  const keeps = $derived(kind === "password" || (kind === "key" && !!key?.protected));

  /** Say what a key is. Pasted text stays in the box until it is a whole key. */
  async function inspect(path: string | null, text: string | null) {
    error = "";
    try {
      const found = await hostsApi.inspectKey(path, text);
      // A newer paste or pick may have come in the meantime.
      if (text !== null ? text !== pasted : path !== file) return;
      key = found;
      secret = "";
    } catch (e) {
      key = null;
      error = String(e);
    }
  }

  function paste() {
    if (/-----END [A-Z ]*PRIVATE KEY-----|^(ssh-|ecdsa-|PuTTY)/.test(pasted.trim())) void inspect(null, pasted);
    else error = "";
  }

  function choose(path: string) {
    (file = path), (pasted = "");
    void inspect(path, null);
  }

  async function browse() {
    const chosen = await app.do(hostsApi.pickKeyFile());
    if (chosen) choose(chosen);
  }

  function replace() {
    (key = null), (pasted = ""), (file = ""), (secret = ""), (error = "");
  }

  /** What was already saved, so that another try updates it instead of adding one. */
  let saved = 0;

  function strong() {
    const letters = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789-_.";
    let out = "";
    while (out.length < 24) for (const b of crypto.getRandomValues(new Uint8Array(48))) if (b < 236 && out.length < 24) out += letters[b % 59];
    (secret = out), (show = true), (made = true), (ask = false), (error = "");
  }

  async function submit() {
    error = "";
    if (kind === "password" && !ask && !secret) return void (error = "Type a password, or let TermShare ask each time.");
    if (kind === "key" && !key) return void (error ||= "Add a key first.");
    const keep = keeps && !ask && secret !== "";
    if (keep && place === "vault" && !(await app.unlockVault())) return void (error = "Unlock the vault first.");
    busy = true;
    const where = keep ? place : "ask";
    try {
      if (kind === "key" && pasted) {
        file = await hostsApi.saveKeyFile(name.trim() || auto, pasted);
        pasted = "";
      }
      const auth: Auth = kind === "key" ? { kind, path: file, passphrase: where } : kind === "password" ? { kind, secret: where } : { kind };
      saved = await hostsApi.saveCredential({ id: saved, name: name.trim() || auto, user: kind === "password" ? login : user.trim(), auth, global: to === "global" });
      if (keep) await hostsApi.saveSecret(saved, secret);
      await attach(saved, to);
      hosts.picked = saved;
      close();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
</script>

<Modal title="New credential" width={560} {close} {submit} disabled={busy}>
  <Segmented label="Sign in with" value={kind} options={[["password", "Password"], ["key", "SSH key"], ["agent", "SSH agent"]]} change={(next) => ((kind = next), (secret = ""), (error = ""), (made = false))} />

  {#if kind === "agent"}
    <p class="mut">Uses the keys already loaded in the SSH agent of this PC. TermShare stores nothing.</p>
    <label class="labelled"><span>User</span><input class="field mono" placeholder="deploy" spellcheck="false" autocomplete="off" bind:value={user} /></label>
  {:else if kind === "password"}
    <div class="two">
      <label class="labelled"><span>User</span><input class="field mono" placeholder="root" spellcheck="false" autocomplete="off" bind:value={user} /></label>
      <div class="labelled">
        <label for="{id}-pw">Password</label>
        <div class="row secret"><input id="{id}-pw" class="field mono" type={show ? "text" : "password"} autocomplete="new-password" bind:value={secret} oninput={() => (made = false)} /><button type="button" class="btn" aria-pressed={show} onclick={() => (show = !show)}>{show ? "Hide" : "Show"}</button></div>
        <button type="button" class="link note start" onclick={strong}>Generate a strong one</button>
        {#if made}<p class="note" role="status">Set this password on the server too. TermShare only saves it.</p>{/if}
      </div>
    </div>
  {:else}
    {#if !key}
      <div class="drop">
        <textarea aria-label="Private key" class="mono" rows="5" placeholder="Paste a private key" spellcheck="false" autocomplete="off" bind:value={pasted} oninput={paste}></textarea>
        <div class="row bar">
          <button type="button" class="btn" onclick={browse}>Choose file…</button>
          <button type="button" class="btn" onclick={() => (hosts.dialog = { kind: "keygen", scope })}>Generate a new key</button>
        </div>
      </div>
      {#if files.length}
        <div class="found"><span class="note">On this PC:</span>{#each files.slice(0, 4) as f (f)}<button type="button" class="btn small" title={f} onclick={() => choose(f)}>{f.split("/").pop()}</button>{/each}</div>
      {/if}
    {:else}
      <div class="known">
        <span class="ok"><Icon name="key" size={19} /></span>
        <div class="grow" role="status"><b>{key.kind} key</b><span class="note cut">{[file || "Pasted, saved in .ssh\\termshare", key.protected ? "protected by a passphrase" : "no passphrase"].join(", ")}</span></div>
        <button type="button" class="btn" onclick={replace}>Replace</button>
      </div>
      {#if !key.protected}<p class="note">Without a passphrase, anyone who copies the file can use the key.</p>{/if}
    {/if}
    <div class={{ two: key?.protected && !ask }}>
      <label class="labelled"><span>User</span><input class="field mono" placeholder="deploy" spellcheck="false" autocomplete="off" bind:value={user} /></label>
      {#if key?.protected && !ask}
        <label class="labelled"><span>Passphrase</span><input class="field mono" type="password" autocomplete="new-password" placeholder="Empty: type it when you connect" bind:value={secret} /></label>
      {/if}
    </div>
  {/if}

  {#if keeps}
    <KeepIn bind:place bind:ask
      system={kind === "password" ? "Only for your Windows account on this PC." : "The key stays on this PC. Windows keeps its passphrase."}
      vault={kind === "password" ? "Encrypted by TermShare under your master password." : "The key stays on this PC. The vault keeps its passphrase."}
      askText={kind === "password" ? "Don't keep it, ask each time" : "Don't keep the passphrase, ask each time"} />
  {/if}

  <div class="two">
    <ScopeSelect bind:value={to} />
    <label class="labelled"><span>Name</span><input class="field" placeholder={auto} maxlength="60" spellcheck="false" bind:value={name} /></label>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#snippet extra()}<span class="note">Agents never see credentials.</span>{/snippet}
</Modal>

<style>
  .two { display: grid; grid-template-columns: 1fr 1.5fr; gap: 14px; align-items: start; }
  label { font-size: 13px; }
  .labelled > label { color: var(--mut); }
  .secret { gap: 6px; }
  .start { align-self: flex-start; }
  .drop { border: 1px dashed var(--mut); border-radius: 12px; background: var(--bg); overflow: hidden; }
  textarea { display: block; width: 100%; padding: 12px 14px; border: 0; resize: none; background: transparent; color: var(--fg); font-size: 12px; white-space: pre; user-select: text; }
  .bar { gap: 8px; padding: 10px; border-top: 1px solid var(--line); }
  .found { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .known { padding: 12px 10px 12px 15px; display: flex; align-items: center; gap: 13px; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); }
  .known b, .known .note { display: block; }
  .ok { color: var(--ok); }
  .error { color: var(--no); font-size: 13px; }
</style>
