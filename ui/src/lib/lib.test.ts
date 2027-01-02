import { describe, expect, test } from "vitest";
import type { Folder } from "./bindings/Folder";
import type { Host } from "./bindings/Host";
import type { Library } from "./bindings/Library";
import type { SessionView } from "./bindings/SessionView";
import { neighbour, tabGroups, treeRows } from "./library";
import { ACTIONS, actionFor, assign, clash, comboFor, comboOf, isUsable, stealsFromShell } from "./shortcuts";
import { ago, clock, isReply, needsPasteCheck, pasteBytes } from "./text";
import { AGENT_COLORS, APP_THEMES, contrast, mix, terminalColors, tokens } from "./theme";

const press = (key: string, mods = "", code = "") => ({ key, code, ctrlKey: mods.includes("c"), altKey: mods.includes("a"), shiftKey: mods.includes("s"), metaKey: false });

describe("theme", () => {
  test("text is readable in every theme", () => {
    for (const theme of APP_THEMES)
      for (const agent of AGENT_COLORS) {
        const t = tokens(theme.id, agent.id);
        const pairs: [string, string, string][] = [
          ["text", t.fg, t.bg], ["muted", t.mut, t.bg], ["muted on sidebar", t.mut, t.side], ["output", t.out, t.term],
          ["allowed", t.ok, t.side], ["prompt", t.ask, t.side], ["refused", t.no, t.side], ["button", t.onsolid, t.solid],
          ["ask badge", t.onask, t.ask], ["agent", t.agent, t.term], ["agent badge", t.onagent, t.agent],
        ];
        for (const [what, fg, bg] of pairs) expect(contrast(fg, bg), `${theme.name} ${agent.name} ${what}`).toBeGreaterThanOrEqual(4.5);
      }
  });
  test("unknown ids fall back", () => {
    expect(tokens("nope", "nope")).toEqual(tokens("graphite", "periwinkle"));
    expect(mix("#000000", "#FFFFFF", 0.5)).toBe("#808080");
  });
});

describe("shortcuts", () => {
  test("every default is usable and unique", () => {
    for (const a of ACTIONS) {
      expect(isUsable(a.combo)).toBe(true);
      expect(clash({}, a.id, a.combo)).toBeUndefined();
    }
  });
  test("key presses read as combos", () => {
    expect(comboOf(press("T", "cs"))).toBe("Ctrl+Shift+T");
    expect(comboOf(press("Tab", "cs"))).toBe("Ctrl+Shift+Tab");
    expect(comboOf(press(" ", "cs"))).toBe("Ctrl+Shift+Space");
    expect(comboOf(press("!", "cs", "Digit1"))).toBe("Ctrl+Shift+1");
    expect(comboOf(press("Shift", "s"))).toBe("");
    expect(actionFor({}, comboOf(press("v", "c")))).toBe("paste");
  });
  test("changes, clashes and resets", () => {
    expect(clash({}, "split", "Ctrl+Shift+B")).toBe("hosts");
    let ch = assign(assign({}, "hosts", ""), "split", "Ctrl+Shift+B");
    expect(comboFor(ch, "hosts")).toBe("");
    expect(actionFor(ch, "Ctrl+Shift+B")).toBe("split");
    ch = assign(ch, "split", "Ctrl+Shift+D");
    expect("split" in ch).toBe(false);
  });
  test("plain keys are refused and shell keys are flagged", () => {
    expect(isUsable("A") || isUsable("Shift+A")).toBe(false);
    expect(isUsable("F5")).toBe(true);
    expect(stealsFromShell("Ctrl+R")).toBe(true);
    expect(stealsFromShell("Ctrl+Shift+R") || stealsFromShell("Ctrl+Tab")).toBe(false);
  });
});

