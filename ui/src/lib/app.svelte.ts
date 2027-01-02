// The state of the page: what the Rust side reports, and what the user is looking at.

import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { Agent } from "./bindings/Agent";
import type { Approval } from "./bindings/Approval";
import type { Config } from "./bindings/Config";
import type { Live } from "./bindings/Live";
import type { SessionView } from "./bindings/SessionView";
import type { Settings } from "./bindings/Settings";
import { neighbour, tabGroups } from "./library";
import { actionFor, comboOf, type ActionId } from "./shortcuts";
import { applyTokens, tokens } from "./theme";

export type Route = "sessions" | "hosts" | "profiles" | "activity" | "settings";
export type SettingsPage = "appearance" | "shortcuts" | "agents" | "notifications" | "passwords" | "recording" | "startup" | "about";
export type AgentState = "paused" | "needs you" | "working" | "idle";
export type MenuItem = { label: string; run: () => void; danger?: boolean } | "line";
export type Dialog = { kind: "rename"; id: number; name: string } | { kind: "paste"; id: number; text: string };

/** What a terminal on screen can do for the shortcuts. */
export type TerminalHandle = { focus(): void; copy(): boolean; paste(): void; insert(text: string): void; /** Pixels from the top of the terminal to the end of the cursor's line. */ cursorBottom(): number };

/** Below this width the hosts sidebar makes room for the terminal. */
const NARROW = 1000;
/** A card must be on screen this long before an answer counts: a key meant for the shell may land on it. */
const SETTLE = 400;

class App {
  live = $state.raw<Live>()!;
  config = $state.raw<Config>()!;
  version = "";
  windows = true;

  route = $state<Route>("sessions");
  settingsPage = $state<SettingsPage>("appearance");
  selected = $state<number | null>(null);
  foldedGroups = $state<number[]>([]);
  searching = $state(false);
  panelLog = $state(false);
  menu = $state.raw<{ x: number; y: number; items: MenuItem[] } | null>(null);
  dialog = $state.raw<Dialog | null>(null);
  notice = $state.raw<{ text: string; id: number } | null>(null);
  later = $state<number[]>([]);
  clock = $state(Date.now());
  width = $state(window.innerWidth);
  /** The user opened or closed the sidebar while the window was narrow. */
  hostsForced = $state<boolean | null>(null);

  settings = $derived(this.config?.settings);
  tokens = $derived(tokens(this.settings?.app_theme ?? "", this.settings?.agent_color ?? ""));
  groups = $derived(this.live ? tabGroups(this.settings.library, this.live.sessions) : []);
  order = $derived(this.groups.flatMap((g) => g.sessions.map((s) => s.id)));
  current = $derived(this.live?.sessions.find((s) => s.id === this.selected));
  hostsShown = $derived(this.width < NARROW ? (this.hostsForced ?? false) : !this.settings?.hosts_collapsed);
  panelShown = $derived(!this.settings?.panel_collapsed && this.route === "sessions" && !!this.current);
  /** Sessions side by side. The selected one is the active part. */
  split = $state<number[]>([]);
  shown = $derived(this.selected === null ? [] : this.split.includes(this.selected) ? this.split : [this.selected]);
  /** Approvals whose card is on screen, those of the active part first. */
  cards = $derived(this.route === "sessions" && !this.live?.paused ? [...new Set([this.selected, ...this.shown])].flatMap((id) => this.live.approvals.filter((a) => id !== null && a.session === id)) : []);
  hidden = $derived(this.live?.paused ? [] : this.live.approvals.filter((a) => !this.cards.includes(a) && !this.later.includes(a.id)));

  /** Shortcuts that belong to one area. True when the key was used. */
  extra: Partial<Record<ActionId, () => boolean>> = {};
  // Doors to other areas. Each layer component sets its own when it loads.
  /** Ask for the vault's master password if it is locked. False when the user cancels. */
  unlockVault: () => Promise<boolean> = async () => false;
  /** Show the form for a new host, filled in with an address if there is one. */
  addHost: (address?: string, folder?: number) => void = () => {};
  /** Show the share dialog of a session. */
  openShare: (id: number) => void = () => this.togglePanel(true);

  /** Keys of the user went to a session's terminal. */
  onTyped: (id: number) => void = () => {};

  terminals = new Map<number, TerminalHandle>();
  /** When each approval card came on screen. */
  shownAt = new Map<number, number>();

