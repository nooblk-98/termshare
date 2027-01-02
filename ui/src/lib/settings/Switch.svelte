<script lang="ts">
  // One setting that is on or off, with what it does underneath.
  import Toggle from "../ui/Toggle.svelte";

  let { title, text, on, change }: { title: string; text: string; on: boolean; change: (on: boolean) => void } = $props();
</script>

<div>
  <span><b>{title}</b><span class="mut">{text}</span></span>
  <Toggle label={title} {on} {change} />
</div>

<style>
  div { display: flex; align-items: center; gap: 24px; padding: 16px 0; border-bottom: 1px solid var(--line); }
  div > span { flex: 1; min-width: 0; display: flex; flex-direction: column; text-wrap: pretty; }
  b { font-weight: 500; }
</style>
