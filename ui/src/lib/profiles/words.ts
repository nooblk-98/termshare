import type { Verdict } from "../bindings/Verdict";

/** The names of agents a rule can be for, as the Rust side knows them. */
export const AGENTS = ["Claude Code", "Codex", "OpenCode", "Other agents"];

/** Strictest first, as the design lists them. */
export const VERDICTS: readonly (readonly [Verdict, string])[] = [["deny", "Not allowed"], ["prompt", "Prompt"], ["allow", "Allow"]];

export const INK: Record<Verdict, string> = { deny: "var(--no)", prompt: "var(--ask)", allow: "var(--ok)" };
