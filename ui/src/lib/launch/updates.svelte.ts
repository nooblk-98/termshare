// The state of updates, shared by the About page and the scene over the window.

import { listen } from "@tauri-apps/api/event";
import type { UpdateView } from "../bindings/UpdateView";
import { app } from "../app.svelte";
import { launchApi } from "./api";

class Updates {
  view = $state.raw<UpdateView>({ step: "idle", version: "", error: "", done: 0, size: 0, checked: null });
  /** The user asked to install and wants to watch. */
  watching = $state(false);

  async start() {
    await listen<UpdateView>("update", (e) => (this.view = e.payload));
    this.view = await launchApi.updateState();
  }

  install() {
    this.watching = true;
    void app.do(launchApi.installUpdate());
  }
}

export const updates = new Updates();
