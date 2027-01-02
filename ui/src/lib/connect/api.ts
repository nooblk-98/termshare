// Calls into the Rust side about connections.

import { invoke } from "@tauri-apps/api/core";

export const connect = {
  answer: (id: number, question: number, answer: string, once = false, save = false) => invoke("answer_question", { id, question, answer, once, save }),
  replaceKey: (id: number, name: string) => invoke("replace_key", { id, name }),
  allowWeak: (id: number) => invoke("allow_weak", { id }),
  retrySaved: (id: number) => invoke("retry_saved", { id }),
  stopRetrying: (id: number) => invoke("stop_retrying", { id }),
  saveOffered: (id: number) => invoke("save_offered", { id }),
  dismissOffer: (id: number) => invoke("dismiss_offer", { id }),
};
