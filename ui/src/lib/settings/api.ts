// Calls of the settings screens into the Rust side.

import { invoke } from "@tauri-apps/api/core";
import type { AgentKind } from "../bindings/AgentKind";
import type { AgentSetup } from "../bindings/AgentSetup";

export const settingsApi = {
  agentSetup: (kind: AgentKind) => invoke<AgentSetup>("agent_setup", { kind }),
  copyAgentSetup: (kind: AgentKind) => invoke("copy_agent_setup", { kind }),
  copyToken: () => invoke("copy_token"),
  replaceToken: () => invoke("replace_token"),
  disconnectAgent: (sid: string) => invoke("disconnect_agent", { sid }),
  testAgentServer: () => invoke("test_agent_server"),
  importTheme: (text: string, file: string) => invoke<string>("import_theme", { text, file }),
  removeTheme: (id: string) => invoke("remove_theme", { id }),
  resetAppearance: () => invoke("reset_appearance"),
  copyRemoteToken: (bearer = false) => invoke("copy_remote_token", { bearer }),
  newRemoteToken: () => invoke("new_remote_token"),
  remoteInstall: () => invoke("remote_install"),
  cloudflareSetup: (hostname: string) => invoke("remote_cloudflare_setup", { hostname }),
  cloudflareCancel: () => invoke("remote_cloudflare_cancel"),
  remoteStart: () => invoke("remote_start"),
  remoteStop: () => invoke("remote_stop"),
  remoteLog: () => invoke<string[]>("remote_log"),
  tunnelTokenSaved: () => invoke<boolean>("tunnel_token_saved"),
  saveTunnelToken: (token: string) => invoke("save_tunnel_token", { token }),
};
