<script lang="ts">
  // The form for a new host. One address box that also takes an ssh command, a block of an
  // SSH config, the details from a provider's email or a list, and fills in the rest.
  import { onMount, untrack } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Host } from "../bindings/Host";
  import type { HostKind } from "../bindings/HostKind";
  import type { LeftOut } from "../bindings/LeftOut";
  import type { Pasted } from "../bindings/Pasted";
  import type { PastedHost } from "../bindings/PastedHost";
  import type { SshOption } from "../bindings/SshOption";
  import { folderColor } from "../library";
  import { groupColor, TERMINAL_THEMES } from "../theme";
  import Icon from "../ui/Icon.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import SignIn from "./SignIn.svelte";
  import { folderTree, offers, path } from "./inherit";
  import { asksParser, fill, KINDS, optionLine, SOURCES, TIMES, type Field, type Filled } from "./newHost";

  let { start, text = "" }: { start: Host; text?: string } = $props();

  const EMPTY: Filled = { address: "", user: "", port: "22", name: "", key: "", password: "", cred: "folder", options: [], leftOut: [], tagged: [], known: false };

  // The form is made anew for every new host, so only the values at the start count.
  let f = $state.raw<Filled>(EMPTY);
  let folder = $state(untrack(() => start.folder));
  let kind = $state<HostKind>(untrack(() => start.kind));
  let profile = $state("");
  let minutes = $state(untrack(() => start.share_minutes));
  let theme = $state("");
  /** Options typed by hand, beside those that came with a paste. */
  let typedOptions = $state("");
  let open = $state({ access: false, look: false, options: false });
  let icons = $state(false);

  let error = $state<{ field: Field | ""; text: string } | null>(null);
  let filled = $state("");
  let before = $state.raw<Filled | null>(null);
  /** Several hosts were pasted. */
  let many = $state.raw<{ from: Pasted["from"]; rows: { host: PastedHost; on: boolean }[] } | null>(null);
  let busy = $state(false);

  const lib = $derived(hosts.lib);
  const themes = $derived([...TERMINAL_THEMES, ...app.settings.terminal_themes]);
  const inherited = $derived(folder === null ? `App default: ${app.settings.default_profile}` : `Folder default: ${app.config.folder_profiles[folder]?.value}`);
  const offered = $derived(offers(lib, { folder, credentials: [], default_credential: null }));
  const title = $derived(many ? `${many.rows.length} hosts found` : f.name || f.address || "New host");
  const chosen = $derived(many?.rows.filter((r) => r.on).length ?? 0);
  let passphrase = $state("");
  let pastedKey = $state("");
  const login = $derived(lib.credentials.find((c) => String(c.id) === f.cred)?.user);

  function set(patch: Partial<Filled>, field?: Field) {
    f = { ...f, ...patch, tagged: field ? f.tagged.filter((t) => t !== field) : f.tagged };
    if (field) error = null;
  }

  function take(result: Pasted) {
    error = null;
    before = f;
    if (result.hosts.length > 1) {
      many = { from: result.from, rows: result.hosts.map((host) => ({ host, on: !host.known })) };
      filled = "";
      return;
    }
    const next = fill(f, result);
    f = next.form;
    filled = next.filled;
    // Options that came with the paste are shown, unless a warning needs the room.
    if (result.from !== "address") open.options = f.options.length > 0 && !f.leftOut.length;
  }

  // Reading takes a moment, so saving waits for it, and an older answer never wins.
  let reading: Promise<unknown> = Promise.resolve();
  let latest = 0;
  /** Read what was typed or pasted. `instead` is what the address box shows when it is not understood. */
  function read(value: string, instead = value) {
    const mine = ++latest;
    const done = hostsApi.readPaste(value).then(
      (result) => {
        if (mine !== latest) return;
        if (result) return take(result);
        set({ address: instead.trim().split(/\r?\n/)[0]!.slice(0, 200), tagged: [] });
        const words = /\s/.test(instead.trim());
        error = { field: "address", text: words ? "This doesn’t look like an address. Try user@address, or paste the whole ssh command." : "Check this address. It should look like 10.0.0.1 or server.example.com." };
      },
      (e) => void (error = { field: "address", text: String(e) }),
    );
    reading = done;
    return done;
  }

  onMount(() => {
    if (text) void read(text);
  });

  function pasted(e: ClipboardEvent & { currentTarget: HTMLInputElement }, field: Field) {
    const value = e.clipboardData?.getData("text") ?? "";
    const box = e.currentTarget;
    const whole = !box.value || (box.selectionStart === 0 && box.selectionEnd === box.value.length);
    if (!asksParser(value, field, whole)) return;
    e.preventDefault();
    void read(value);
  }
  async function pasteButton() {
    const value = await app.do(api.readClipboard());
    if (value?.trim()) await read(value);
    else error = { field: "address", text: "The clipboard is empty." };
  }
  /** What was typed into the address box may be a whole login or command. */
  function settle() {
    const value = f.address.trim();
    if (value && /[\s@:[]/.test(value)) void read(value);
  }

  const extra = () => [...f.options.map((o) => o.args), typedOptions.trim()].filter(Boolean).join(" ");
  const addAnyway = (l: LeftOut) => {
    set({ leftOut: f.leftOut.filter((x) => x !== l), options: [...f.options, { name: l.name, value: l.value, args: l.args }] });
    open.options = true;
  };
  const drop = (o: SshOption) => set({ options: f.options.filter((x) => x !== o) });

  function undo() {
    if (before) f = before;
    before = null;
    filled = "";
    many = null;
    error = null;
  }

  async function save(connect: boolean) {
    if (busy) return;
    busy = true;
    try {
      await reading;
      if (!many) await saveOne(connect);
    } finally {
      busy = false;
    }
  }

  async function saveOne(connect: boolean) {
    const port = Number(f.port || 22);
    if (error?.field === "address") return;
    if (!f.address.trim()) return (error = { field: "address", text: "Add an address first." });
    if (!(Number.isInteger(port) && port > 0 && port < 65536)) return (error = { field: "port", text: "The port is a number from 1 to 65535." });
    if (f.cred === "key" && pastedKey.trim()) {
      try {
        set({ key: await hostsApi.saveKeyFile(f.name.trim() || f.address.trim(), pastedKey) }, "cred");
        pastedKey = "";
      } catch (e) {
        return (error = { field: "cred", text: String(e) });
      }
    }
    const password = f.cred === "password" ? f.password : "";
    const key = f.cred === "key" ? f.key.trim() : "";
    if (f.cred === "key" && !key) return (error = { field: "cred", text: "Choose a key file, or another way to sign in." });
    if (password && !f.user.trim()) return (error = { field: "user", text: "A saved password needs a user name." });
    /** What goes in a secret store: the password, or the passphrase of a new key. */
    const secret = password || (key ? passphrase : "");
    const word = password ? "password" : "passphrase";
    const place = app.settings.vault.keep_new;
    if (secret && place === "vault" && !(await app.unlockVault())) return (error = { field: "", text: `Unlock the vault first. It will hold the ${word}.` });

    const picked = /^\d+$/.test(f.cred) ? Number(f.cred) : null;
    const host: Host = {
      ...start,
      name: f.name.trim(),
      address: f.address.trim(),
      port,
      user: f.user.trim(),
      folder,
      kind,
      profile: profile || null,
      share_minutes: minutes,
      terminal_theme: theme || null,
      extra_args: extra(),
      // A login a folder already hands down only needs to be picked.
      credentials: picked !== null && !offered.some((o) => o.credential.id === picked) ? [picked] : [],
      default_credential: picked,
    };
    let id: number;
    try {
      // A key with a passphrase gets its own credential below.
      id = await hostsApi.saveHost(host, secret ? "" : key);
    } catch (e) {
      return (error = { field: "", text: String(e) });
    }
    // The host is saved first, so that a refused host leaves no stray secret behind.
    let secretKept = true;
    if (secret) {
      try {
        const name = password ? `${host.user}@${host.address}` : key.split(/[\\/]/).pop()!;
        const auth = password ? ({ kind: "password", secret: place } as const) : ({ kind: "key", path: key, passphrase: place } as const);
        const credential = await hostsApi.saveCredential({ id: 0, name: name.slice(0, 60), user: host.user, auth, global: false });
        await hostsApi.saveHost({ ...host, id, credentials: [credential], default_credential: credential });
        await hostsApi.saveSecret(credential, secret);
      } catch (e) {
        secretKept = false;
        app.say(`The host is saved, but its ${word} is not: ${e}`);
      }
    }
    hosts.select(id);
    // Without its secret the host would only fail to sign in.
    if (connect && secretKept) hosts.open(id);
  }

  async function addMany(e: SubmitEvent) {
    e.preventDefault();
    if (!many || busy) return;
    busy = true;
    const rows = many.rows.map((r) => ({ ...r }));
    let added = 0;
    let refused = "";
    for (const row of rows.filter((r) => r.on)) {
      const h = row.host;
      try {
        await hostsApi.saveHost({ ...start, name: (h.name || h.address).slice(0, 60), address: h.address, port: h.port, user: h.user, folder, extra_args: h.options.map((o) => o.args).join(" ") }, h.key);
        added++;
        row.on = false;
      } catch (e) {
        refused ||= `${h.name || h.address}: ${e}`;
      }
    }
    busy = false;
    if (refused) {
      // What is added already stays unticked, so that trying again adds nothing twice.
      many = { from: many.from, rows };
      error = { field: "", text: `Added ${added}. ${refused}` };
      return;
    }
    app.say(added === 1 ? "Added 1 host" : `Added ${added} hosts`);
    hosts.pickFolder(folder);
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape" && icons) icons = false;
  }
  function enter(e: KeyboardEvent) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    settle();
  }
