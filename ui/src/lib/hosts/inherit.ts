// What hosts and folders hand down and take over. The rules are those of `library.rs`.

import type { Credential } from "../bindings/Credential";
import type { Folder } from "../bindings/Folder";
import type { Host } from "../bindings/Host";
import type { Library } from "../bindings/Library";
import type { Origin } from "../bindings/Origin";
import { chain } from "../library";

export const SIGN_IN = { key: "SSH key", password: "Password", agent: "SSH agent" } as const;

export const originLabel = (o: Origin) => (o === "Host" ? "Set on host" : o === "App" ? "App default" : `From ${o.Folder}`);

/** A login a host can use. `from` is the folder that offers it, or null for the host itself. */
export type Offer = { credential: Credential; from: Folder | null; default: boolean };

const find = (lib: Library, id: number) => lib.credentials.find((c) => c.id === id);

/** The credential a folder hands down, and the folder that set it. */
export function folderCredential(lib: Library, folder: number | null): { credential: Credential; from: Folder } | undefined {
  for (const from of chain(lib, folder).reverse())
    for (const id of from.credentials) {
      const credential = find(lib, id);
      if (credential) return { credential, from };
    }
  return undefined;
}

/** Every login of a host: its own first, then those of each folder around it. */
export function offers(lib: Library, host: Pick<Host, "folder" | "credentials" | "default_credential">): Offer[] {
  const out: Offer[] = [];
  const add = (ids: number[], from: Folder | null) => {
    for (const id of ids) {
      const credential = find(lib, id);
      if (credential && !out.some((o) => o.credential === credential)) out.push({ credential, from, default: false });
    }
  };
  add(host.credentials, null);
  for (const f of chain(lib, host.folder).reverse()) add(f.credentials, f);
  const fallback = folderCredential(lib, host.folder)?.credential.id ?? out[0]?.credential.id;
  const chosen = out.some((o) => o.credential.id === host.default_credential) ? host.default_credential : fallback;
  for (const o of out) o.default = o.credential.id === chosen;
  return out;
}

/** The login a host uses when nobody picks one, and why. */
export function defaultLogin(lib: Library, host: Host): { credential: Credential | null; why: string } {
  const offer = offers(lib, host).find((o) => o.default);
  if (!offer) return { credential: null, why: "Asks when you connect" };
  if (!offer.from) return { credential: offer.credential, why: "Set on host" };
  return { credential: offer.credential, why: host.default_credential === offer.credential.id ? "Picked for host" : `From ${offer.from.name}` };
}

/** "deploy@web-01.example.com", as far as it is known. */
export function loginText(lib: Library, host: Host): string {
  const user = defaultLogin(lib, host).credential?.user || host.user;
  return user ? `${user}@${host.address}` : host.address;
}

export const path = (lib: Library, folder: number | null) => chain(lib, folder).map((f) => f.name).join(" / ");

/** Is a folder inside another one, or the same? */
export const within = (lib: Library, folder: number | null, root: number | null) => root === null || chain(lib, folder).some((f) => f.id === root);

/** Every folder with its depth, parents before what is inside them. */
export function folderTree(lib: Library): { folder: Folder; depth: number }[] {
  const walk = (parent: number | null, depth: number): { folder: Folder; depth: number }[] =>
    lib.folders.filter((f) => f.parent === parent).flatMap((folder) => [{ folder, depth }, ...walk(folder.id, depth + 1)]);
  return walk(null, 0);
}

/** "3 hosts", "1 folder". */
export const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
