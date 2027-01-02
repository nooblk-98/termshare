<script lang="ts">
  let { on, label, change, disabled = false }: { on: boolean; label: string; change: (on: boolean) => void; disabled?: boolean } = $props();
</script>

<button role="switch" aria-checked={on} aria-label={label} {disabled} onclick={() => change(!on)}><span></span></button>

<style>
  button { width: 36px; height: 20px; flex: none; padding: 2px; border-radius: 10px; background: var(--line); transition: background 120ms; }
  button[aria-checked="true"] { background: var(--agent); }
  span { display: block; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: transform 140ms var(--ease); }
  button[aria-checked="true"] span { transform: translateX(16px); }
</style>
