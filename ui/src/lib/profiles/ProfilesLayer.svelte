<script lang="ts">
  // The share dialog, over any screen.
  import { app } from "../app.svelte";
  import ShareDialog from "./ShareDialog.svelte";

  let sharing = $state<number | null>(null);
  app.openShare = (id) => (sharing = id);
  const s = $derived(app.live?.sessions.find((x) => x.id === sharing));
</script>

{#if s}{#key s.id}<ShareDialog {s} close={() => ((sharing = null), app.focusTerminal())} />{/key}{/if}
