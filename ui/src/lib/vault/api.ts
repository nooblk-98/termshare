// Saved passwords and the vault. A password comes back from the Rust side in one way only,
// `reveal`, which runs the check the user chose.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Method } from "../bindings/Method";
import type { Protection } from "../bindings/Protection";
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
  move: (credential: number, place: SecretPlace, proof: string | null) => invoke("move_secret", { credential, place, proof }),
  keepNew: (place: SecretPlace) => invoke("set_keep_new", { place }),

  protection: () => invoke<Protection>("protection"),
  /** `proof` passes the check that is on now. */
  protect: (method: Method, next: string | null, proof: string | null) => invoke("set_protection", { method, new: next, proof }),
  protectionOffAsAdmin: () => invoke("protection_off_as_admin"),
  reveal: (credential: number, proof: string | null) => invoke<string>("reveal_secret", { credential, proof }),
  copy: (credential: number, proof: string | null) => invoke("copy_saved_secret", { credential, proof }),

  revealKey: (credential: number, proof: string | null) => invoke<string>("reveal_private_key", { credential, proof }),
  copyKey: (credential: number, proof: string | null) => invoke("copy_private_key", { credential, proof }),

  unlockHello: () => invoke("unlock_vault_hello"),
  enableHello: () => invoke("enable_hello_unlock"),
  disableHello: () => invoke("disable_hello_unlock"),

  syncConnect: (password: string, remember: boolean, proof: string | null) => invoke("sync_connect", { password, remember, proof }),
  syncStop: () => invoke("sync_stop"),
  sync: () => invoke<SyncReport>("sync_vault"),
};
