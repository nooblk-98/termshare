// Who a credential is offered to: every host, a folder, or one host.

import { app } from "../app.svelte";
import { hostsApi } from "./api";
import { hosts, type Scope } from "./hosts.svelte";

export const scopeKey = (s: Scope) => (s.kind === "global" ? "global" : `${s.kind}:${s.id}`);

/** The name of a scope as a credential is called after it. Empty for every host. */
export function scopeName(key: string): string {
  const [kind, at] = key.split(":");
  const list = kind === "folder" ? hosts.lib.folders : kind === "host" ? hosts.lib.hosts : [];
  return list.find((x) => x.id === Number(at))?.name ?? "";
}

/** Add a new credential to its folder or host. A global one already says so itself. */
export async function attach(credential: number, key: string) {
  const [kind, at] = key.split(":");
  const folder = kind === "folder" ? hosts.lib.folders.find((f) => f.id === Number(at)) : undefined;
  const host = kind === "host" ? hosts.lib.hosts.find((h) => h.id === Number(at)) : undefined;
  if (folder) await app.do(hostsApi.saveFolder({ ...folder, credentials: [...folder.credentials, credential] }));
  if (host) await app.do(hostsApi.saveHost({ ...host, credentials: [...host.credentials, credential] }));
}
