// How hosts, folders and sessions are arranged on screen.

import type { Folder } from "./bindings/Folder";
import type { Host } from "./bindings/Host";
import type { HostKind } from "./bindings/HostKind";
import type { Library } from "./bindings/Library";
import type { SessionView } from "./bindings/SessionView";

export type Row = {
  id: number;
  depth: number;
  name: string;
  /** Profile set on this very host or folder. */
  note: string;
  /** Set for hosts only. */
  kind?: HostKind;
  open?: boolean;
  /** Colour index of the top-level folder, for folders. */
  color?: number | null;
};

/** Folders above and including `id`, from the top. Stops at a loop or a missing parent. */
export function chain(lib: Library, id: number | null): Folder[] {
  const out: Folder[] = [];
  for (let at = id; at !== null; ) {
    const f = lib.folders.find((x) => x.id === at);
    if (!f || out.includes(f)) break;
    out.unshift(f);
    at = f.parent;
  }
  return out;
}

const hostRow = (h: Host, depth: number): Row => ({ id: h.id, depth, name: h.name, note: h.profile ?? "", kind: h.kind, color: h.color });

export function hostMatches(lib: Library, h: Host, query: string): boolean {
  const text = [h.name, h.address, h.user, ...chain(lib, h.folder).map((f) => f.name)].join(" ").toLowerCase();
  return query.toLowerCase().split(/\s+/).every((w) => text.includes(w));
}

/** The colour of a folder: its own, or that of the nearest folder around it that has one. */
export const folderColor = (lib: Library, id: number | null) => chain(lib, id).reverse().find((f) => f.color !== null)?.color ?? null;

export const hostColor = (lib: Library, host: { color: number | null; folder: number | null }) => host.color ?? folderColor(lib, host.folder);

/** The tree as the sidebar shows it. With a query: matching hosts only, without folders. */
export function treeRows(lib: Library, folded: number[], query = ""): Row[] {
  if (query.trim()) return lib.hosts.filter((h) => hostMatches(lib, h, query.trim())).map((h) => hostRow(h, 0));
  const out: Row[] = [];
  const add = (f: Folder, depth: number) => {
    const open = !folded.includes(f.id);
    out.push({ id: f.id, depth, name: f.name, note: f.profile ?? "", open, color: folderColor(lib, f.id) });
    if (!open) return;
    out.push(...lib.hosts.filter((h) => h.folder === f.id).map((h) => hostRow(h, depth + 1)));
    for (const sub of lib.folders.filter((x) => x.parent === f.id)) add(sub, depth + 1);
  };
  for (const f of lib.folders.filter((x) => x.parent === null)) add(f, 0);
  out.push(...lib.hosts.filter((h) => h.folder === null).map((h) => hostRow(h, 0)));
  return out;
}

export type TabGroup = { folder: Folder | null; sessions: SessionView[] };

/** Sessions by top-level folder, in the order the tabs show them. Ungrouped ones come last. */
export function tabGroups(lib: Library, sessions: SessionView[]): TabGroup[] {
  const root = (s: SessionView) => {
    const host = s.host === null ? undefined : lib.hosts.find((h) => h.id === s.host);
    const top = host && chain(lib, host.folder)[0];
    return top?.parent === null ? top : undefined;
  };
  const groups: TabGroup[] = lib.folders.filter((f) => f.parent === null).map((folder) => ({ folder, sessions: sessions.filter((s) => root(s) === folder) }));
  groups.push({ folder: null, sessions: sessions.filter((s) => !root(s)) });
  return groups.filter((g) => g.sessions.length > 0);
}

/** The session that takes the place of a closed one: the next tab, or the one before. */
export function neighbour(order: number[], closed: number): number | null {
  const at = order.indexOf(closed);
  return order[at + 1] ?? order[at - 1] ?? null;
}
