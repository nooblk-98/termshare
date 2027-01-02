// What the hosts screen and its dialogs are showing, and what the menus do.

import { api } from "../api";
import { app, type MenuItem } from "../app.svelte";
import type { Folder } from "../bindings/Folder";
import type { Host } from "../bindings/Host";
import { hostsApi } from "./api";
import { offers, within } from "./inherit";

/** Who a credential is offered to. */
export type Scope = { kind: "global" } | { kind: "folder" | "host"; id: number };

export type HostsDialog =
  | { kind: "import" }
  | { kind: "credential"; id: number | null; scope?: Scope }
  | { kind: "delete-credential"; id: number }
  | { kind: "keygen"; scope?: Scope }
  | { kind: "put-key"; id: number }
  | { kind: "new-folder"; parent: number | null }
  | { kind: "move-host"; id: number }
  | { kind: "move-folder"; id: number }
  | { kind: "delete-host"; id: number }
  | { kind: "delete-folder"; id: number };

const BLANK: Host = {
  id: 0, name: "", address: "", port: 22, user: "", folder: null, kind: "server", profile: null, credentials: [], default_credential: null,
  share_minutes: 60, terminal_theme: null, extra_args: "", color: null, last_used: null,
};

class Hosts {
  /** The folder on screen. `null` shows all hosts. */
  folder = $state<number | null>(null);
  selected = $state<number | null>(null);
  editing = $state(false);
  /** A host that is not saved yet, and the text its form starts from. */
  draft = $state.raw<{ host: Host; text: string } | null>(null);
  folderSettings = $state(false);
  /** What the credentials screen shows. `null` shows everything. */
  credentials = $state<Scope | null>(null);
  /** The credential whose details are open. */
  picked = $state<number | null>(null);
  view = $state<"gallery" | "list" | null>(null);
  dialog = $state.raw<HostsDialog | null>(null);
  palette = $state(false);

  lib = $derived(app.settings.library);
  host = $derived(this.lib.hosts.find((h) => h.id === this.selected));

  sessionOf = (host: number) => app.live.sessions.findLast((s) => s.host === host);

  /** Show the session of a host, or connect when there is none. */
  open(host: number, credential: number | null = null) {
    const s = credential === null ? this.sessionOf(host) : undefined;
    if (s) app.show(s.id);
    else void app.open(api.openHost(host, credential));
  }

  pickFolder(id: number | null) {
    this.folder = id;
    this.view = null;
    this.folderSettings = false;
    if (id === null || (this.host && !within(this.lib, this.host.folder, id))) this.selected = null;
    this.draft = null;
  }

  select(id: number, editing = false) {
    this.draft = null;
    this.selected = id;
    this.editing = editing;
  }

  closeDetails() {
    this.draft = null;
    this.selected = null;
  }

  /** Show a host or a folder on the hosts screen with its settings open. */
  hostSettings(id: number) {
    app.route = "hosts";
    this.select(id, true);
  }
  openFolderSettings(id: number) {
    app.route = "hosts";
    this.pickFolder(id);
    this.folderSettings = true;
  }

  /** Open the form for a new host. */
  add(address = "", folder: number | null = null) {
    // A typed address with options, such as "me@web-01 -p 2222", is an ssh command without "ssh".
    const text = /\s/.test(address) && !/^ssh\s/i.test(address) ? `ssh ${address}` : address;
    app.route = "hosts";
    this.selected = null;
    this.draft = { host: { ...BLANK, folder }, text };
  }

  async duplicate(h: Host) {
    const id = await app.do(hostsApi.saveHost({ ...h, id: 0, name: `${h.name.slice(0, 55)}-copy` }));
    if (id !== undefined) this.hostSettings(id);
  }

  hostMenu(h: Host): MenuItem[] {
    const logins = offers(this.lib, h);
    return [
      { label: this.sessionOf(h.id) ? "Open session" : "Connect", run: () => this.open(h.id) },
      ...(logins.length > 1 ? logins.map(({ credential: c }) => ({ label: `Connect as ${c.user || c.name} (${c.name})`, run: () => this.open(h.id, c.id) })) : []),
      "line",
      { label: "Host settings", run: () => this.hostSettings(h.id) },
      { label: "Move to folder…", run: () => (this.dialog = { kind: "move-host", id: h.id }) },
      { label: "Duplicate", run: () => void this.duplicate(h) },
      "line",
      { label: "Delete host…", danger: true, run: () => (this.dialog = { kind: "delete-host", id: h.id }) },
    ];
  }

  folderMenu(f: Folder): MenuItem[] {
    return [
      { label: "Add host here", run: () => void this.add("", f.id) },
      { label: "New folder inside", run: () => (this.dialog = { kind: "new-folder", parent: f.id }) },
      "line",
      { label: "Folder settings", run: () => this.openFolderSettings(f.id) },
      { label: "Move to folder…", run: () => (this.dialog = { kind: "move-folder", id: f.id }) },
      "line",
      { label: "Delete folder…", danger: true, run: () => (this.dialog = { kind: "delete-folder", id: f.id }) },
    ];
  }

  menu(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    app.menu = { x: e.clientX, y: e.clientY, items };
  }
}

export const hosts = new Hosts();
