import { describe, expect, test } from "vitest";
import type { Pasted } from "../bindings/Pasted";
import type { PastedHost } from "../bindings/PastedHost";
import { asksParser, fill, method, type Filled } from "./newHost";

const form: Filled = { address: "old", user: "me", port: "2200", name: "mine", key: "", password: "", cred: "7", options: [], leftOut: [], tagged: [], known: false };
const host = (patch: Partial<PastedHost>): PastedHost => ({ name: "", address: "web", port: 22, user: "", key: "", password: "", options: [], left_out: [], known: false, ...patch });
const pasted = (from: Pasted["from"], patch: Partial<PastedHost>): Pasted => ({ from, hosts: [host(patch)] });

describe("new host form", () => {
  test("a login keeps what it does not mention", () => {
    const { form: f, filled } = fill(form, pasted("address", { user: "deploy" }));
    expect([f.address, f.user, f.port, f.name, f.cred]).toEqual(["web", "deploy", "2200", "mine", "7"]);
    expect(filled).toBe("Filled in address and user.");
  });
  test("a command replaces the connection and keeps the name", () => {
    const { form: f, filled } = fill(form, pasted("ssh-command", { key: "~/.ssh/id" }));
    expect([f.address, f.user, f.port, f.name, f.key, f.cred]).toEqual(["web", "", "22", "mine", "~/.ssh/id", "key"]);
    expect(filled).toBe("Filled in address, port and key from your ssh command.");
  });
  test("a password is chosen as the way to sign in", () => {
    expect(fill(form, pasted("details", { user: "root", password: "x" })).form.cred).toBe("password");
  });
  test("a saved credential belongs to its way of signing in", () => {
    const saved = [{ id: 3, auth: { kind: "agent" as const } }];
    expect([method("3", saved), method("key", saved), method("9", saved)]).toEqual(["agent", "key", "folder"]);
  });
  test("only text that belongs elsewhere is taken from the field", () => {
    expect(asksParser("ssh me@web", "name", false)).toBe(true);
    expect(asksParser("PS C:\\> ssh web", "port", false)).toBe(true);
    expect(asksParser("Host a\n  User b", "user", false)).toBe(true);
    expect(asksParser("me@web", "address", true)).toBe(true);
    expect(asksParser("me@web", "address", false)).toBe(false);
    expect(asksParser("web-01", "address", true)).toBe(false);
    expect(asksParser("My web server", "name", true)).toBe(false);
  });
});
