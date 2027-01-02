<script lang="ts">
  // Make a new key, then put its public half on the servers it is for.
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { KeyInfo } from "../bindings/KeyInfo";
  import type { KeyKind } from "../bindings/KeyKind";
  import type { KeyPair } from "../bindings/KeyPair";
  import SavedPassword from "../vault/SavedPassword.svelte";
  import Modal from "../ui/Modal.svelte";
  import { hostsApi } from "./api";
  import { hosts, type Scope } from "./hosts.svelte";
  import KeepIn from "./KeepIn.svelte";
  import { offers } from "./inherit";
  import { attach, scopeKey, scopeName } from "./scope";
  import ScopeSelect from "./ScopeSelect.svelte";

  /** With `credential`, the key is there already and only goes to the servers. */
  let { scope = { kind: "global" }, credential = null }: { scope?: Scope; credential?: number | null } = $props();

  const TYPES: [KeyKind, string, string][] = [
    ["ed25519", "ED25519", "Recommended. Short, fast, and fine for most servers."],
    ["rsa", "RSA 4096", "For older servers and network equipment."],
    ["ecdsa", "ECDSA P-256", "When a security policy asks for a NIST curve."],
  ];

  let type = $state<KeyKind>("ed25519");
  let to = $state(untrack(() => scopeKey(scope)));
  let user = $state("");
  let place = $state<"system" | "vault">(app.settings.vault.keep_new === "vault" ? "vault" : "system");
  let ask = $state(false);
  let passphrase = $state("");
  let error = $state("");
  let busy = $state(false);

  /** Only show the keys: nothing is saved or linked. */
  let loose = $state(false);
  let comment = $state("");
  /** The pair made that way. Gone when the dialog closes. */
  let pair = $state.raw<KeyPair | null>(null);

  let made = $state(untrack(() => credential));
  let info = $state.raw<KeyInfo | null>(null);
  const kept = $derived(hosts.lib.credentials.find((c) => c.id === made));
  const path = $derived(kept?.auth.kind === "key" ? kept.auth.path : "");
  $effect(() => {
    if (path) hostsApi.inspectKey(path, null).then((i) => (info = i), (e) => (error = String(e)));
  });

  const close = () => {
    if (made !== null) hosts.picked = made;
    hosts.dialog = null;
  };

  // ---------- making ----------

  async function make() {
    error = "";
    if (loose) {
      if (passphrase && passphrase.length < 8) return void (error = "Use at least 8 characters, or leave it empty.");
      busy = true;
      try {
        pair = await hostsApi.generatePair(type, comment, passphrase || null);
        passphrase = "";
      } catch (e) {
        error = String(e);
      }
      busy = false;
      return;
    }
    if (ask && passphrase.length < 8) return void (error = "Use at least 8 characters.");
    const where = ask ? "ask" : place;
    if (where === "vault" && !(await app.unlockVault())) return void (error = "Unlock the vault first.");
    busy = true;
    try {
      const login = user.trim() || "deploy";
      const name = [login, scopeName(to)].filter(Boolean).join(", ").slice(0, 60);
      const id = await hostsApi.generateKey(name, login, type, where, ask ? passphrase : null, to === "global");
      passphrase = "";
      await attach(id, to);
      made = id;
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }

  // ---------- putting it on the servers ----------

  const targets = $derived(made === null ? [] : hosts.lib.hosts.filter((h) => offers(hosts.lib, h).some((o) => o.credential.id === made)));
  let off = $state<Record<number, boolean>>({});
  let put = $state<Record<number, "busy" | "ok" | string>>({});
  const todo = $derived(targets.filter((h) => !off[h.id] && put[h.id] !== "ok"));
  const adding = $derived(Object.values(put).includes("busy"));
  const failed = $derived(todo.length > 0 && todo.every((h) => put[h.id] && put[h.id] !== "busy"));

  async function install() {
    if (adding || made === null) return;
    // A sign-in may need a password the vault holds.
    const vaulted = todo.some((h) => offers(hosts.lib, h).some((o) => o.credential.id !== made && o.credential.auth.kind !== "agent" && (o.credential.auth.kind === "key" ? o.credential.auth.passphrase : o.credential.auth.secret) === "vault"));
    if (vaulted && !(await app.unlockVault())) return;
    for (const h of [...todo]) {
      put[h.id] = "busy";
      try {
        await hostsApi.putKey(made, h.id);
        put[h.id] = "ok";
      } catch (e) {
        put[h.id] = String(e);
      }
    }
  }

  async function copy(text: string, what = "Public key") {
    try {
      await navigator.clipboard.writeText(text);
      app.say(`${what} copied.`);
    } catch {
      app.say("Could not copy. Select the text instead.");
    }
  }
</script>

{#if pair}
  <Modal title="Your key pair" width={560} {close}>
    <p class="mut">Nothing was saved. Copy what you need now: closing this discards both keys.</p>
    <div class="public">
      <div class="row"><b class="grow">Private key</b><button type="button" class="btn small" onclick={() => copy(pair!.private, "Private key")}>Copy</button></div>
      <code class="mono pick lines">{pair.private}</code>
    </div>
    <div class="public">
      <div class="row"><b class="grow">Public key</b><button type="button" class="btn small" onclick={() => copy(pair!.public)}>Copy</button></div>
      <code class="mono pick">{pair.public}</code>
    </div>
  </Modal>
{:else if made === null}
  <Modal title="Generate a key" width={560} {close} submit={make} action={busy ? "Generating…" : "Generate key"} disabled={busy}>
    <div class="types" role="radiogroup" aria-label="Key type">
      {#each TYPES as [value, name, text] (value)}
        <label class={{ on: type === value }}>
          <input type="radio" name="kind" {value} bind:group={type} />
          <span><b>{name}</b><span class="note">{text}</span></span>
        </label>
      {/each}
    </div>
    <label class="loose"><input type="checkbox" bind:checked={loose} />Just show me the keys, without saving them or linking them to anything</label>
    {#if loose}
      <div class="two">
        <label class="labelled"><span>Comment</span><input class="field mono" placeholder="optional" spellcheck="false" autocomplete="off" bind:value={comment} /></label>
        <label class="labelled"><span>Passphrase</span><input class="field mono" type="password" placeholder="optional" autocomplete="new-password" bind:value={passphrase} /></label>
      </div>
    {:else}
    <div class="two">
      <label class="labelled"><span>User</span><input class="field mono" placeholder="deploy" spellcheck="false" autocomplete="off" bind:value={user} /></label>
      <ScopeSelect bind:value={to} />
    </div>
    <KeepIn bind:place bind:ask system="The key stays on this PC. Windows keeps its passphrase." vault="The key stays on this PC. The vault keeps its passphrase." askText="I'll set my own passphrase and type it each time" />
    {#if ask}
      <label class="labelled"><span>Your passphrase</span><input class="field mono" type="password" autocomplete="new-password" bind:value={passphrase} /></label>
    {/if}
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#snippet extra()}<span class="note">{loose ? "" : ask ? "The key stays on this PC." : "A strong passphrase is made for you."}</span>{/snippet}
  </Modal>
{:else}
  <Modal title={credential === null ? "Your key is ready" : "Add to servers"} width={560} {close} cancel={failed || targets.some((h) => put[h.id] === "ok") || !todo.length ? "Done" : "Not now"}
    submit={todo.length ? install : undefined} action={adding ? "Adding…" : failed ? "Try again" : `Add to ${todo.length} ${todo.length === 1 ? "server" : "servers"}`} disabled={adding}>
    {#if info?.public}
      <div class="public">
        <div class="row"><b class="grow">Public key</b><button type="button" class="btn small" onclick={() => copy(info!.public!)}>Copy</button></div>
        <code class="mono pick">{info.public}</code>
        <p class="note">This half is safe to share. The private half stays in {path}.</p>
      </div>
    {/if}
    {#if made !== null && path}
      <div class="private"><b class="grow">Private key</b><SavedPassword credential={made} word="Private key" privateKey /></div>
    {/if}
    <div>
      <b>Put it on your servers</b>
      <p class="mut">TermShare signs in the way each host does today and adds the public key for {kept?.user || "that account"}.</p>
    </div>
    {#if targets.length}
      <ul>
        {#each targets as h (h.id)}
          <li>
            <label class="grow"><input type="checkbox" checked={!off[h.id]} disabled={adding || put[h.id] === "ok"} onchange={() => (off[h.id] = !off[h.id])} />{h.name}</label>
            <span class={["note", put[h.id] === "ok" ? "ok" : put[h.id] && put[h.id] !== "busy" ? "error" : ""]} role="status">{put[h.id] === "busy" ? "Adding" : put[h.id] === "ok" ? "Added" : (put[h.id] ?? "")}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="mut">No host is offered this key yet.</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </Modal>
{/if}

<style>
  .types { border: 1px solid var(--line); border-radius: 12px; background: var(--bg); overflow: hidden; }
  .types label { min-height: 54px; padding: 8px 14px; display: flex; align-items: center; gap: 13px; cursor: pointer; }
  .types label + label { border-top: 1px solid var(--line); }
  .types label.on { background: var(--raise); }
  input[type="radio"], input[type="checkbox"] { width: 16px; height: 16px; margin: 0; flex: none; accent-color: var(--agent); }
  .types b, .types .note { display: block; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
  .public { padding: 13px 14px; display: flex; flex-direction: column; gap: 8px; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); }
  code { max-height: 66px; overflow: auto; font-size: 12px; overflow-wrap: anywhere; user-select: all; }
  .loose { display: flex; align-items: center; gap: 10px; }
  .lines { max-height: 150px; white-space: pre-wrap; }
  .private { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; }
  ul { list-style: none; max-height: 220px; overflow: auto; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); }
  li { min-height: 44px; padding: 8px 14px; display: flex; align-items: center; gap: 13px; }
  li + li { border-top: 1px solid var(--line); }
  li label { display: flex; align-items: center; gap: 13px; font-weight: 500; }
  .error { color: var(--no); font-size: 13px; }
  .ok { color: var(--ok); }
</style>
