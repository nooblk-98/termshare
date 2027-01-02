<script lang="ts">
  import { app } from "../app.svelte";
  import Switch from "./Switch.svelte";

  const s = $derived(app.settings);
</script>

<h1>Startup and sessions</h1>
<section>
  <h2>Window</h2>
  <Switch title="Keep running when closed" text="Closing the window leaves TermShare in the notification area, so agents stay connected." on={s.close_to_tray} change={(v) => app.set({ close_to_tray: v })} />
</section>
<section>
  <h2>Sessions</h2>
  <Switch title="Reopen my sessions" text="Brings back your tabs when TermShare starts. Each one gets the permission profile its host has then." on={s.restore_sessions} change={(v) => app.set({ restore_sessions: v })} />
  <Switch title="Reconnect dropped sessions" text="Tries up to three times, then asks you." on={s.auto_reconnect} change={(v) => app.set({ auto_reconnect: v })} />
  <Switch title="Check before pasting several lines" text="Shows you the text first, because each line can run as a command." on={s.check_paste} change={(v) => app.set({ check_paste: v })} />
</section>
