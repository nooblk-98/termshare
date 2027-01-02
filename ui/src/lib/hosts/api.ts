// Changes to saved hosts, folders and credentials.

import { invoke } from "@tauri-apps/api/core";
import type { Credential } from "../bindings/Credential";
import type { Folder } from "../bindings/Folder";
import type { Found } from "../bindings/Found";
import type { Host } from "../bindings/Host";
import type { KeyInfo } from "../bindings/KeyInfo";
import type { KeyKind } from "../bindings/KeyKind";
import type { KeyPair } from "../bindings/KeyPair";
import type { SecretPlace } from "../bindings/SecretPlace";
import type { Pasted } from "../bindings/Pasted";

export type SecretState = "saved" | "none" | "locked" | "unavailable";

/** Saving something with id 0 adds it. The answer is its id. */
export const hostsApi = {
  saveHost: (host: Host, key = "") => invoke<number>("save_host", { host, key }),
  deleteHost: (id: number) => invoke("delete_host", { id }),
  saveFolder: (folder: Folder) => invoke<number>("save_folder", { folder }),
  deleteFolder: (id: number, contents: boolean) => invoke("delete_folder", { id, contents }),
  saveCredential: (credential: Credential) => invoke<number>("save_credential", { credential }),
  deleteCredential: (id: number) => invoke("delete_credential", { id }),
  readPaste: (text: string) => invoke<Pasted | null>("read_paste", { text }),
  keyFiles: () => invoke<string[]>("key_files"),
  pickKeyFile: () => invoke<string | null>("pick_key_file"),
  saveKeyFile: (name: string, text: string) => invoke<string>("save_key_file", { name, text }),
  inspectKey: (path: string | null, text: string | null) => invoke<KeyInfo>("inspect_key", { path, text }),
  generateKey: (name: string, user: string, kind: KeyKind, place: SecretPlace, passphrase: string | null, global: boolean) => invoke<number>("generate_key", { name, user, kind, place, passphrase, global }),
  generatePair: (kind: KeyKind, comment: string, passphrase: string | null) => invoke<KeyPair>("generate_pair", { kind, comment, passphrase }),
  putKey: (credential: number, host: number) => invoke("put_key", { credential, host }),
  sshConfigHosts: () => invoke<Found[]>("ssh_config_hosts"),
  importSshHosts: (names: string[], folder: number | null) => invoke<number>("import_ssh_hosts", { names, folder }),
  sessionPeek: (id: number) => invoke<string>("session_peek", { id }),

  saveSecret: (credential: number, secret: string) => invoke("save_secret", { credential, secret }),
  forgetSecret: (credential: number) => invoke("forget_secret", { credential }),
  secretState: (credential: number) => invoke<SecretState>("secret_state", { credential }),
};
