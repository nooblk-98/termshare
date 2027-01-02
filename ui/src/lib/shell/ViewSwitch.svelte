<script lang="ts">
  import type { SessionView } from "../bindings/SessionView";
  import Segmented from "../ui/Segmented.svelte";
  import { setView, viewOf } from "./views.svelte";

  let { s }: { s: SessionView } = $props();
</script>

<Segmented label="View" value={viewOf(s)} options={[["terminal", "Terminal"], ["agent", "Agent"]]} change={(v) => setView(s, v)} />
