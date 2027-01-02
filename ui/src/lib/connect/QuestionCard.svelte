<script module lang="ts">
  /** Questions the vault was already asked for, so that cancelling is not undone by looking again. */
  const prompted = new Set<string>();
</script>

<script lang="ts">
  // The answer to what ssh asks. What is typed here goes to ssh and is forgotten.
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { Question } from "../bindings/Question";
  import type { SessionView } from "../bindings/SessionView";
  import { connect } from "./api";
  import { terminalShown } from "./state.svelte";

  let { s, q, credential, logins, loginAs }: {
    s: SessionView;
    q: Question;
    credential: Credential | undefined;
    logins: Credential[];
    loginAs: (id: number) => void;
  } = $props();

  const secret = $derived(q.ask === "password" || q.ask === "passphrase");
  // A login of the right kind can be ticked ahead. Without one the offer comes after sign-in.
  const fits = $derived(credential?.auth.kind === (q.ask === "passphrase" ? "key" : "password"));
  const canSave = $derived(secret && !q.on_the_way && fits);
  const place = $derived(credential?.auth.kind === "password" ? credential.auth.secret : credential?.auth.kind === "key" ? credential.auth.passphrase : "ask");
  const inVault = $derived((place === "ask" ? app.settings.vault.keep_new : place) === "vault");
  const label = $derived({ password: "Password", passphrase: "Passphrase", pin: "PIN", code: "Code", trust: "", other: "Answer" }[q.ask]);

  const id = $props.id();
  let answer = $state("");
  let save = $state(false);
  let sent = $state(false);

  async function send(text: string, once = false, keep = false) {
    sent = true;
    // The next question, or the same one again, comes with a new card.
    if ((await app.do(connect.answer(s.id, q.id, text, once, keep).then(() => true))) === undefined) sent = false;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const text = answer;
    if (!text || sent) return;
    // The vault must be open before it can keep anything.
    const keep = save && canSave && (!inVault || (await app.unlockVault()));
    answer = "";
    await send(text, false, keep);
  }

  // The saved password answers by itself once the vault is open.
  $effect(() => {
    const key = `${s.id}:${q.id}`;
    if (!q.locked || prompted.has(key)) return;
    prompted.add(key);
    untrack(() => void app.unlockVault());
  });

  function choose(e: MouseEvent) {
    app.menu = { x: e.clientX, y: e.clientY, items: logins.map((l) => ({ label: `Connect as ${l.name}`, run: () => loginAs(l.id) })) };
  }

  const focus = (el: HTMLElement) => void requestAnimationFrame(() => el.focus());
</script>

{#if q.again}<p class="no" role="alert">That was not accepted. Try again.</p>{/if}
{#if q.locked}
  <p class="mut">Your saved password is in the vault, which is locked. <button class="link" onclick={() => app.unlockVault()}>Unlock the vault</button></p>
{/if}

{#if q.ask === "trust"}
  <dl tabindex="-1" {@attach focus}>
    <dt>{q.key_kind} fingerprint</dt>
    <dd class="mono pick">{q.fingerprint}</dd>
  </dl>
  <div class="actions">
    <button class="btn solid tall" disabled={sent} onclick={() => send("")}>Trust and connect</button>
    {#if !q.on_the_way}<button class="btn tall" disabled={sent} onclick={() => send("", true)}>Connect once</button>{/if}
    <button class="btn tall" onclick={() => app.close(s.id)}>Cancel</button>
  </div>
{:else}
  <form onsubmit={submit}>
    {#if q.key_file}<p class="mono note pick">{q.key_file}</p>{/if}
    {#if q.words && (q.ask === "other" || q.ask === "code")}<p class="mono words">{q.words}</p>{/if}
    <label for={id}>{label}</label>
    <div class="field-row">
      <input {id} class="field" type={q.ask === "code" ? "text" : "password"} autocomplete="off" spellcheck="false" bind:value={answer} {@attach focus} />
      <button class="btn solid tall" disabled={!answer || sent}>{secret ? "Sign in" : "Continue"}</button>
    </div>
    {#if canSave}<label class="save"><input type="checkbox" bind:checked={save} />Save this {q.ask === "passphrase" ? "passphrase" : "password"}</label>{/if}
  </form>
  <div class="actions">
    {#if logins.length}<button class="btn tall" onclick={choose}>Use another login</button>{/if}
    <button class="btn tall" onclick={() => app.close(s.id)}>Cancel</button>
  </div>
{/if}
<button class="link quiet" onclick={() => terminalShown.add(s.id)}>Show terminal</button>

<style>
  .no { color: var(--no); }
  dl { padding: 11px 13px; border-radius: 8px; border: 1px solid var(--line); background: var(--side); }
  dt { font-size: 12px; color: var(--mut); }
  dd { font-size: 12.5px; overflow-wrap: anywhere; }
  form { display: flex; flex-direction: column; gap: 6px; }
  .words { font-size: 12.5px; overflow-wrap: anywhere; }
  label { font-size: 13px; color: var(--mut); }
  .field-row { display: flex; gap: 8px; }
  .field-row .field { flex: 1; min-width: 0; height: 34px; background: var(--side); }
  .save { display: flex; align-items: center; gap: 8px; min-height: 28px; color: var(--fg); }
  .save input { accent-color: var(--agent); }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .quiet { align-self: flex-start; font-size: 13px; color: var(--mut); }
</style>
