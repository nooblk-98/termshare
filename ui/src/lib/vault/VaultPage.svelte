<script lang="ts">
  // Settings, page "Passwords".
  import { app } from "../app.svelte";
  import type { Credential } from "../bindings/Credential";
  import type { SavedSecret } from "../bindings/SavedSecret";
  import type { SecretPlace } from "../bindings/SecretPlace";
  import type { SyncReport } from "../bindings/SyncReport";
  import type { VaultState } from "../bindings/VaultState";
  import Modal from "../ui/Modal.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { vault } from "./api";
  import CheckDialog from "./CheckDialog.svelte";
  import { checked, type Check } from "./check";
  import NewPassword from "./NewPassword.svelte";
  import Protect from "./Protect.svelte";

  const systemName = app.windows ? "Windows Credential Manager" : "the system store";
  const lockTimes = [1, 5, 15, 30, 60, 240];

  let info = $state.raw<VaultState | null>(null);
  let saved = $state.raw<SavedSecret[]>([]);
  let busy = $state(false);

  type Asked = { kind: "forget"; login: Credential; place: SecretPlace } | { kind: "change" } | { kind: "over" };
  let asked = $state.raw<Asked | null>(null);
  /** Gets the focus back when the dialog closes. */
  let opener: HTMLElement | null = null;
  let current = $state("");
  let next = $state("");
  let again = $state("");
  let error = $state("");

  let bitwarden = $state("");
  let syncError = $state("");
  let report = $state.raw<SyncReport | null>(null);

  async function load() {
    const [s, all] = await Promise.all([app.do(vault.state()), app.do(vault.saved())]);
    if (s) info = s;
    if (all) saved = all;
  }
  $effect(() => vault.onChange(() => void load()));
  // Logins can be added or changed elsewhere.
  $effect(() => {
    void app.settings.library.credentials;
    void load();
  });

  const rows = $derived(
    saved.flatMap((s) => {
      const login = app.settings.library.credentials.find((c) => c.id === s.credential);
      return login && s.state !== "none" && s.state !== "locked" ? [{ ...s, login }] : [];
    }),
  );
  const hidden = $derived(saved.filter((s) => s.state === "locked").length);
  const minutes = $derived(app.settings.vault.lock_after_minutes);
  const lastSync = $derived(app.settings.vault.last_sync);

  const what = (c: Credential) => (c.auth.kind === "key" ? "key passphrase" : "password");
  const placeName = (p: SecretPlace) => (p === "vault" ? "Vault" : app.windows ? "Windows" : "System");

  let check = $state.raw<Check | null>(null);

  async function move(credential: number, to: SecretPlace) {
    // Either way the vault is one end of the move.
    if (!(await app.unlockVault())) return;
    // Out of the vault, other programs can read it, so that passes the check.
    if (to === "vault") await app.do(vault.move(credential, to, null));
    else check = await checked("Move it out of the vault", "Move", (proof) => vault.move(credential, to, proof));
  }

  function ask(a: Asked) {
    opener = document.activeElement as HTMLElement | null;
    asked = a;
  }

  function close() {
    if (busy) return;
    asked = null;
    current = next = again = error = "";
    requestAnimationFrame(() => opener?.focus());
  }

  /** Run what a dialog asks for, and keep the dialog open with the reason if it fails. */
  async function confirm() {
    const a = asked;
    if (!a) return;
    if (a.kind === "change" && next !== again) {
      error = "The two new passwords are not the same.";
      return;
    }
    busy = true;
    error = "";
    try {
      if (a.kind === "forget") {
        await vault.forget(a.login.id);
      } else if (a.kind === "change") {
        await vault.changePassword(current, next);
        app.say("The master password is changed.");
      } else {
        app.say(`The old vault is kept as ${await vault.startOver()}.`);
      }
      busy = false;
      close();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }

  async function sync() {
    busy = true;
    syncError = "";
    report = null;
    try {
      report = await vault.sync();
    } catch (e) {
      syncError = String(e);
    }
    busy = false;
  }

  /** Keep Bitwarden's master password in the vault, so syncing goes on by itself. */
  let remember = $state(true);

  async function connect(e: SubmitEvent) {
    e.preventDefault();
    const password = bitwarden;
    bitwarden = "";
    syncError = "";
    // Syncing sends the passwords on, so it passes the check.
    check = await checked("Sync the vault with Bitwarden", "Connect", async (proof) => {
      busy = true;
      try {
        await vault.syncConnect(password, remember, proof);
      } catch (err) {
        busy = false;
        throw err;
      }
      void sync();
    }, true);
  }

  async function toggleHello() {
    if (info?.hello) return void (await app.do(vault.disableHello()));
    if (!(await app.unlockVault())) return;
    await app.do(vault.enableHello());
  }
</script>

<header>
  <h1>Passwords</h1>
  <p class="mut">Passwords and key passphrases of your logins. To view or copy one, edit its login under Credentials. Agents cannot read them.</p>
</header>

<section>
  <div class="setting">
    <div class="grow"><h2>Save new passwords in</h2><p class="note">For a login that does not have a place yet.</p></div>
    {#if app.windows}
      <Segmented label="Save new passwords in" value={app.settings.vault.keep_new} options={[["system", "Windows"], ["vault", "Vault"]]} change={(p) => void app.do(vault.keepNew(p))} />
    {:else}
      <span class="mut">The vault</span>
    {/if}
  </div>
</section>

<Protect />

<section class="ruled" aria-labelledby="saved-title">
  <h2 id="saved-title">Saved passwords</h2>
  {#if rows.length}
    <ul>
      {#each rows as r (r.credential)}
        <li>
          <div class="grow">
            <p class="cut" title={r.login.name}>{r.login.name}</p>
            <p class="note cut">{r.login.user ? `${r.login.user} · ` : ""}{what(r.login)}</p>
          </div>
          {#if r.state === "unavailable"}
            <span class="note">Cannot be read on this PC</span>
          {:else}
            <span class="place">{placeName(r.place)}</span>
            {#if app.windows}
              {const to = $derived<SecretPlace>(r.place === "vault" ? "system" : "vault")}
              <button class="btn small" aria-label="Move the {what(r.login)} of {r.login.name} to {placeName(to)}" onclick={() => move(r.credential, to)}>Move to {to === "vault" ? "vault" : "Windows"}</button>
            {/if}
          {/if}
          <button class="btn small danger" aria-label="Forget the {what(r.login)} of {r.login.name}" onclick={() => ask({ kind: "forget", login: r.login, place: r.place })}>Forget</button>
        </li>
      {/each}
    </ul>
  {:else if !hidden}
    <p class="mut">Nothing is saved yet. A password appears here after you save it for a login.</p>
  {/if}
  {#if hidden}
    <div class="setting">
      <p class="mut grow">{hidden === 1 ? "1 login uses" : `${hidden} logins use`} the vault. Unlock it to see what is saved.</p>
      <button class="btn small" onclick={() => app.unlockVault()}>Unlock</button>
    </div>
  {/if}
</section>

<section class="ruled" aria-labelledby="vault-title">
  <div class="setting">
    <div class="grow">
      <h2 id="vault-title">Vault</h2>
      <p class="note">
        {#if !info?.exists}
          An encrypted file on this PC, opened with a master password. {app.windows ? `Use it if you do not want passwords in ${systemName}.` : ""}
        {:else}
          {info.open ? "Unlocked." : "Locked."} It always locks when termshare closes.
        {/if}
      </p>
    </div>
    {#if info && !info.exists}
      <button class="btn solid" onclick={() => app.unlockVault()}>Create vault</button>
    {:else if info?.open}
      <button class="btn" onclick={() => void app.do(vault.lock())}>Lock now</button>
    {:else if info}
      <button class="btn solid" onclick={() => app.unlockVault()}>Unlock</button>
    {/if}
  </div>
  {#if info?.exists}
    <div class="setting">
      <label class="grow" for="lock-after">Lock after this long without use</label>
      <select id="lock-after" class="field" value={String(minutes ?? "")} onchange={(e) => void app.do(vault.setLockTime(Number(e.currentTarget.value) || null))}>
        {#each minutes && !lockTimes.includes(minutes) ? [...lockTimes, minutes] : lockTimes as m (m)}
          <option value={String(m)}>{m < 60 ? `${m} min` : m === 60 ? "1 hour" : `${+(m / 60).toFixed(1)} hours`}</option>
        {/each}
        <option value="">Only when closing</option>
      </select>
    </div>
    {#if info.hello_available || info.hello}
      <div class="setting">
        <p class="grow">Unlock with Windows Hello<br /><span class="note">Your PIN, fingerprint or face instead of the master password, which keeps working.</span></p>
        <button class="btn small" onclick={toggleHello}>{info.hello ? "Turn off" : "Turn on"}</button>
      </div>
    {/if}
    <div class="setting">
      <p class="grow">Master password<br /><span class="note">If you forget it, nobody can recover what is in the vault.</span></p>
      <button class="btn small" onclick={() => ask({ kind: "over" })}>Forgot it?</button>
      <button class="btn small" onclick={() => ask({ kind: "change" })}>Change</button>
    </div>
  {/if}
</section>

<section class="ruled" aria-labelledby="sync-title">
  <div>
    <h2 id="sync-title">Sync with Bitwarden</h2>
    <p class="note">
      Keeps the passwords in the vault the same as those in a Bitwarden folder named "TermShare", in folders that match yours: Global, then each folder and host. When the two differ, the newer one wins.
      Nothing is deleted on either side.
    </p>
  </div>
  {#if info && !info.manager_found}
    <p class="mut">
      This needs Bitwarden's command line program, <span class="mono">bw</span>. It was not found on this PC. Install it, run
      <span class="mono pick">bw login</span> in a terminal, then start termshare again.
    </p>
  {:else if info && !info.exists}
    <p class="mut">Create the vault first.</p>
  {:else if info && !info.open}
    <p class="mut">Unlock the vault to sync.</p>
  {:else if info && !info.manager_open && !info.manager_remembered}
    <form class="setting" onsubmit={connect}>
      <input class="field grow" type="password" aria-label="Bitwarden master password" placeholder="Bitwarden master password" autocomplete="off" bind:value={bitwarden} />
      <button class="btn" disabled={busy || !bitwarden}>{busy ? "Working…" : "Connect and sync"}</button>
    </form>
    <label class="remember"><input type="checkbox" bind:checked={remember} />Remember it, encrypted in the vault, and sync by itself</label>
  {:else if info}
    <div class="setting">
      <p class="mut grow">{lastSync ? `Last synced ${new Date(lastSync).toLocaleString()}` : "Not synced yet"}</p>
      <button class="btn solid" disabled={busy || info.syncing} onclick={sync}>{busy || info.syncing ? "Syncing…" : "Sync now"}</button>
    </div>
    <p class="note">
      {info.manager_remembered ? "It syncs after you unlock the vault, after a password changes, and every 15 minutes while open." : "It syncs after a password changes and every 15 minutes, until the vault locks."}
    </p>
    {#if info.sync_error}<p class="error" role="alert">The last sync failed: {info.sync_error}</p>{/if}
  {/if}
  {#if info?.manager_found && app.settings.vault.sync_with}
    <div class="setting">
      <p class="note grow">Syncing is set up.</p>
      <button class="btn small" disabled={busy} onclick={() => ((report = null), void app.do(vault.syncStop()))}>Stop syncing</button>
    </div>
  {/if}
  {#if syncError}<p class="error" role="alert">{syncError}</p>{/if}
  {#if report}
    <div class="report" role="status">
      {#if !report.sent.length && !report.received.length && !report.left.length && !report.moved.length}<p>Everything was already the same.</p>{/if}
      {#if report.sent.length}<p>Saved in Bitwarden: {report.sent.join(", ")}</p>{/if}
      {#if report.received.length}<p>Updated in the vault: {report.received.join(", ")}</p>{/if}
      {#if report.moved.length}<p>Moved to the matching folder in Bitwarden: {report.moved.join(", ")}</p>{/if}
      {#if report.left.length}<p>Forgotten here, still in Bitwarden: {report.left.join(", ")}</p>{/if}
    </div>
  {/if}
</section>

{#if check}
  <CheckDialog {check} close={() => (check = null)} />
{/if}

{#if asked}
  {const forget = $derived(asked.kind === "forget" ? asked : null)}
  <Modal
    title={forget ? `Forget the ${what(forget.login)} of ${forget.login.name}?` : asked.kind === "change" ? "Change the master password" : "Start a new vault?"}
    close={close}
    submit={confirm}
    action={forget ? "Forget" : asked.kind === "change" ? (busy ? "Changing…" : "Change") : "Put the old vault aside"}
    danger={asked.kind !== "change"}
    disabled={busy || (asked.kind === "change" && (!current || !next || !again))}
  >
    {#if forget}
      <p class="mut">
        It is removed from {forget.place === "vault" ? "the vault" : systemName}. termshare asks for it again the next time.
        {forget.place === "vault" && app.settings.vault.sync_with ? "A copy in Bitwarden stays there." : ""}
      </p>
    {:else if asked.kind === "change"}
      <label>Current master password
        <!-- svelte-ignore a11y_autofocus -->
        <input class="field" type="password" autocomplete="off" autofocus bind:value={current} />
      </label>
      <NewPassword bind:value={next} bind:again />
    {:else}
      <p class="mut">
        Without the master password the passwords in this vault cannot be read. The file is renamed, not deleted, in case you remember it later.
        Then you can create a new vault.
      </p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </Modal>
{/if}

<style>
  header { display: flex; flex-direction: column; gap: 6px; }
  section { display: flex; flex-direction: column; gap: 12px; }
  ul { list-style: none; }
  li { display: flex; align-items: center; gap: 12px; padding: 8px 0; }
  li + li { border-top: 1px solid var(--line); }
  .place { flex: none; color: var(--mut); font-size: 12px; }
  select { width: 170px; flex: none; }
  .remember { flex-direction: row; display: flex; align-items: center; gap: 8px; font-weight: 400; }
  .remember input { accent-color: var(--agent); }
  label { font-weight: 500; }
  .setting label { font-weight: 400; }
  :global(dialog) label { display: flex; flex-direction: column; gap: 5px; }
  .error { color: var(--no); }
  .report { display: flex; flex-direction: column; gap: 4px; overflow-wrap: anywhere; }
</style>
