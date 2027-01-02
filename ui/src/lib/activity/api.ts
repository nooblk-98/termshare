// Calls of the activity screen and the recording settings into the Rust side.

import { invoke } from "@tauri-apps/api/core";
import type { LogFilter } from "../bindings/LogFilter";
import type { LogPage } from "../bindings/LogPage";
import type { Recording } from "../bindings/Recording";

export const activityApi = {
  activity: (filter: LogFilter, before: number | null, limit: number) => invoke<LogPage>("activity", { filter, before, limit }),
  exportRunbook: (filter: LogFilter) => invoke<string>("export_runbook", { filter }),
  listRecordings: () => invoke<Recording[]>("list_recordings"),
  readRecording: (file: string) => invoke<ArrayBuffer>("read_recording", { file }),
  recordingsFolder: () => invoke<string>("recordings_folder"),
  openRecordings: () => invoke("open_recordings"),
  oldRecordings: (days: number) => invoke<number>("old_recordings", { days }),
  keepRecordings: (days: number | null) => invoke("keep_recordings", { days }),
};