  async start() {
    // Listen first, so no change between the first read and the events is lost.
    await Promise.all([
      listen<Live>("live", (e) => this.#setLive(e.payload)),
      listen<Config>("config", (e) => (this.config = e.payload)),
      listen<number>("access-ended", (e) => this.say(`Agent access to ${this.#name(e.payload)} ended`)),
    ]);
    const boot = await api.boot();
    this.version = boot.version;
    this.windows = boot.windows;
    this.config = boot.config;
    this.#setLive(boot.live);
    this.selected = this.order[0] ?? null;
    applyTokens(this.tokens);
    if (boot.screen) {
      const [route, page] = boot.screen.split("/");
      this.route = route as Route;
      if (page) this.settingsPage = page as SettingsPage;
    }
    if (boot.crashed) this.say("termshare closed unexpectedly last time. Your sessions were opened again.");
    setInterval(() => (this.clock = Date.now()), 1000);
    window.addEventListener("resize", () => {
      if (window.innerWidth >= NARROW) this.hostsForced = null;
      this.width = window.innerWidth;
    });
    window.addEventListener("keydown", (e) => this.#key(e), { capture: true });
  }

  #name = (id: number) => this.live.sessions.find((s) => s.id === id)?.name ?? "a session";

  #setLive(live: Live) {
    const before = this.live ? this.order : [];
    this.live = live;
    const open = (id: number) => live.sessions.some((s) => s.id === id);
    // An agent or the other end may close the session on screen.
    if (this.selected !== null && before.includes(this.selected) && !open(this.selected)) this.selected = (this.split.includes(this.selected) ? this.split.find(open) : undefined) ?? neighbour(before, this.selected);
    if (!this.split.every(open)) this.split = this.split.filter(open);
    if (this.split.length === 1) this.split = [];
    this.selected ??= this.order[0] ?? null;
  }

  // ---------- agents ----------

  agentsIn(s: SessionView): Agent[] {
    return s.shared ? this.live.agents.filter((a) => a.sessions.includes(s.id)) : [];
  }
  waitingIn = (id: number) => this.live.approvals.filter((a) => a.session === id).length;

  agentState(s: SessionView): AgentState {
    if (this.live.paused) return "paused";
    if (this.waitingIn(s.id)) return "needs you";
    return s.running || s.typing ? "working" : "idle";
  }

  /** Answer a card. Ignored while the card is too new to have been read. */
  answer(a: Approval, allow: boolean) {
    const shown = this.shownAt.get(a.id);
    if (shown === undefined || performance.now() - shown < SETTLE) return;
    void this.do(api.answer(a.id, { kind: allow ? "once" : "deny" }));
  }

  // ---------- actions ----------

  /** Wait for a call; show its error as a notice. */
  async do<T>(call: Promise<T>): Promise<T | undefined> {
    try {
      return await call;
    } catch (e) {
      this.say(String(e));
      return undefined;
    }
  }

  say(text: string) {
    const id = (this.notice?.id ?? 0) + 1;
    this.notice = { text, id };
    setTimeout(() => {
      if (this.notice?.id === id) this.notice = null;
    }, 5000);
  }

  set = (patch: Partial<Settings>) => void this.do(api.patchSettings(patch));

  async open(call: Promise<number>) {
    const id = await this.do(call);
    if (id !== undefined) this.show(id);
  }

  /** Go to a page of the settings. */
  openSettings(page: SettingsPage) {
    this.settingsPage = page;
    this.route = "settings";
  }

  show(id: number) {
    this.selected = id;
    this.route = "sessions";
    this.searching = false;
    requestAnimationFrame(() => this.terminals.get(id)?.focus());
  }

  close(id: number) {
    if (this.selected === id) this.selected = this.shown.find((x) => x !== id) ?? neighbour(this.order, id);
    void this.do(api.closeSession(id));
  }

  toggleHosts() {
    if (this.width < NARROW) this.hostsForced = !this.hostsShown;
    else this.set({ hosts_collapsed: this.hostsShown });
  }

  togglePanel(open = !this.panelShown) {
    if (open) this.route = "sessions";
    this.set({ panel_collapsed: !open });
  }

  focusTerminal = () => this.selected !== null && this.terminals.get(this.selected)?.focus();

  async copy(text: string, done: string) {
    await this.do(api.copyText(text));
    this.say(done);
  }

  #step(by: number) {
    const n = this.order.length;
    if (n) this.show(this.order[(this.order.indexOf(this.selected ?? -1) + by + n) % n]!);
  }

  #key(e: KeyboardEvent) {
    // A dialog hides the cards and takes the keys.
    if (this.dialog || document.querySelector("dialog[open]")) return;
    const action = actionFor(this.settings.shortcuts, comboOf(e));
    if (action && this.#run(action, e)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    } else if (["F5", "F7", "F12"].includes(e.key) || (e.ctrlKey && /^[+\-=0]$/.test(e.key))) {
      // Browser keys (reload, caret browsing, zoom). The terminal still gets them.
      e.preventDefault();
    }
  }

  /** False lets the key through to the terminal or text field. */
  #run(action: ActionId, e: KeyboardEvent): boolean {
    const terminal = this.selected === null ? undefined : this.terminals.get(this.selected);
    const inTerminal = e.target instanceof Element && !!e.target.closest(".terminal");
    switch (action) {
      case "shell": return e.repeat || (void this.open(api.openShell()), true);
      case "next": return this.#step(1), true;
      case "prev": return this.#step(-1), true;
      case "close":
        if (this.route !== "sessions" || this.selected === null || e.repeat) return false;
        return this.close(this.selected), true;
      case "find":
        if (!this.current) return false;
        this.route = "sessions";
        this.searching = !this.searching;
        if (!this.searching) this.focusTerminal();
        return true;
      // Text fields copy and paste by themselves.
      case "copy": return inTerminal && (terminal?.copy(), true);
      case "paste": return inTerminal && (terminal?.paste(), true);
      case "hosts": return this.toggleHosts(), true;
      case "panel": return !!this.current && (this.togglePanel(), true);
      case "share": return !!this.current && (this.show(this.current.id), this.openShare(this.current.id), true);
      case "pause": return e.repeat || (void this.do(api.setPaused(!this.live.paused)), true);
      case "allow":
      case "deny": {
        // Only for a card the user can see.
        const card = this.cards[0];
        if (card && !e.repeat) this.answer(card, action === "allow");
        return !!card;
      }
      default: return !e.repeat && (this.extra[action]?.() ?? false);
    }
  }
}

export const app = new App();
