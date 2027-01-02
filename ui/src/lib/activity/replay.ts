// Plays a recording (asciicast v2) into a terminal that is never shown, and reads back
// the lines around its cursor as plain text.

import { Terminal } from "@xterm/xterm";

type Event = [at: number, kind: string, data: string];

export class Replay {
  #term: Terminal;
  #events: Event[] = [];
  /** Events drawn so far. */
  #done = 0;
  /** Length in seconds. */
  readonly length: number;

  constructor(text: string) {
    const [head = "{}", ...lines] = text.split("\n");
    const { width = 80, height = 24 } = JSON.parse(head) as { width?: number; height?: number };
    const size = (n: number) => Math.min(1000, Math.max(2, Math.floor(n) || 80));
    this.#term = new Terminal({ cols: size(width), rows: size(height), scrollback: 200, allowProposedApi: true });
    for (const line of lines) {
      try {
        const e = JSON.parse(line) as Event;
        if (e[1] === "o" && typeof e[2] === "string") this.#events.push(e);
      } catch {
        // A line cut off when the recording stopped.
      }
    }
    this.length = this.#events.at(-1)?.[0] ?? 0;
  }

  /** The time of the next output after `at`. */
  next(at: number): number | undefined {
    return this.#events.find((e) => e[0] > at)?.[0];
  }

  /** The screen as it was `at` seconds in. */
  async show(at: number, lines: number): Promise<string[]> {
    if (this.#done && this.#events[this.#done - 1]![0] > at) {
      this.#term.reset();
      this.#done = 0;
    }
    let data = "";
    for (let e; (e = this.#events[this.#done]) && e[0] <= at; this.#done++) data += e[2];
    await new Promise<void>((done) => this.#term.write(data, done));
    const buffer = this.#term.buffer.active;
    const end = buffer.baseY + buffer.cursorY;
    const out: string[] = [];
    for (let i = Math.max(0, end - lines + 1); i <= end; i++) out.push(buffer.getLine(i)?.translateToString(true) ?? "");
    return out;
  }

  dispose() {
    this.#term.dispose();
  }
}
