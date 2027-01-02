<script lang="ts">
  // The last lines of an open session, on its card.
  import { hostsApi } from "./api";

  let { id }: { id: number } = $props();
  let text = $state("");

  $effect(() => {
    const session = id;
    let gone = false;
    const read = async () => {
      if (document.hidden) return;
      const now = await hostsApi.sessionPeek(session).catch(() => "");
      if (!gone) text = now;
    };
    void read();
    const timer = setInterval(read, 2000);
    return () => ((gone = true), clearInterval(timer));
  });
</script>

<span class="mono" aria-hidden="true">{text}</span>

<style>
  span { display: block; height: 96px; padding: 12px 14px; overflow: hidden; border-bottom: 1px solid var(--line); background: var(--term); color: var(--out); font-size: 11px; line-height: 1.6; white-space: pre; }
</style>
