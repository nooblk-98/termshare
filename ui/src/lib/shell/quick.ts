// What the new tab and quick connect list for what was typed.

import type { Pasted } from "../bindings/Pasted";

/** Typed words such as "me@web -p 2222" are an ssh command without "ssh". */
export const asCommand = (query: string) => {
  const q = query.trim();
  return /\s/.test(q) && !/^ssh\s/i.test(q) ? `ssh ${q}` : q;
};

export type Offer = { to: string; about: string; refused: string };

/**
 * The connection to offer for what was typed, if it is one. A single word such as "web"
 * is only offered when nothing else goes by it, as it is more likely a search.
 */
export function offer(read: Pasted | null, others: number): Offer | null {
  if (!read || read.hosts.length !== 1 || (read.from !== "address" && read.from !== "ssh-command")) return null;
  const h = read.hosts[0]!;
  if (read.from === "address" && !h.user && others && !/[.:]/.test(h.address)) return null;
  const about = [h.port === 22 ? "" : `Port ${h.port}`, h.key ? `key ${h.key.split(/[\\/]/).pop()}` : "", ...h.options.map((o) => (o.name === "ProxyJump" ? `through ${o.value}` : ""))];
  return {
    to: h.user ? `${h.user}@${h.address}` : h.address,
    about: about.filter(Boolean).join(", ") || "New server",
    refused: h.left_out.map((l) => l.name).join(", "),
  };
}
