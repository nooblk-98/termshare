<script lang="ts">
  // "Ask before showing passwords", on the Passwords page of the settings.
  import { app } from "../app.svelte";
  import type { Method } from "../bindings/Method";
  import type { Protection } from "../bindings/Protection";
  import Modal from "../ui/Modal.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { vault } from "./api";

  const NAMES: Record<Method, string> = { off: "Off", password: "Master password", pin: "PIN", passkey: "Passkey" };

  let info = $state.raw<Protection | null>(null);
  /** The method being changed to. */
  let asked = $state.raw<Method | null>(null);
  let present = $state("");
  let next = $state("");
  let again = $state("");
  let error = $state("");
  let busy = $state(false);

  const load = async () => (info = (await app.do(vault.protection())) ?? info);
  $effect(() => vault.onChange(() => void load()));
  $effect(() => void load());

  const now = $derived(info?.method);
  const typedNow = $derived(now === "password" || now === "pin");
  const typedNew = $derived(asked === "password" || asked === "pin");
  const options = $derived(
    (Object.keys(NAMES) as Method[]).filter((m) => m !== "passkey" || info?.passkey_available || now === "passkey").map((m) => [m, NAMES[m]] as [Method, string]),
  );
  const word = (m: Method) => (m === "pin" ? "PIN" : "password");

  let opener: HTMLElement | null = null;
  function ask(method: Method) {
    opener = document.activeElement as HTMLElement | null;
    asked = method;
  }
  function close() {
    if (busy) return;
    asked = null;
    present = next = again = error = "";
    requestAnimationFrame(() => opener?.focus());
  }

  async function run(change: () => Promise<unknown>, done: string) {
    busy = true;
    error = "";
    try {
      await change();
      app.say(done);
      busy = false;
      close();
    } catch (e) {
      error = String(e);
      busy = false;
    }
    await load();
  }

  function confirm() {
    const method = asked;
    if (!method) return;
    if (typedNew && next !== again) {
      error = `The two ${word(method)}s are not the same.`;
      return;
    }
    const proof = typedNow ? present : null;
    present = "";
    void run(() => vault.protect(method, typedNew ? next : null, proof), method === "off" ? "Passwords are shown without asking." : `termshare now asks for your ${method === "pin" ? "PIN" : NAMES[method].toLowerCase()}.`);
  }

  function admin() {
    void run(() => vault.protectionOffAsAdmin(), "Turned off. Passwords are shown without asking.");
  }
</script>

<section class="ruled" aria-labelledby="protect-title">
  <div class="setting">
    <div class="grow">
      <h2 id="protect-title">Ask before showing passwords</h2>
      <p class="note">Before a saved password is shown or copied, moved out of the vault, or sent to Bitwarden, and before a private key is shown. Connecting does not ask. Showing and copying do not ask again for 5 minutes after it passed or the vault was unlocked.</p>
    </div>
  </div>
  {#if info && now}
    <div class="setting">
      <Segmented label="Ask before showing passwords" value={now} {options} change={(m) => m !== now && ask(m)} />
      <span class="grow"></span>
      {#if now !== "off"}<button class="btn small" onclick={() => ask(now)}>New {now === "pin" ? "PIN" : NAMES[now].toLowerCase()}</button>{/if}
    </div>
  {:else if info}
    <div class="setting">
      <p class="error grow" role="alert">This setting cannot be read, so saved passwords stay hidden.</p>
      {#if info.admin_available}<button class="btn small" disabled={busy} onclick={admin}>Use a Windows administrator</button>{/if}
    </div>
    {#if error && !asked}<p class="error" role="alert">{error}</p>{/if}
  {/if}
  <p class="note">
    This guards termshare's own screen: other programs running as your user can still read passwords in
    {app.windows ? "Windows Credential Manager" : "the system store"}, while the vault is encrypted.
  </p>
</section>

{#if asked}
  <Modal
    title={asked === now ? `New ${asked === "pin" ? "PIN" : NAMES[asked].toLowerCase()}` : asked === "off" ? "Stop asking?" : `Ask for a ${asked === "pin" ? "PIN" : NAMES[asked].toLowerCase()}`}
    {close}
    submit={confirm}
    action={asked === "off" ? "Turn off" : busy ? "Working…" : asked === "passkey" ? "Continue" : "Save"}
    disabled={busy || (typedNow && !present) || (typedNew && (!next || !again))}
  >
    {#if typedNow && now}
      <label class="labelled"><span>Present {now === "pin" ? "PIN" : "master password"}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="field" type="password" autocomplete="off" autofocus bind:value={present} />
      </label>
    {:else if now === "passkey"}
      <p class="mut">Windows asks for your present passkey first.</p>
    {/if}
    {#if typedNew}
      <label class="labelled"><span>New {asked === "pin" ? "PIN" : "master password"}</span><input class="field" type="password" autocomplete="new-password" inputmode={asked === "pin" ? "numeric" : "text"} bind:value={next} /></label>
      <label class="labelled"><span>Type it again</span><input class="field" type="password" autocomplete="new-password" inputmode={asked === "pin" ? "numeric" : "text"} bind:value={again} /></label>
      <p class="note">
        {asked === "pin" ? "6 or more digits." : "At least 8 characters. It is only for this check: the vault keeps its own master password."}
        If you forget it, {info?.admin_available ? "a Windows administrator can turn the check off." : "it cannot be reset."}
      </p>
    {:else if asked === "passkey"}
      <p class="mut">Windows opens its own window to make a passkey: Windows Hello, a security key or your phone.</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if now !== "off" && info?.admin_available}
      <p class="note">Forgotten? <button type="button" class="link" disabled={busy} onclick={admin}>Use a Windows administrator</button>. This only turns the check off.</p>
    {/if}
  </Modal>
{/if}

<style>
  section { display: flex; flex-direction: column; gap: 12px; }
  .error { color: var(--no); }
</style>
