// Anything that shows or sends a password passes the check chosen in Settings. Rust runs
// it. The page only asks for what has to be typed.

import { app } from "../app.svelte";
import { vault } from "./api";

export interface Check {
  title: string;
  action: string;
  /** What has to be typed: "Master password" or "PIN". */
  word: string;
  run: (proof: string | null) => Promise<unknown>;
}

/**
 * Run `run` at once when there is nothing to type: no check, or a passkey, which Windows
 * asks for itself. Otherwise return what `CheckDialog` needs to ask.
 */
export async function checked(title: string, action: string, run: Check["run"], always = false): Promise<Check | null> {
  const now = await app.do(vault.protection());
  const method = now?.method;
  // Nothing to type right after the check passed or the vault was unlocked.
  if ((always || !now?.recent) && (method === "password" || method === "pin")) return { title, action, word: method === "pin" ? "PIN" : "Master password", run };
  await app.do(run(null));
  return null;
}
