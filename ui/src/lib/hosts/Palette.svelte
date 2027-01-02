<script lang="ts">
  // Find a host, a session or an action by typing a few letters of it.
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { IconName } from "../icons";
  import { hostMatches } from "../library";
  import { ACTIONS, comboFor, type ActionId } from "../shortcuts";
  import { status, waits } from "../connect/state.svelte";
  import Icon from "../ui/Icon.svelte";
  import { hosts } from "./hosts.svelte";
  import { loginText, path } from "./inherit";

  type Item = { group: string; icon: IconName; name: string; note?: string; keys?: string; run: () => void };

  let query = $state("");
  let at = $state(0);
  const id = $props.id();

  const PAGES: [string, IconName, () => void][] = [
    ["Add host", "plus", () => void hosts.add()],
    ["New folder", "addfolder", () => ((app.route = "hosts"), (hosts.dialog = { kind: "new-folder", parent: null }))],
    ["Import hosts from SSH config", "import", () => (hosts.dialog = { kind: "import" })],
    ["Credentials", "key", () => (hosts.dialog = { kind: "credentials" })],
    ["Show all hosts", "hosts", () => ((app.route = "hosts"), hosts.pickFolder(null))],
    ["Permission profiles", "shield", () => (app.route = "profiles")],
    ["Activity", "activity", () => (app.route = "activity")],
    ["Settings", "settings", () => (app.route = "settings")],
  ];
  // Copy, paste and answering a card belong to what is under the keys, not to a list.
  const usable = (a: ActionId) => {
    if (["copy", "paste", "palette", "allow", "deny"].includes(a)) return false;
    if (a === "split" || a === "view") return !!app.extra[a];
    if (a === "next" || a === "prev") return app.order.length > 1;
    if (a === "close") return app.route === "sessions" && !!app.current;
    if (a === "find" || a === "panel" || a === "share") return !!app.current;
    return true;
  };

  const items = $derived.by<Item[]>(() => {
    const q = query.trim();
    const lib = hosts.lib;
    const words = q.toLowerCase().split(/\s+/);
    const match = (text: string) => words.every((w) => text.toLowerCase().includes(w));
    const address = q.replace(/^ssh\s+/, "");
    const typed: Item[] = address.includes("@")
      ? [
          { group: "Address", icon: "terminal", name: `Connect to ${address}`, run: () => void app.open(api.openAddress(address)) },
          { group: "Address", icon: "plus", name: `Save ${address} as a host`, run: () => void hosts.add(address) },
        ]
      : [];
    const sessions: Item[] = app.live.sessions.filter((s) => match(`${s.name} session`)).map((s) => ({ group: "Open sessions", icon: "sessions", name: s.name, note: s.alive && !waits(s) ? "" : status(s).text, run: () => app.show(s.id) }));
    const saved: Item[] = lib.hosts
      .filter((h) => !q || hostMatches(lib, h, q))
      .sort((a, b) => (b.last_used ?? "").localeCompare(a.last_used ?? ""))
      .slice(0, q ? 50 : 6)
      .map((h) => ({ group: q ? "Hosts" : "Recent hosts", icon: h.kind, name: h.name, note: [loginText(lib, h), path(lib, h.folder)].filter(Boolean).join("  ·  "), run: () => hosts.open(h.id) }));
    const actions: Item[] = [
      ...ACTIONS.filter((a) => usable(a.id)).map((a) => ({ group: "Actions", icon: "chevron" as const, name: a.id === "pause" && app.live.paused ? "Resume all agents" : a.name, keys: comboFor(app.settings.shortcuts, a.id), run: () => app.perform(a.id) })),
      ...PAGES.map(([name, icon, run]) => ({ group: "Actions", icon, name, run })),
    ].filter((a) => match(a.name));
    return [...typed, ...sessions, ...saved, ...actions];
  });
  const on = $derived(Math.min(at, items.length - 1));

  const close = () => (hosts.palette = false);
  function run(item: Item) {
    close();
    item.run();
  }
  function keys(e: KeyboardEvent) {
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (by) {
      e.preventDefault();
      at = (on + by + items.length) % Math.max(items.length, 1);
      document.getElementById(`${id}-${at}`)?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (items[on]) run(items[on]);
    }
  }
  const open = (el: HTMLDialogElement) => {
    el.showModal();
    // The window behind gets the focus back, unless the choice moves it elsewhere.
    return () => el.close();
  };
</script>

<dialog {@attach open} aria-label="Find a host or command" oncancel={(e) => (e.preventDefault(), close())} onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="box">
    <input
      class="field"
      role="combobox"
      aria-label="Find a host, a session or a command"
      aria-expanded="true"
      aria-controls="{id}-list"
      aria-activedescendant={items.length ? `${id}-${on}` : undefined}
      placeholder="Find a host or command, or type user@host"
      spellcheck="false"
      autocomplete="off"
      bind:value={query}
      oninput={() => (at = 0)}
      onkeydown={keys}
    />
    <div class="list" role="listbox" id="{id}-list" aria-label="Results">
      {#each items as item, i (i)}
        {#if item.group !== items[i - 1]?.group}<div class="group note" role="presentation">{item.group}</div>{/if}
        <button id="{id}-{i}" role="option" tabindex="-1" aria-selected={i === on} class={{ on: i === on }} onpointermove={() => (at = i)} onclick={() => run(item)}>
          <span class="mut"><Icon name={item.icon} size={16} /></span>
          <span class="name cut">{item.name}</span>
          <span class="grow cut note">{item.note}</span>
          {#if item.keys}<kbd>{item.keys}</kbd>{/if}
        </button>
      {:else}
        <p class="mut">Nothing matches. Type user@host to connect to a new server.</p>
      {/each}
    </div>
  </div>
</dialog>

<style>
  dialog { width: min(600px, calc(100vw - 40px)); max-height: min(460px, calc(100vh - 120px)); margin-top: 80px; padding: 0; overflow: hidden; border: 1px solid var(--line); border-radius: 12px; background: var(--side); color: var(--fg); box-shadow: 0 20px 60px rgb(0 0 0 / 0.4); animation: in 140ms var(--ease); }
  dialog::backdrop { background: rgb(0 0 0 / 0.35); }
  .box { display: flex; flex-direction: column; max-height: inherit; }
  input { flex: none; height: 44px; margin: 10px 10px 6px; width: calc(100% - 20px); }
  .list { min-height: 0; overflow: auto; padding: 0 6px 6px; }
  .group { padding: 8px 10px 4px; }
  button { width: 100%; height: 36px; padding: 0 10px; display: flex; align-items: center; gap: 10px; border-radius: 7px; }
  button.on { background: var(--raise); }
  .name { max-width: 60%; flex: none; }
  kbd { flex: none; font: 500 12px var(--ui); color: var(--mut); }
  p { padding: 12px 10px; }
  @keyframes in { from { opacity: 0; transform: translateY(-6px); } }
</style>
