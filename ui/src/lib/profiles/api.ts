// Calls for permission profiles and sharing.

import { invoke } from "@tauri-apps/api/core";
import type { Hint } from "../bindings/Hint";
import type { Judgement } from "../bindings/Judgement";
import type { Profile } from "../bindings/Profile";

export const profilesApi = {
  create: (name: string) => invoke<string>("profile_new", { name }),
  duplicate: (name: string) => invoke<string>("profile_duplicate", { name }),
  rename: (name: string, to: string) => invoke<string>("profile_rename", { name, to }),
  remove: (name: string) => invoke("profile_delete", { name }),
  save: (profile: Profile) => invoke("profile_save", { profile }),
  try: (name: string, command: string, agent: string) => invoke<Judgement>("profile_try", { name, command, agent }),
  hints: (name: string) => invoke<Hint[]>("profile_hints", { name }),
  export: (name: string | null, csv: boolean) => invoke<string>("profile_export", { name, csv }),
  exportFile: (name: string | null, csv: boolean) => invoke<string>("profile_export_file", { name, csv }),
  import: (text: string) => invoke<string[]>("profile_import", { text }),
  share: (id: number, profile: string, minutes: number | null, earlier: boolean) => invoke("share_session", { id, profile, minutes, earlier }),
};
