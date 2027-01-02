// One terminal on screen: draws the output of a session and sends back what is typed.

import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { api } from "./api";
import { app, type TerminalHandle } from "./app.svelte";
import { isReply, needsPasteCheck, pasteBytes } from "./text";
import { fontStack, type TerminalColors } from "./theme";

export type Look = { colors: TerminalColors; font: string; size: number; spacing: number; cursor: "block" | "bar" | "underline" };

/** The height a font asks for, as a multiple of its size. xterm multiplies its line height with this. */
function naturalHeight(font: string): number {
  const c = document.createElement("canvas").getContext("2d")!;
  c.font = `100px ${font}`;
  const m = c.measureText("W");
  return (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent) / 100 || 1.2;
}

export class SessionTerminal implements TerminalHandle {
  #term: Terminal;
  #fit = new FitAddon();
  #search = new SearchAddon();
  #webgl: WebglAddon | null = null;
  #colors: TerminalColors;
  #closed = false;
  /** False while old output is drawn again: questions in it were answered long ago. */
  #answering = false;
  #queue: { data: string; typed: boolean }[] = [];
  #sending = false;
  #resizeTimer = 0;

  constructor(private id: number, private box: HTMLElement, look: Look) {
    this.#colors = look.colors;
    const links = {
      activate: (e: MouseEvent, url: string) => {
        if (e.ctrlKey || e.metaKey) void app.do(api.openLink(id, url));
      },
      // Show where a link leads: its text may say something else.
      hover: (_: MouseEvent, url: string) => (box.title = `${url}\nCtrl+click to open`),
      leave: () => box.removeAttribute("title"),
    };
    this.#term = new Terminal({
      allowProposedApi: true,
      allowTransparency: false,
      cursorBlink: true,
      cursorInactiveStyle: "outline",
      macOptionIsMeta: true,
      scrollback: 10_000,
      linkHandler: links,
      ...(app.windows ? { windowsPty: { backend: "conpty", buildNumber: 26100 } as const } : {}),
      ...this.#options(look),
    });
    const t = this.#term;
    t.loadAddon(this.#fit);
    t.loadAddon(this.#search);
    t.loadAddon(new Unicode11Addon());
    t.loadAddon(new WebLinksAddon(links.activate, { hover: links.hover, leave: links.leave }));
    t.unicode.activeVersion = "11";
    // The core answers "where is the cursor" itself, so agents work without a window.
    t.parser.registerCsiHandler({ final: "n" }, (p) => p[0] === 6);
    t.open(box);
    t.onData((data) => {
      const reply = isReply(data);
      if (!reply || this.#answering) this.#send(data, !reply);
    });
    t.onBinary((data) => this.#send(data, true));
    // Every paste goes through the same check, also from the keyboard and the menu.
    box.addEventListener("paste", (e) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      this.#offer(e.clipboardData?.getData("text/plain") ?? "");
    }, { capture: true });
    void this.#read();
  }

  #options(look: Look) {
    const c = look.colors;
    const [black, red, green, yellow, blue, magenta, cyan, white, brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite] = c.palette;
    return {
      theme: {
        foreground: c.fg, background: c.bg, cursor: c.cursor, cursorAccent: c.bg, selectionBackground: c.selection, overviewRulerBorder: "#00000000",
        black, red, green, yellow, blue, magenta, cyan, white, brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite,
        scrollbarSliderBackground: c.fg + "26", scrollbarSliderHoverBackground: c.fg + "40", scrollbarSliderActiveBackground: c.fg + "59",
      },
      fontFamily: fontStack(look.font),
      fontSize: look.size,
      lineHeight: Math.max(1, look.spacing / naturalHeight(fontStack(look.font))),
      overviewRuler: { width: 10 },
      cursorStyle: look.cursor,
    };
  }

  /** Draw output as it comes. The next piece is asked for once the last one is on screen. */
  async #read() {
    try {
      const old = await api.attachTerminal(this.id);
      for (let cursor = 0; !this.#closed; ) {
        const answer = await api.readTerminal(this.id, cursor);
        cursor = Number(new DataView(answer).getBigUint64(0, true));
        const data = new Uint8Array(answer, 8);
        if (data.length && !this.#closed) await new Promise<void>((done) => this.#term.write(data, done));
        this.#answering = cursor >= old;
      }
    } catch {
      // The session is closed; the tab goes away with the next state.
    }
  }

  /** Keys go out one call after the other, so they arrive in the order they were typed. */
  async #send(data: string, typed: boolean) {
    const last = this.#queue.at(-1);
    if (last?.typed === typed) last.data += data;
    else this.#queue.push({ data, typed });
    if (this.#sending) return;
    this.#sending = true;
    for (let next; (next = this.#queue.shift()); ) await api.writeTerminal(this.id, next.data, next.typed).catch(() => {});
    this.#sending = false;
  }

  apply(look: Look) {
    this.#colors = look.colors;
    Object.assign(this.#term.options, this.#options(look));
    this.fit();
  }

  /** Graphics memory is limited, so only the terminal on screen uses it. */
  setVisible(on: boolean) {
    if (!on) {
      this.#webgl?.dispose();
      this.#webgl = null;
      return;
    }
    this.fit();
    if (this.#webgl) return;
    try {
      this.#webgl = new WebglAddon();
      this.#webgl.onContextLoss(() => this.setVisible(false));
      this.#term.loadAddon(this.#webgl);
    } catch {
      this.#webgl = null; // Drawn without the graphics card instead.
    }
  }

  fit() {
    clearTimeout(this.#resizeTimer);
    this.#resizeTimer = window.setTimeout(() => {
      if (this.#closed || !this.box.offsetWidth) return;
      this.#fit.fit();
      void api.resizeTerminal(this.id, this.#term.cols, this.#term.rows).catch(() => {});
    }, 60);
  }

  focus = () => this.#term.focus();

  copy(): boolean {
    const text = this.#term.getSelection();
    if (!text) return false;
    void app.do(api.copyText(text));
    this.#term.clearSelection();
    return true;
  }

  async paste() {
    this.#offer((await app.do(api.readClipboard())) ?? "");
  }

  #offer(text: string) {
    if (!text) return;
    if (app.settings.check_paste && needsPasteCheck(text)) app.dialog = { kind: "paste", id: this.id, text };
    else this.insert(text);
  }

  insert(text: string) {
    void this.#send(pasteBytes(text, this.#term.modes.bracketedPasteMode), true);
    this.#term.scrollToBottom();
    this.focus();
  }

  find(text: string, back = false): boolean {
    const c = this.#colors;
    const decorations = { matchBackground: c.search, activeMatchBackground: c.searchCurrent, matchOverviewRuler: c.search, activeMatchColorOverviewRuler: c.searchCurrent };
    return back ? this.#search.findPrevious(text, { decorations }) : this.#search.findNext(text, { decorations, incremental: false });
  }
  onMatches = (f: (index: number, count: number) => void) => this.#search.onDidChangeResults((r) => f(r.resultIndex, r.resultCount));
  endSearch = () => this.#search.clearDecorations();

  dispose() {
    this.#closed = true;
    clearTimeout(this.#resizeTimer);
    this.#term.dispose();
  }
}
