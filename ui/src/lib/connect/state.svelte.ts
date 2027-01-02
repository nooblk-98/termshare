// What the window knows about connections beyond what the Rust side reports.

import { SvelteSet } from "svelte/reactivity";
import { app } from "../app.svelte";
import type { SessionView } from "../bindings/SessionView";
import { ago } from "../text";

/** Sessions where the user chose to look at the terminal instead of the progress. */
export const terminalShown = new SvelteSet<number>();

/** True while the progress, a question or a failure takes the place of the terminal. */
export function covered(s: SessionView): boolean {
  const c = s.connection;
  if (!c || terminalShown.has(s.id) || c.unclear) return false;
  return c.phase === "connecting" || c.phase === "failed" || (c.phase === "retrying" && !!c.question);
}

/** True while nothing can be typed on the server yet, although ssh runs. */
export const waits = (s: SessionView): boolean => s.alive && !!s.connection && s.connection.phase !== "ready";

/** The word next to the address above the terminal. */
export function status(s: SessionView): { text: string; bad: boolean } {
  const word = (text: string, bad = false) => ({ text, bad });
  switch (s.connection?.phase) {
    case "connecting": return word("Connecting");
    case "failed": return word("Not connected", true);
    case "frozen": return word("No response", true);
    case "lost": return word("Connection lost", true);
    case "retrying": return word("Reconnecting");
    case "ended": return word("Session ended", true);
    case "down": return word("Disconnected", true);
    default: return s.alive ? word(`up ${ago(app.clock - s.started)}`) : word("Disconnected", true);
  }
}
