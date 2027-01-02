import { describe, expect, test } from "vitest";
import type { Pasted } from "../bindings/Pasted";
import type { PastedHost } from "../bindings/PastedHost";
import { asCommand, offer } from "./quick";

const read = (patch: Partial<PastedHost>, from: Pasted["from"] = "address"): Pasted => ({
  from,
  hosts: [{ name: "", address: "web", port: 22, user: "", key: "", password: "", options: [], left_out: [], known: false, ...patch }],
});

describe("quick connect", () => {
  test("typed options are read as an ssh command", () => {
    expect(asCommand("me@web -p 2222")).toBe("ssh me@web -p 2222");
    expect(asCommand(" ssh web ")).toBe("ssh web");
    expect(asCommand("me@web")).toBe("me@web");
  });
  test("a bare word is a search while something matches it", () => {
    expect(offer(read({}), 2)).toBeNull();
    expect(offer(read({}), 0)?.to).toBe("web");
    expect(offer(read({ user: "me" }), 2)?.to).toBe("me@web");
    expect(offer(read({ address: "10.0.0.1" }), 2)?.to).toBe("10.0.0.1");
  });
  test("it says what is different and what will not run", () => {
    const o = offer(read({ port: 2222, key: "C:\\k\\id", left_out: [{ name: "ProxyCommand", value: "x", why: "", args: "" }] }, "ssh-command"), 0)!;
    expect(o.about).toBe("Port 2222, key id");
    expect(o.refused).toBe("ProxyCommand");
    expect(offer(read({}, "ssh-config"), 0)).toBeNull();
  });
});
