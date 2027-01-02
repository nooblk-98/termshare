<script lang="ts">
  import { ICONS, type IconName } from "../icons";
  let { name, size }: { name: IconName; size?: number } = $props();
  const [view, stroke, path] = $derived(ICONS[name]);
</script>

<svg aria-hidden="true" width={size ?? view} height={size ?? view} viewBox="0 0 {view} {view}" fill="none" stroke="currentColor" stroke-width={stroke} stroke-linecap="round" stroke-linejoin="round"><path d={path} /></svg>

<style>
  svg { display: block; flex: none; }
</style>
