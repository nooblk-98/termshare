// Shared by the new tab and quick connect: the rows both of them list.

import { api } from "../api";
import { app } from "../app.svelte";
import type { Host } from "../bindings/Host";
import type { LocalShell } from "../bindings/LocalShell";
import type { Pasted } from "../bindings/Pasted";
import { hostsApi } from "../hosts/api";
import { hosts } from "../hosts/hosts.svelte";
import { loginText, path } from "../hosts/inherit";
import type { IconName } from "../icons";
import { hostMatches } from "../library";
import { asCommand, offer } from "./quick";

export type Row = { key: string; icon: IconName; name: string; sub?: string; note?: string; into?: boolean; run: () => void; menu?: (e: MouseEvent) => void; save?: () => void };

export const quick = new (class {
  open = $state(false);
  shells = $state.raw<LocalShell[]>([]);

  /** Shells come and go with what is installed, so look again each time. */
  look() {
    void api.listShells().then((s) => (this.shells = s), () => {});
  }
})();

export const openSession = (h: Host) => app.live.sessions.find((s) => s.host === h.id && s.alive);

export function hostRow(h: Host, sub: "login" | "folder", note = ""): Row {
  const lib = app.settings.library;
  const open = openSession(h);
  return { key: `h${h.id}`, icon: h.kind, name: h.name, sub: sub === "login" ? loginText(lib, h) : path(lib, h.folder), note: open ? "Open" : note, run: () => (open ? app.show(open.id) : void app.open(api.openHost(h.id))), menu: (e) => hosts.menu(e, hosts.hostMenu(h)) };
}

export function shellRows(query = ""): Row[] {
  const all = quick.shells.length ? quick.shells : [{ id: "", name: "Local shell" }];
  return all
    .filter((s) => s.name.toLowerCase().includes(query.toLowerCase()))
    .map((s) => ({ key: `s${s.id}`, icon: "terminal" as const, name: s.name, run: () => void app.open(api.openShell(s.id || null)) }));
}

/** Hosts used last, then addresses typed before that are not saved. */
export function recentRows(): Row[] {
  const lib = app.settings.library;
  const used = lib.hosts.filter((h) => h.last_used).sort((a, b) => b.last_used!.localeCompare(a.last_used!)).slice(0, 4);
  const typed = app.settings.recent_hosts.filter((a) => !lib.hosts.some((h) => a.split(/[\s@]+/).includes(h.address))).slice(0, 3);
  return [
    ...used.map((h) => hostRow(h, "login")),
    ...typed.map((a) => ({ key: `t${a}`, icon: "terminal" as const, name: a, sub: "Typed before", run: () => void app.open(api.openAddress(a)), save: () => void hosts.add(a) })),
  ];
}

/** Reads what is typed, so that a new server can be offered. */
export class Typed {
  #read = $state.raw<{ query: string; result: Pasted | null }>({ query: "", result: null });
  #pending: Promise<void> = Promise.resolve();
  #last = "";

  read(query: string): Promise<void> {
    const q = query.trim();
    if (q === this.#last) return this.#pending;
    this.#last = q;
    this.#pending = hostsApi.readPaste(asCommand(q)).then(
      (result) => void (q === this.#last && (this.#read = { query: q, result })),
      () => {},
    );
    return this.#pending;
  }

  /** Hosts and shells that match, after the offer to connect when the text is a server. */
  rows(query: string): Row[] {
    const q = query.trim();
    const lib = app.settings.library;
    const found = [
      ...lib.hosts.filter((h) => hostMatches(lib, h, q)).sort((a, b) => (b.last_used ?? "").localeCompare(a.last_used ?? "")).slice(0, 30).map((h) => hostRow(h, "folder")),
      ...shellRows(q),
    ];
    const o = this.#read.query === q ? offer(this.#read.result, found.length) : null;
    if (!o || lib.hosts.some((h) => loginText(lib, h) === o.to)) return found;
    const save: Row = { key: "save", icon: "plus", name: `Save ${o.to} as a host`, sub: o.refused ? `Needed for ${o.refused}` : "Add it to your hosts first", run: () => void hosts.add(q) };
    const go: Row = { key: "go", icon: "terminal", name: `Connect to ${o.to}`, sub: o.about, run: () => void app.open(api.openAddress(q)) };
    // What will not run is not offered to run.
    return o.refused ? [save, ...found] : [go, save, ...found];
  }
}