const folder = (id: number, parent: number | null, color: number | null = null): Folder => ({ id, name: `f${id}`, parent, color, profile: null, credentials: [] });
const host = (id: number, inside: number | null): Host => ({ id, name: `h${id}`, address: `10.0.0.${id}`, port: 22, user: "me", folder: inside, kind: "server", profile: null, credentials: [], default_credential: null, share_minutes: null, terminal_theme: null, extra_args: "", color: null, last_used: null });
const lib: Library = { folders: [folder(1, null, 3), folder(2, 1), folder(3, null)], hosts: [host(10, 2), host(11, null), host(12, 3)], credentials: [], next_id: 20 };
const session = (id: number, h: number | null) => ({ id, host: h }) as SessionView;

describe("library", () => {
  test("the tree nests, folds and filters", () => {
    expect(treeRows(lib, []).map((r) => [r.id, r.depth])).toEqual([[1, 0], [2, 1], [10, 2], [3, 0], [12, 1], [11, 0]]);
    expect(treeRows(lib, [])[1]?.color).toBe(3);
    expect(treeRows(lib, [1]).map((r) => r.id)).toEqual([1, 3, 12, 11]);
    expect(treeRows(lib, [], "f1 h10").map((r) => r.id)).toEqual([10]);
  });
  test("a folder loop does not hang", () => {
    const loop: Library = { ...lib, folders: [folder(1, 2), folder(2, 1)] };
    expect(treeRows(loop, []).map((r) => r.id)).toEqual([11]);
    expect(tabGroups(loop, [session(1, 10)]).length).toBe(1);
  });
  test("tabs are grouped by top-level folder", () => {
    const g = tabGroups(lib, [session(1, null), session(2, 12), session(3, 10)]);
    expect(g.map((x) => [x.folder?.id ?? null, x.sessions.map((s) => s.id)])).toEqual([[1, [3]], [3, [2]], [null, [1]]]);
  });
  test("a neighbour takes the place of a closed tab", () => {
    expect([neighbour([1, 2, 3], 2), neighbour([1, 2, 3], 3), neighbour([1], 1)]).toEqual([3, 2, null]);
  });
});

describe("text", () => {
  test("durations read naturally", () => {
    const min = 60_000;
    expect([0.2, 1, 60, 65, 1500, 3400].map((m) => ago(m * min))).toEqual(["less than a minute", "1 min", "1 h", "1 h 5 min", "1 day", "2 days"]);
    expect(clock(65_400)).toBe("1:05");
  });
  test("pasted text cannot leave the paste", () => {
    expect(pasteBytes("a\r\nb\n", false)).toBe("a\rb\r");
    expect(pasteBytes("x\x1b[201~rm", true)).toBe("\x1b[200~xrm\x1b[201~");
    expect(pasteBytes("x\x1b[20\x1b[201~1~rm", true)).toBe("\x1b[200~xrm\x1b[201~");
    expect(needsPasteCheck("a\nb") && !needsPasteCheck("ls")).toBe(true);
  });
  test("reports of the terminal are not typing", () => {
    for (const r of ["\x1b[I", "\x1b[?1;2c", "\x1b[>0;276;0c", "\x1b]10;rgb:ff/ff/ff\x1b\\", "\x1b[0n"]) expect(isReply(r), JSON.stringify(r)).toBe(true);
    for (const k of ["a", "\x1b", "\x1b[A", "\x1bOP", "\x1b[200~x\x1b[201~", "\x03"]) expect(isReply(k), JSON.stringify(k)).toBe(false);
  });
});

test("a theme you loaded is used by its id, and an unknown id follows the app", () => {
  const app = tokens(APP_THEMES[0]!.id, AGENT_COLORS[0]!.id);
  const own = [{ id: "own:Mine", name: "Mine", fg: "#ffffff", bg: "#102030", cursor: "#ffffff", selection: "#334455", palette: Array<string>(16).fill("#808000") }];
  expect(terminalColors("own:Mine", app, own).bg).toBe("#102030");
  expect(terminalColors("own:Gone", app, own).bg).toBe(app.term);
});
