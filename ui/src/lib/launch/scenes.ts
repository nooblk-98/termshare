// The scenes of opening and closing: what happens in which order, and what is asked.

import { SHUT, type Pose } from "./figure";

export type Step = {
  name: string;
  ms: number;
  to: Pose;
  /** Puts the agent chip in or takes it out when the step is done. */
  chip?: boolean;
  /** This part moves at an even pace during the step. */
  even?: number;
  /** Progress in words, from 0 to 1. */
  tally?: (part: number) => string;
};

/** How to go on after a question: as planned, with nothing to bring back, or without the step that failed. */
export type Resume = "go" | "fresh" | "skip";

export type Act = { label: string; run: () => Resume | void | Promise<Resume | void> };

export type Scene = {
  title: string;
  steps: Step[];
  done: string;
  from?: Pose;
  chip?: boolean;
  lit?: boolean;
  /** The steps are left out once done. */
  brief?: boolean;
  /** The step that stops to ask. Without steps before it: asked at once. */
  stop?: number;
  kind?: "ask" | "bad";
  /** Where the parts settle while it asks. */
  rest?: Pose;
  jolt?: "tray" | "C";
  said?: string;
  text?: string;
  acts?: Act[];
  /** Technical details, folded away. */
  details?: string;
  end?: Pose;
  /** Everything is dark at the end. */
  off?: boolean;
};

const of = (n: number) => (part: number) => (n ? `${Math.round(n * part)} of ${n}` : "");

export const startSteps = (hosts: number, sessions: number): Step[] => [
  { name: "Read your settings", ms: 460, to: [1, 0, 0, 0, 0, 0, 0, 0] },
  { name: "Load your hosts", ms: 900, to: [1, 1, 0, 0, 0, 0, 1, 0], tally: of(hosts) },
  { name: "Start the agent server", ms: 620, to: [1, 1, 1, 0, 0, 0, 1, 0], chip: true },
  { name: "Reopen your sessions", ms: 1150, to: [1, 1, 1, 1, 0, 1, 1, 0], tally: of(sessions) },
];

export const starting = (hosts: number, sessions: number): Scene => ({ title: "Starting TermShare", steps: startSteps(hosts, sessions), done: "Ready" });

export const welcome = (acts: Act[]): Scene => ({
  title: "Setting up TermShare",
  steps: [
    { name: "Create your settings", ms: 560, to: [1, 0, 0, 0, 0, 0, 0, 0] },
    { name: "Prepare a place for hosts", ms: 620, to: [1, 1, 0, 0, 0, 0, 0, 0] },
    { name: "Start the agent server", ms: 700, to: [1, 1, 1, 0, 0, 0, 0, 0], chip: true },
  ],
  end: [1, 1, 1, 1, 1, 0, 0, 0],
  done: "Welcome to TermShare",
  brief: true,
  text: "Add the first server you want to reach, or start with a terminal on this PC.",
  acts,
});

export const crashed = (hosts: number, sessions: number, log: string, acts: Act[]): Scene => ({
  ...starting(hosts, sessions),
  stop: 3,
  kind: "ask",
  rest: [1, 1, 1, 0.45, 0, 0.3, 1, 0],
  said: "Pick up where you left off?",
  text: `TermShare closed unexpectedly with ${sessions === 1 ? "a session" : `${sessions} sessions`} open. Reopening connects ${sessions === 1 ? "it" : "them"} again, but commands that were running won’t restart.`,
  acts,
  details: `Crash log: ${log}`,
});

export const damaged = (hosts: number, sessions: number, text: string, details: string, acts: Act[]): Scene => ({
  ...starting(hosts, sessions),
  stop: 0,
  kind: "bad",
  rest: [0.35, 0, 0, 0, 0, 0, 0, 0],
  jolt: "tray",
  said: "Your settings can’t be read",
  text,
  acts,
  details,
});

export const portTaken = (hosts: number, sessions: number, port: number, details: string, acts: Act[]): Scene => ({
  ...starting(hosts, sessions),
  stop: 2,
  kind: "bad",
  rest: [1, 1, 0.5, 0, 0, 0, 1, 0],
  jolt: "C",
  said: "Agents can’t connect yet",
  text: `Another program is using port ${port}. Your terminals work either way. If you change the port, agents need the new address.`,
  acts,
  details,
});

export const updating = (version: string, megabytes: number, acts: Act[]): Scene => ({
  title: `Updating to ${version}`,
  from: SHUT,
  chip: true,
  lit: true,
  steps: [
    { name: "Download", ms: 0, to: SHUT, tally: (part) => `${(megabytes * part).toFixed(1)} of ${megabytes.toFixed(1)} MB` },
    { name: "Check it’s genuine", ms: 0, to: [1, 1, 0.55, 0.1, 1, 1, 1, 0] },
    { name: "Swap in the new version", ms: 2500, to: [1, 1, 0.55, 0.1, 1, 1, 1, 1], even: 7 },
  ],
  end: [1, 1, 1, 1, 1, 1, 1, 1],
  done: `Updated to ${version}`,
  text: "Your sessions stayed open. The new version starts the next time you open TermShare.",
  acts,
});

// The whole closing scene takes as long as the Rust side waits for it.
const closingSteps = (sessions: number): Step[] => [
  { name: "Disconnect agents", ms: 250, to: [1, 1, 1, 1, 0.1, 1, 1, 0], chip: false },
  { name: "Close your sessions", ms: 450, to: [1, 1, 1, 1, 0, 0, 1, 0], tally: of(sessions) },
  { name: "Remember your layout", ms: 150, to: [1, 1, 1, 1, 0.8, 0, 1, 0] },
];

export const closing = (sessions: number): Scene => ({
  title: "Closing TermShare",
  from: SHUT,
  chip: true,
  lit: true,
  steps: closingSteps(sessions),
  end: [1, 1, 1, 1, 1, 0, 1, 0],
  off: true,
  done: "Closed",
});

export const askClose = (said: string, text: string, acts: Act[]): Scene => ({
  title: "Close TermShare?",
  from: SHUT,
  chip: true,
  lit: true,
  steps: [],
  stop: 0,
  kind: "ask",
  rest: [1, 1, 1, 1, 0.45, 1, 1, 0],
  said,
  text,
  acts,
  done: "",
});

