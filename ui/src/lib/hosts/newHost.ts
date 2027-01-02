// What a paste does to the form for a new host. Reading the text itself is done in Rust
// (`paste.rs`); this is only about the fields on screen.

import type { Credential } from "../bindings/Credential";
import type { HostKind } from "../bindings/HostKind";
import type { LeftOut } from "../bindings/LeftOut";
import type { Pasted } from "../bindings/Pasted";
import type { PasteKind } from "../bindings/PasteKind";
import type { SshOption } from "../bindings/SshOption";

export type Field = "address" | "user" | "port" | "name" | "cred";

export type Filled = {
  address: string;
  user: string;
  port: string;
  name: string;
  /** Path of a key file that came with the paste. */
  key: string;
  /** Password that came with the paste. It lives here until it is saved as a secret. */
  password: string;
  /** "folder", "agent", a new "key" or "password", or the id of a saved credential. */
  cred: string;
  options: SshOption[];
  leftOut: LeftOut[];
  /** Fields the last paste filled in. */
  tagged: Field[];
  known: boolean;
};

export type Method = "folder" | "password" | "key" | "agent";

/** The way to sign in that a choice belongs to. */
export function method(cred: string, saved: Pick<Credential, "id" | "auth">[]): Method {
  if (cred === "folder" || cred === "agent" || cred === "key" || cred === "password") return cred;
  return saved.find((c) => String(c.id) === cred)?.auth.kind ?? "folder";
}

export const KINDS: [HostKind, string][] = [["server", "Server"], ["database", "Database"], ["layers", "Cache or worker"], ["container", "Container"], ["home", "Home"], ["web", "Website"]];
export const TIMES: [number | null, string][] = [[60, "1 hour"], [15, "15 minutes"], [240, "4 hours"], [null, "Until I end it"]];
export const SOURCES: Record<PasteKind, string> = { address: "address", "ssh-command": "ssh command", "ssh-config": "SSH config", details: "server details", list: "list" };

/**
 * Should a paste into a field be read as a whole, instead of landing in the field?
 * Several lines and ssh commands always are. The address box also reads a login that
 * replaces all of it.
 */
export function asksParser(text: string, field: Field, whole: boolean): boolean {
  const value = text.trim();
  if (value.includes("\n") || /^(?:[$#>]\s*|PS [^>]*>\s*|[A-Z]:\\[^>]*>\s*)?ssh(\.exe)?\s/i.test(value)) return true;
  if (!whole) return false;
  if (field === "address") return /[\s@:[]/.test(value);
  return field === "user" && value.includes("@");
}

const list = (words: string[]) => (words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`);

/** The form after one host was read, and a line that says what changed. */
export function fill(form: Filled, result: Pasted): { form: Filled; filled: string } {
  const h = result.hosts[0]!;
  // A command or a config says everything about the connection; a login only part of it.
  const rich = result.from !== "address";
  const next: Filled = rich
    ? { ...form, address: "", user: "", port: "22", key: "", password: "", cred: "folder", options: h.options, leftOut: h.left_out, tagged: [] }
    : { ...form, tagged: [] };
  next.known = h.known;
  const got: string[] = [];
  const put = (field: "address" | "user" | "port" | "name", value: string, word: string) => {
    if (!value) return;
    next[field] = value;
    next.tagged.push(field);
    got.push(word);
  };
  put("address", h.address, "address");
  put("user", h.user, "user");
  put("port", rich || h.port !== 22 ? String(h.port) : "", "port");
  put("name", h.name, "name");
  if (h.key) {
    Object.assign(next, { key: h.key, cred: "key" });
    next.tagged.push("cred");
    got.push("key");
  }
  if (h.password) {
    Object.assign(next, { password: h.password, cred: "password" });
    next.tagged.push("cred");
    got.push("password");
  }
  if (rich && h.options.length) got.push(h.options.length === 1 ? "1 option" : `${h.options.length} options`);
  // A single thing needs no summary: it is in plain sight.
  if (got.length < 2) return { form: { ...next, tagged: [] }, filled: "" };
  return { form: next, filled: `Filled in ${list(got)}${rich ? ` from your ${SOURCES[result.from]}` : ""}.` };
}

/** An option as a line of an SSH config would say it. */
export const optionLine = (o: SshOption) => (o.name.startsWith("-") ? o.args : `${o.name} ${o.value}`.trim());
