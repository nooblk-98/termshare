// Moves the parts of the layered figure (figure.svg): pins, hosts board, agent board,
// session rack, screen, cartridges, hosts on the board, board swap.

export type Pose = number[];
export const OPEN: Pose = [0, 0, 0, 0, 0, 0, 0, 0];
export const SHUT: Pose = [1, 1, 1, 1, 1, 1, 1, 0];

export type Lamp = "" | "ok" | "ask" | "bad";

const GAP = 58;
const LAMPS = { ok: "lampOk", ask: "lampAsk", bad: "lampBad" };
const clamp = (x: number) => Math.max(0, Math.min(1, x));

export class Figure {
  aim: Pose;
  /** The agent chip sits in its place. */
  chip = false;
  /** The screen is on. */
  lit = false;
  lamp: Lamp = "";
  /** A part that shakes because something is wrong with it. */
  jolt: "" | "tray" | "C" = "";
  /** One part that moves at an even pace: its number, where from, and for how long. */
  slide: { k: number; from: number; at: number; ms: number } | null = null;

  #pose: Pose;
  #hit = 0;
  #frame = 0;
  #parts: Record<string, Element> = {};

  constructor(svg: Element, from: Pose) {
    this.#pose = [...from];
    this.aim = this.#pose;
    for (const n of svg.querySelectorAll("[data-p]")) this.#parts[n.getAttribute("data-p")!] = n;
  }

  shake() {
    this.#hit = performance.now();
  }

  stop() {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
  }

  /** Go to `aim`. Draws only while something moves. */
  move() {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      this.#pose = [...this.aim];
      this.#draw();
      return;
    }
    if (this.#frame) return;
    let last = performance.now();
    const tick = (now: number) => {
      const passed = Math.min(50, now - last);
      last = now;
      let busy = this.#hit > 0 && now - this.#hit < 520;
      this.#pose = this.#pose.map((x, i) => {
        const slide = this.slide;
        if (slide?.k === i) {
          busy = true;
          return slide.from + (this.aim[i]! - slide.from) * clamp((now - slide.at) / slide.ms);
        }
        const to = this.aim[i]!;
        const next = x + (to - x) * (1 - Math.exp(-passed / (i === 5 || i === 6 ? 240 : 125)));
        if (Math.abs(to - next) <= 0.0015) return to;
        busy = true;
        return next;
      });
      this.#draw(now);
      this.#frame = busy ? requestAnimationFrame(tick) : 0;
    };
    this.#frame = requestAnimationFrame(tick);
  }

  #draw(now = 0) {
    const p = this.#parts;
    const v = this.#pose as [number, number, number, number, number, number, number, number];
    const move = (k: string, x: number, y: number) => p[k]?.setAttribute("transform", `translate(${x.toFixed(1)} ${y.toFixed(1)})`);
    const show = (k: string, o: number) => p[k]?.setAttribute("opacity", o.toFixed(2));
    const b = (1 - v[1]) * GAP;
    const c = b + (1 - v[2]) * GAP;
    const d = c + (1 - v[3]) * GAP;
    const e = d + (1 - v[4]) * GAP;
    const since = now - this.#hit;
    const shake = this.#hit && now && since < 520 ? Math.sin(since / 26) * 4 * (1 - since / 520) : 0;
    move("all", 0, -(4 * GAP - e) / 2);
    move("tray", this.jolt === "tray" ? shake : 0, 0);
    move("pins", 0, (1 - v[0]) * 16);
    show("pins", clamp(v[0] * 1.6));
    move("B", 0, -b);
    for (let i = 0; i < 9; i++) {
      const t = clamp(v[6] * 9.02 - i);
      move(`h${i}`, 0, -((1 - t) ** 2) * 24);
      show(`h${i}`, clamp(t * 2));
    }
    const s = v[7] < 0.5 ? v[7] * 2 : 2 - v[7] * 2;
    const x = s * s * (3 - 2 * s) * 150;
    move("C", x * 0.866 + (this.jolt === "C" ? shake : 0), x * 0.5 - c);
    show("C", 1 - clamp(s * 1.5 - 0.5));
    move("D", 0, -d);
    for (let i = 0; i < 5; i++) {
      const t = clamp(v[5] * 5.02 - i);
      const z = (1 - t) ** 2 * 84;
      move(`k${i}`, z * 0.866, z * 0.5);
      show(`k${i}`, clamp(t * 2.5));
    }
    move("E", 0, -e);
    show("guide", clamp(e / 60) * 0.9);
    const guide = (X: number, Y: number) => `M${((X - Y) * 0.866).toFixed(1)} ${((X + Y) * 0.5 - 20).toFixed(1)}V${((X + Y) * 0.5 - 92 - e).toFixed(1)}`;
    p.guide?.setAttribute("d", guide(4, 196) + guide(196, 4) + guide(195, 195));
    show("chip", this.chip ? 1 : 0);
    show("chipBad", this.lamp === "bad" && this.jolt === "C" ? 1 : 0);
    show("prompt", this.lit ? 1 : 0.16);
    for (const [lamp, part] of Object.entries(LAMPS)) show(part, this.lamp === lamp ? 1 : 0);
  }
}
