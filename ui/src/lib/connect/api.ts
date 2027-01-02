// Calls into the Rust side about connections.

import { invoke } from "@tauri-apps/api/core";

export const connect = {
  answer: (id: number, question: number, answer: string, once = false) => invoke("answer_question", { id, question, answer, once }),
  replaceKey: (id: number, name: string) => invoke("replace_key", { id, name }),
  allowWeak: (id: number) => invoke("allow_weak", { id }),
  retrySaved: (id: number) => invoke("retry_saved", { id }),
  stopRetrying: (id: number) => invoke("stop_retrying", { id }),
  /** Built by the vault area. Refused until it exists. */
  saveSecret: (credential: number, secret: string) => invoke("save_secret", { credential, secret }),
};
