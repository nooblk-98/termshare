// Calls into the Rust side.

import { invoke } from "@tauri-apps/api/core";
import type { Answer } from "./bindings/Answer";
import type { Boot } from "./bindings/Boot";
import type { LocalShell } from "./bindings/LocalShell";
import type { Settings } from "./bindings/Settings";
import type { Turn } from "./bindings/Turn";

export const api = {
  boot: () => invoke<Boot>("boot"),
  pageReady: () => invoke("page_ready"),

  attachTerminal: (id: number) => invoke<number>("attach_terminal", { id }),
  readTerminal: (id: number, cursor: number) => invoke<ArrayBuffer>("read_terminal", { id, cursor }),
  writeTerminal: (id: number, data: string, typed: boolean) => invoke("write_terminal", { id, data, typed }),
  resizeTerminal: (id: number, cols: number, rows: number) => invoke("resize_terminal", { id, cols, rows }),

  openShell: (shell: string | null = null) => invoke<number>("open_shell", { shell }),
  listShells: () => invoke<LocalShell[]>("list_shells"),
  openAddress: (address: string) => invoke<number>("open_address", { address }),
  openHost: (host: number, credential: number | null = null) => invoke<number>("open_host", { host, credential }),
  closeSession: (id: number) => invoke("close_session", { id }),
  renameSession: (id: number, name: string) => invoke("rename_session", { id, name }),
  reconnect: (id: number) => invoke("reconnect", { id }),

  setProfile: (id: number, profile: string) => invoke("set_profile", { id, profile }),
  setAccess: (id: number, minutes: number | null) => invoke("set_access", { id, minutes }),
  answer: (id: number, answer: Answer) => invoke("answer", { id, answer }),
  setPaused: (paused: boolean) => invoke("set_paused", { paused }),
  pauseAgent: (sid: string, paused: boolean) => invoke("pause_agent", { sid, paused }),
  disconnectAgent: (sid: string) => invoke("disconnect_agent", { sid }),
  stopAgent: (id: number) => invoke<boolean>("stop_agent", { id }),
  sessionLog: (id: number) => invoke<Turn[]>("session_log", { id }),

  patchSettings: (patch: Partial<Settings>) => invoke("patch_settings", { patch }),
  copyText: (text: string) => invoke("copy_text", { text }),
  readClipboard: () => invoke<string>("read_clipboard"),
  openLink: (id: number, url: string) => invoke("open_link", { id, url }),
};
