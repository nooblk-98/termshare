<script lang="ts">
  // Everything about one credential, beside the list.
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { KeyInfo } from "../bindings/KeyInfo";
  import type { SecretPlace } from "../bindings/SecretPlace";
  import Icon from "../ui/Icon.svelte";
  import { vault } from "../vault/api";
  import CheckDialog from "../vault/CheckDialog.svelte";
  import { checked, type Check } from "../vault/check";
  import SavedPassword from "../vault/SavedPassword.svelte";
  import { hostsApi, type SecretState } from "./api";
  import { hosts } from "./hosts.svelte";
  import { offers, path, placeOf, SIGN_IN } from "./inherit";

  let { credential: c, info, unreadable }: { credential: Credential; /** What its key is, once read. */ info: KeyInfo | null; unreadable: string } = $props();

  const lib = $derived(hosts.lib);
  const word = $derived(c.auth.kind === "key" ? "Passphrase" : "Password");
  const place = $derived(placeOf(c));
  let kept = $state<SecretState | null>(null);
  let moving = $state(false);
  let check = $state.raw<Check | null>(null);

  function look() {
    if (place !== "ask") hostsApi.secretState(c.id).then((s) => (kept = s), () => (kept = "unavailable"));
  }
  $effect(look);
  $effect(() => vault.onChange(look));

  /** Hosts that sign in with it unless another is picked. */
  const uses = $derived(lib.hosts.filter((h) => offers(lib, h).some((o) => o.default && o.credential.id === c.id)));
  const offered = $derived(
    c.global
      ? "Every host"
      : [...lib.folders.filter((f) => f.credentials.includes(c.id)).map((f) => path(lib, f.id)), ...lib.hosts.filter((h) => h.credentials.includes(c.id)).map((h) => h.name)].join(", ") || "Nothing yet",
  );

  const where = $derived.by(() => {
    if (c.auth.kind === "agent") return { icon: null, name: "SSH agent", why: "The SSH agent on this PC holds the key." };
    if (place === "ask") return { icon: null, name: "Not kept", why: `TermShare does not save the ${word.toLowerCase()}. It is typed when it is asked for.` };
    if (place === "vault") return { icon: "vault" as const, name: "Vault", why: "Encrypted by TermShare. Opened with your master password." };
    return { icon: "win" as const, name: app.windows ? "Windows, on this PC" : "This computer", why: app.windows ? "In Windows Credential Manager, for your Windows account only." : "In the system's password store." };
  });

  const other = $derived<SecretPlace>(place === "system" ? "vault" : "system");
  const otherName = $derived(other === "vault" ? "Vault" : app.windows ? "Windows" : "this computer");

  async function move() {
    moving = false;
    // Either way the vault is one end of the move.
    if (!(await app.unlockVault())) return;
    const to = other;
    // Out of the vault, other programs can read it, so that passes the check.
    if (to === "vault") await app.do(vault.move(c.id, to, null));
    else check = await checked("Move it out of the vault", "Move", (proof) => vault.move(c.id, to, proof), true);
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(info!.public!);
      app.say("Public key copied.");
    } catch {
      app.say("Could not copy. Select the text instead.");
    }
  }

  const when = (at: string | null) => (at ? new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "short" }) : "Never connected");
</script>