</script>

<svelte:window onkeydown={keys} />

{#snippet tag(field: Field)}{#if f.tagged.includes(field)}<span class="tag" role="img" aria-label="Filled from your paste" title="Filled from your paste"></span>{/if}{/snippet}
{#snippet wrong(field: Field | "")}{#if error?.field === field}<p class="error" role="alert">{error.text}</p>{/if}{/snippet}
{#snippet folders()}
  <select class="field" value={String(folder ?? "")} onchange={(e) => (folder = e.currentTarget.value ? +e.currentTarget.value : null)}>
    <option value="">No folder</option>
    {#each folderTree(lib) as { folder: x } (x.id)}<option value={String(x.id)}>{path(lib, x.id)}</option>{/each}
  </select>
{/snippet}
{#snippet section(id: "access" | "look" | "options", name: string, sum: string)}
  <h3><button type="button" class="h" aria-expanded={open[id]} onclick={() => (open[id] = !open[id])}><span>{name}</span><span class="grow cut sum">{open[id] ? "" : sum}</span><span class={["turn mut", { open: open[id] }]}><Icon name="down" size={14} /></span></button></h3>
{/snippet}

<aside aria-label="New host">
  <header>
    <button type="button" class="glyph" style:color={groupColor(folderColor(lib, folder), app.tokens.dark)} aria-label="Change icon" title="Change icon" aria-expanded={icons} onclick={() => (icons = !icons)}><Icon name={kind} size={23} /></button>
    {#if icons}
      <div class="icons" role="group" aria-label="Icon">
        {#each KINDS as [id, label] (id)}<button type="button" class="h" aria-label={label} title={label} aria-pressed={kind === id} onclick={() => ((kind = id), (icons = false))}><Icon name={id} size={18} /></button>{/each}
      </div>
    {/if}
    <h2 class="grow cut">{title}</h2>
    <button type="button" class="h icon shut" aria-label="Close" title="Close" onclick={() => hosts.closeDetails()}><Icon name="close" size={11} /></button>
  </header>

  {#if many}
    <form onsubmit={addMany}>
      <div class="body">
        <p class="mut">From your {SOURCES[many.from]}. Untick any you don’t want.</p>
        <div class="found">
          {#each many.rows as row, i (i)}
            {const h = $derived(row.host)}
            <label class="one">
              <input type="checkbox" checked={row.on} onchange={(e) => (many = { from: many!.from, rows: many!.rows.map((r) => (r === row ? { ...r, on: e.currentTarget.checked } : r)) })} />
              <span class="grow"><b class="cut">{h.name || h.address}</b><span class="note cut mono">{h.user ? `${h.user}@` : ""}{h.address}{h.port === 22 ? "" : `:${h.port}`}</span></span>
              {#if h.known}<span class="note">Already saved</span>
              {:else if h.left_out.length}<span class="warn" title={h.left_out.map((l) => `${l.name} ${l.value}: ${l.why}`).join("\n")}>{h.left_out.length} left out</span>{/if}
            </label>
          {/each}
        </div>
        <label class="labelled"><span>Put them in</span>{@render folders()}</label>
        {@render wrong("")}
      </div>
      <footer>
        <button class="btn solid tall grow" disabled={!chosen || busy}>{chosen === 1 ? "Add 1 host" : `Add ${chosen} hosts`}</button>
        <button type="button" class="btn tall" onclick={undo}>Back</button>
      </footer>
    </form>
  {:else}
    <form onsubmit={(e) => (e.preventDefault(), save(true))}>
      <div class="body">
        <div class="labelled">
          <span class="lab"><label for="new-address">Address</label>{@render tag("address")}</span>
          <div class="row paste">
            <!-- svelte-ignore a11y_autofocus (the form opens to be typed or pasted into) -->
            <input id="new-address" class="field mono grow" autofocus placeholder="Type or paste anything" spellcheck="false" autocomplete="off" aria-invalid={error?.field === "address"} aria-describedby="new-hint" value={f.address} oninput={(e) => set({ address: e.currentTarget.value, known: false }, "address")} onpaste={(e) => pasted(e, "address")} onchange={settle} onkeydown={enter} />
            {#if !f.address}<button type="button" class="btn" onclick={pasteButton}>Paste</button>{/if}
          </div>
          <p id="new-hint" class={error?.field === "address" ? "error" : "note"} role="status">{error?.field === "address" ? error.text : f.address ? (f.known ? "This host is saved already." : "") : "An address, user@address, a whole ssh command, or a block from your SSH config."}</p>
        </div>

        {#if filled}
          <div class="filled" role="status"><span class="grow">{filled}</span><button type="button" class="link" onclick={undo}>Undo</button></div>
        {/if}
        {#if f.leftOut.length}
          <div class="left" role="alert">
            <b>Left out to keep you safe</b>
            {#each f.leftOut as l (l)}
              <div class="row"><span class="grow"><span class="mono pick">{l.name} {l.value}</span><span class="note">{l.why}</span></span>{#if l.args}<button type="button" class="link" onclick={() => addAnyway(l)}>Add anyway</button>{/if}</div>
            {/each}
          </div>
        {/if}

        <div class="login">
          <label class="labelled"><span class="lab">User{@render tag("user")}</span><input class="field mono" placeholder={login || "root"} spellcheck="false" autocomplete="off" aria-invalid={error?.field === "user"} value={f.user} oninput={(e) => set({ user: e.currentTarget.value }, "user")} onpaste={(e) => pasted(e, "user")} onchange={() => f.user.includes("@") && void read(f.user)} /></label>
          <label class="labelled"><span class="lab">Port{@render tag("port")}</span><input class="field mono" placeholder="22" inputmode="numeric" spellcheck="false" autocomplete="off" aria-invalid={error?.field === "port"} value={f.port} oninput={(e) => set({ port: e.currentTarget.value }, "port")} onpaste={(e) => pasted(e, "port")} /></label>
        </div>
        {@render wrong("user")}{@render wrong("port")}

        <SignIn {f} {folder} set={(patch) => set(patch, "cred")} bind:passphrase bind:pasted={pastedKey} />
        {@render wrong("cred")}

        <div class="two">
          <label class="labelled"><span class="lab">Name{@render tag("name")}</span><input class="field" maxlength="60" placeholder={f.address || "Optional"} spellcheck="false" autocomplete="off" value={f.name} oninput={(e) => set({ name: e.currentTarget.value }, "name")} /></label>
          <label class="labelled"><span>Folder</span>{@render folders()}</label>
        </div>
      </div>

      <section>
        {@render section("access", "Agent access", profile || inherited)}
        {#if open.access}
          <div class="fields">
            <label class="labelled">
              <span>When you share it, agents can use</span>
              <select class="field" bind:value={profile}>
                <option value="">{inherited}</option>
                {#each app.config.profiles as p (p.name)}<option>{p.name}</option>{/each}
              </select>
            </label>
            <label class="labelled">
              <span>Join code lasts</span>
              <select class="field" value={String(minutes ?? "")} onchange={(e) => (minutes = e.currentTarget.value ? +e.currentTarget.value : null)}>
                {#each TIMES as [m, label] (m)}<option value={String(m ?? "")}>{label}</option>{/each}
              </select>
            </label>
            <p class="note">Every session starts private.</p>
          </div>
        {/if}
      </section>
      <section>
        {@render section("look", "Terminal look", themes.find((t) => t.id === theme)?.name ?? "Same as app")}
        {#if open.look}
          <div class="fields">
            <label class="labelled">
              <span>Theme</span>
              <select class="field" bind:value={theme}>
                <option value="">Same as app</option>
                {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
              </select>
            </label>
          </div>
        {/if}
      </section>
      <section>
        {@render section("options", "Other SSH options", f.options.length ? `${f.options.length} set` : typedOptions || "None")}
        {#if open.options}
          <div class="fields">
            {#each f.options as o (o)}
              <div class="row option"><span class="grow mono pick">{optionLine(o)}</span><button type="button" class="h icon small" aria-label="Remove {o.name}" title="Remove {o.name}" onclick={() => drop(o)}><Icon name="close" /></button></div>
            {/each}
            <label class="labelled"><span>Added to the ssh command</span><input class="field mono" placeholder="-J jump-host" spellcheck="false" autocomplete="off" bind:value={typedOptions} /></label>
          </div>
        {/if}
      </section>
      {@render wrong("")}

      <footer>
        <button class="btn solid tall grow" disabled={!f.address.trim() || busy}>Save and connect</button>
        <button type="button" class="btn tall" disabled={!f.address.trim() || busy} onclick={() => save(false)}>Save</button>
      </footer>
    </form>
  {/if}
</aside>

<style>
  aside { width: 372px; flex: none; display: flex; flex-direction: column; background: var(--side); border-left: 1px solid var(--line); }
  header { position: relative; padding: 16px 20px; display: flex; align-items: center; gap: 13px; border-bottom: 1px solid var(--line); }
  .glyph { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border-radius: 11px; background: var(--raise); }
  .icons { position: absolute; z-index: 6; top: 66px; left: 20px; display: flex; gap: 6px; padding: 6px; border: 1px solid var(--line); border-radius: 11px; background: var(--raise); box-shadow: 0 14px 34px rgb(0 0 0 / 0.4); }
  .icons button { width: 36px; height: 36px; display: grid; place-items: center; border-radius: 8px; color: var(--mut); }
  .icons button:hover, .icons [aria-pressed="true"] { background: var(--line); color: var(--fg); }
  h2 { font-size: 17px; }
  .shut { width: 34px; height: 34px; margin-right: -6px; border-radius: 8px; }

  form { flex: 1 1 0; min-height: 0; overflow: auto; display: flex; flex-direction: column; }
  .body { padding: 18px 20px 20px; display: flex; flex-direction: column; gap: 14px; border-bottom: 1px solid var(--line); }
  .lab { display: flex; align-items: center; gap: 6px; font-size: 13px; color: var(--mut); }
  .tag { width: 6px; height: 6px; border-radius: 50%; background: var(--agent); }
  .paste { gap: 8px; }
  .paste .btn { height: 36px; }
  .field.mono { font-size: 13px; }
  .field[aria-invalid="true"] { border-color: var(--no); }
  .login { display: grid; grid-template-columns: 1fr 84px; gap: 10px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  p { text-wrap: pretty; }
  .error { color: var(--no); font-size: 13px; }
  form > .error { padding: 14px 20px 0; }
  .filled { display: flex; align-items: center; gap: 12px; padding: 9px 12px; border-radius: 9px; background: var(--raise); font-size: 13px; }
  .left { display: flex; flex-direction: column; gap: 10px; padding: 12px; border: 1px solid var(--ask); border-radius: 9px; font-size: 13px; }
  .left b { font-weight: 600; color: var(--ask); }
  .left .row { gap: 12px; }
  .left .mono, .left .note { display: block; overflow-wrap: anywhere; }
  .left .mono, .option .mono { font-size: 12px; overflow-wrap: anywhere; }

  section { border-bottom: 1px solid var(--line); }
  h3 { margin: 0; font-size: 14px; }
  h3 button { width: 100%; height: 48px; padding: 0 20px; display: flex; align-items: center; gap: 11px; font-weight: 600; }
  h3 button:focus-visible { outline-offset: -2px; }
  .sum { text-align: right; font-size: 13px; font-weight: 400; color: var(--mut); }
  .turn { transition: transform 120ms var(--ease); }
  .turn.open { transform: rotate(180deg); }
  .fields { padding: 4px 20px 20px; display: flex; flex-direction: column; gap: 14px; }
  .option { gap: 8px; }
  .small { width: 28px; height: 28px; }

  .found { display: flex; flex-direction: column; gap: 6px; }
  .one { display: flex; align-items: center; gap: 11px; padding: 9px 12px; border: 1px solid var(--line); border-radius: 9px; cursor: pointer; }
  .one b, .one .note.mono { display: block; }
  b { font-weight: 500; }
  .warn { flex: none; font-size: 12px; color: var(--ask); }

  footer { margin-top: auto; padding: 18px 20px; display: flex; gap: 8px; }
</style>
