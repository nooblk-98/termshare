// What each session's part of the workspace shows: Terminal or Agent view, and the split.

import { api } from "../api";
import { app } from "../app.svelte";
import type { SessionView } from "../bindings/SessionView";

export type View = "terminal" | "agent";

/** The most sessions side by side. */
export const MOST = 4;

export const views = $state({
  /** The user's own choice, kept while an agent is in the session. */
  picked: {} as Record<number, View | undefined>,
  /** Widths of the parts of a split, as shares of 1. */
  weights: {} as Record<number, number | undefined>,
});

export function viewOf(s: SessionView): View {
  const agents = app.agentsIn(s);
  // Searching is done in the terminal.
  if (!agents.length || (app.searching && app.selected === s.id)) return "terminal";
  const picked = views.picked[s.id];
  if (picked) return picked;
  const when = app.settings.agent_view;
  if (when === "manual") return "terminal";
  if (app.agentState(s) === "needs you") return "agent";
  const busy = !app.live.paused && (!!s.running || s.typing || agents.some((a) => !a.idle && !a.paused));
  return when === "when-working" && busy ? "agent" : "terminal";
}

export function setView(s: SessionView, view: View) {
  views.picked[s.id] = view;
  app.searching = false;
  app.terminals.get(s.id)?.focus();
}

/** The user typed here: show the terminal, and do not switch away from it again. */
app.onTyped = (id) => {
  const s = app.live.sessions.find((x) => x.id === id);
  if (s && views.picked[id] !== "terminal" && app.agentsIn(s).length) views.picked[id] = "terminal";
};

function beside(ids: number[]) {
  app.split = ids;
  views.weights = {};
  // Two terminals and the panel do not fit a small window.
  if (ids.length && app.width < 1200 && app.panelShown) app.togglePanel(false);
}

/** Put the next session beside this one, or go back to one. */
export async function toggleSplit() {
  const first = app.selected;
  if (first === null) return;
  if (app.split.includes(first)) return beside([]);
  let second = app.order[(app.order.indexOf(first) + 1) % app.order.length];
  if (second === first) second = await app.do(api.openShell());
  if (second === undefined) return;
  beside([first, second]);
  app.show(first);
}

export function addToSplit(id: number) {
  beside([...app.split, id]);
  app.show(id);
}

export function leaveSplit(id: number) {
  const rest = app.split.filter((x) => x !== id);
  if (app.selected === id) app.selected = rest[0] ?? id;
  beside(rest.length > 1 ? rest : []);
}