<aside aria-label={c.name}>
  <header>
    <div class="grow">
      <h2>{c.name}</h2>
      <div class="mut">{[c.user, c.auth.kind === "key" && info ? `${info.kind} key` : SIGN_IN[c.auth.kind]].filter(Boolean).join(", ")}</div>
    </div>
    <button class="h icon close" aria-label="Close" title="Close" onclick={() => (hosts.picked = null)}><Icon name="close" /></button>
  </header>

  <div class="body">
    {#if place !== "ask" && (kept === "saved" || kept === "locked")}
      <section class="plain">
        <div class="secret"><span class="grow mono">{"•".repeat(14)}</span><SavedPassword credential={c.id} {word} inVault={place === "vault"} /></div>
        <p class="note">{kept === "locked" ? "Unlock the vault to see it." : `Shows and copies pass the check you chose in Settings.`}</p>
      </section>
    {/if}
    {#if c.auth.kind === "key"}
      <section class="plain">
        {#if info?.public}
          <div class="public">
            <div class="row"><b class="grow">Public key</b><button class="btn small" onclick={copy}>Copy</button></div>
            <code class="mono pick">{info.public}</code>
          </div>
        {:else if unreadable}<p class="error">{unreadable}</p>
        {:else if info}<p class="note">The public half is not known: there is no .pub file beside the key.</p>{/if}
      </section>
    {/if}

    {#if c.auth.kind === "key" && !unreadable}
      <section class="plain">
        <div class="secret"><b class="grow">Private key</b><SavedPassword credential={c.id} word="Private key" privateKey /></div>
        <p class="note">{info?.protected ? "It is still locked with its passphrase." : "It has no passphrase: anyone with this text can use it."}</p>
      </section>
    {/if}

    <section>
      <h3>Kept in</h3>
      <div class="where">
        {#if where.icon}<span class="badge"><Icon name={where.icon} size={19} /></span>{/if}
        <div class="grow">
          <b>{where.name}</b>
          <div class="note">{where.why}</div>
          {#if c.auth.kind === "key"}<div class="note mono pick">{c.auth.path}</div>{/if}
          {#if place !== "ask" && kept === "none"}<div class="note">Nothing is saved yet. It is offered to be saved when you next type it.</div>{/if}
        </div>
      </div>
      {#if moving}
        <div class="confirm">
          <p>{other === "vault" ? `The ${word.toLowerCase()} moves into your vault and is removed from ${app.windows ? "Windows" : "this computer"}.` : `Other programs of your account can then read the ${word.toLowerCase()}. It is removed from the vault.`}</p>
          <div class="row"><button class="btn solid" onclick={move}>Move to {otherName}</button><button class="btn" onclick={() => (moving = false)}>Cancel</button></div>
        </div>
      {:else if kept === "saved"}
        <button class="btn start" onclick={() => (moving = true)}>Move to {otherName}</button>
      {/if}
    </section>

    <section>
      <h3>Signs in to</h3>
      {#each uses as h (h.id)}
        <div class="row use"><button class="link grow cut" onclick={() => hosts.hostSettings(h.id)}>{h.name}</button><span class="note">{when(h.last_used)}</span></div>
      {:else}<p class="mut">No host signs in with it by default.</p>{/each}
    </section>

    <section>
      <dl><dt>Offered to</dt><dd>{offered}</dd></dl>
    </section>
  </div>

  <footer>
    {#if c.auth.kind === "key"}<button class="btn solid tall" onclick={() => (hosts.dialog = { kind: "put-key", id: c.id })}>Add to servers</button>{/if}
    <button class="btn tall" onclick={() => (hosts.dialog = { kind: "credential", id: c.id })}>Edit</button>
    <span class="grow"></span>
    <button class="btn tall danger" onclick={() => (hosts.dialog = { kind: "delete-credential", id: c.id })}>Delete</button>
  </footer>
</aside>

{#if check}
  <CheckDialog {check} close={() => (check = null)} />
{/if}

<style>
  aside { width: 360px; flex: none; display: flex; flex-direction: column; min-height: 0; background: var(--side); border-left: 1px solid var(--line); }
  /* With no room beside the list, it lies over it. */
  @container (max-width: 760px) {
    aside { position: absolute; inset: 0 0 0 auto; z-index: 2; box-shadow: -12px 0 32px rgb(0 0 0 / 0.35); }
  }
  header { padding: 18px 12px 16px 20px; display: flex; align-items: flex-start; gap: 10px; }
  h2 { font-size: 17px; overflow-wrap: anywhere; }
  h3 { margin: 0 0 10px; font-size: 14px; }
  .close { width: 32px; height: 32px; }
  .body { flex: 1 1 0; min-height: 0; overflow: auto; }
  section { padding: 16px 20px; border-top: 1px solid var(--line); }
  section.plain { padding-top: 0; border-top: 0; }
  .secret { min-height: 44px; margin-bottom: 8px; padding: 6px 12px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 14px; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); }
  .public { padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); }
  code { max-height: 78px; overflow: auto; font-size: 12px; overflow-wrap: anywhere; user-select: all; }
  .where { display: flex; align-items: flex-start; gap: 12px; }
  .badge { width: 36px; height: 36px; flex: none; display: grid; place-items: center; border-radius: 9px; background: var(--raise); }
  .where .mono { margin-top: 4px; overflow-wrap: anywhere; }
  .start { margin-top: 12px; }
  .confirm { margin-top: 12px; padding: 12px; display: flex; flex-direction: column; gap: 10px; border-radius: 10px; background: var(--raise); }
  .confirm .row { gap: 8px; }
  .use { min-height: 32px; gap: 10px; }
  .use button { text-align: left; }
  dl { display: grid; grid-template-columns: 96px 1fr; gap: 8px 10px; }
  dt { color: var(--mut); }
  dd { overflow-wrap: anywhere; }
  footer { padding: 14px 20px; display: flex; gap: 8px; border-top: 1px solid var(--line); }
  .error { color: var(--no); font-size: 13px; }
</style>
