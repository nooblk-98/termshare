// Saved passwords and the vault. Passwords only go to the Rust side, never back.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { SavedSecret } from "../bindings/SavedSecret";
import type { SecretPlace } from "../bindings/SecretPlace";
import type { SyncReport } from "../bindings/SyncReport";
import type { VaultState } from "../bindings/VaultState";

export const vault = {
  state: () => invoke<VaultState>("vault_state"),
  saved: () => invoke<SavedSecret[]>("saved_secrets"),
  /** Runs after every change to the vault or a saved password. Returns how to stop. */
  onChange: (run: (state: VaultState) => void) => {
    const stop = listen<VaultState>("vault", (e) => run(e.payload));
    return () => void stop.then((f) => f());
  },

  create: (password: string) => invoke("create_vault", { password }),
  unlock: (password: string) => invoke("unlock_vault", { password }),
  lock: () => invoke("lock_vault"),
  changePassword: (current: string, next: string) => invoke("change_vault_password", { current, new: next }),
  startOver: () => invoke<string>("start_vault_over"),
  setLockTime: (minutes: number | null) => invoke("set_lock_time", { minutes }),

  forget: (credential: number) => invoke("forget_secret", { credential }),
  move: (credential: number, place: SecretPlace) => invoke("move_secret", { credential, place }),
  keepNew: (place: SecretPlace) => invoke("set_keep_new", { place }),

  syncConnect: (password: string) => invoke("sync_connect", { password }),
  syncStop: () => invoke("sync_stop"),
  sync: () => invoke<SyncReport>("sync_vault"),
};
