<script lang="ts">
  // The answer to what ssh asks. What is typed here goes to ssh and is forgotten.
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { Question } from "../bindings/Question";
  import type { SessionView } from "../bindings/SessionView";
  import { connect } from "./api";
  import { saveAfterSignIn, terminalShown } from "./state.svelte";

  let { s, q, credential, logins, loginAs }: {
    s: SessionView;
    q: Question;
    credential: Credential | undefined;
    logins: Credential[];
    loginAs: (id: number) => void;
  } = $props();

  const secret = $derived(q.ask === "password" || q.ask === "passphrase");
  const canSave = $derived(secret && !q.on_the_way && !!credential);
  const inVault = $derived(credential?.auth.kind === "password" ? credential.auth.secret === "vault" : credential?.auth.kind === "key" && credential.auth.passphrase === "vault");
  const label = $derived({ password: "Password", passphrase: "Passphrase", pin: "PIN", code: "Code", trust: "", other: "Answer" }[q.ask]);

  let answer = $state("");
  let save = $state(false);
  let sent = $state(false);

  async function send(text: string, once = false) {
    sent = true;
    // The next question, or the same one again, comes with a new card.
    if ((await app.do(connect.answer(s.id, q.id, text, once).then(() => true))) === undefined) sent = false;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const text = answer;
    if (!text || sent) return;
    // The vault must be open before it can keep anything.
    const keep = save && canSave && (!inVault || (await app.unlockVault()));
    saveAfterSignIn.delete(s.id);
    if (keep) saveAfterSignIn.set(s.id, { credential: credential!.id, secret: text });
    answer = "";
    await send(text);
  }

  async function unlock() {
    if (await app.unlockVault()) await app.do(connect.retrySaved(s.id));
  }

  function choose(e: MouseEvent) {
    app.menu = { x: e.clientX, y: e.clientY, items: logins.map((l) => ({ label: `Connect as ${l.name}`, run: () => loginAs(l.id) })) };
  }

  const focus = (el: HTMLElement) => void requestAnimationFrame(() => el.focus());
</script>

{#if q.again}<p class="no" role="alert">That was not accepted. Try again.</p>{/if}
{#if q.locked}
  <p class="mut">Your saved password is in the vault, which is locked. <button class="link" onclick={unlock}>Unlock the vault</button></p>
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
    <label for="answer">{label}</label>
    <div class="field-row">
      <input id="answer" class="field" type={q.ask === "code" ? "text" : "password"} autocomplete="off" spellcheck="false" bind:value={answer} {@attach focus} />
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
