// Calls of the launch area into the Rust side.

import { invoke } from "@tauri-apps/api/core";
import type { LaunchView } from "../bindings/LaunchView";
import type { UpdateView } from "../bindings/UpdateView";

export const launchApi = {
  state: () => invoke<LaunchView>("launch_state"),
  replaceSettings: (useCopy: boolean) => invoke("replace_settings", { useCopy }),
  reopenSessions: (yes: boolean) => invoke("reopen_sessions", { yes }),
  suggestPort: () => invoke<number | null>("suggest_port"),
  usePort: (port: number) => invoke("use_port", { port }),

  closeQuestionShown: (n: number) => invoke("close_question_shown", { n }),
  closeAnyway: () => invoke("close_anyway"),
  keepRunning: () => invoke("keep_running"),

  updateState: () => invoke<UpdateView>("update_state"),
  checkUpdate: () => invoke("check_update"),
  installUpdate: () => invoke("install_update"),

  platform: () => invoke<string>("platform"),
  diagnostics: () => invoke<string>("diagnostics"),
  openProject: (version: string | null = null) => invoke("open_project", { version }),
  openCrashLog: () => invoke("open_crash_log"),
  openDataFolder: () => invoke("open_data_folder"),

  testNotification: () => invoke("test_notification"),
};
