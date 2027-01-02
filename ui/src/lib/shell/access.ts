// Words and choices of the agent sidebar.

import type { Agent } from "../bindings/Agent";

export type Status = { title: string; sub: string; dot: "private" | "waiting" | "here" | "paused" };

export function status(shared: boolean, agents: Pick<Agent, "name" | "paused">[], allPaused: boolean): Status {
  if (!shared) return { title: "This session is private", sub: "Agents can’t see it or run anything here.", dot: "private" };
  if (!agents.length) return { title: "Waiting for an agent", sub: "Give it the invite. You’ll see it here when it joins.", dot: "waiting" };
  const who = agents.length === 1 ? agents[0]!.name : `${agents.length} agents`;
  const verb = agents.length === 1 ? "is" : "are";
  if (allPaused || agents.every((a) => a.paused)) {
    return { title: `${who} ${verb} paused`, sub: "Nothing runs here until you resume.", dot: "paused" };
  }
  return { title: `${who} ${verb} here`, sub: "Agents see this terminal and follow the access below.", dot: "here" };
}

/** The times offered, plus the host's own when it is none of them. `null`: until the user ends it. */
export function times(usual: number | null): [number | null, string][] {
  const list: [number | null, string][] = [[30, "30 min"], [60, "1 hour"], [null, "No limit"]];
  if (usual !== null && !list.some(([m]) => m === usual)) {
    list.splice(0, 0, [usual, usual >= 60 && usual % 60 === 0 ? `${usual / 60} hours` : `${usual} min`]);
  }
  return list;
}
