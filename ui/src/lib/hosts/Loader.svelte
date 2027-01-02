<script lang="ts">
  // Three layers that settle on each other, for waits over half a second.
  let { size = 44 }: { size?: number } = $props();
  const shade = (k: number) => `color-mix(in srgb, var(--fg) ${k}%, var(--bg))`;
  const layers = [[16, 48, 34, 20], [8, 58, 34, 20], [0, 100, 68, 44]] as const;
</script>

<svg aria-hidden="true" width={size} height={size} viewBox="0 0 48 48">
  {#each layers as [y, top, left, right] (y)}
    <g transform="translate(0 {y})"><g><path d="M24 6L44 16L24 26L4 16z" fill={shade(top)} /><path d="M4 16L24 26v4L4 20z" fill={shade(left)} /><path d="M44 16L24 26v4L44 20z" fill={shade(right)} /></g></g>
  {/each}
</svg>

<style>
  svg { flex: none; overflow: visible; animation: show 1ms 500ms backwards; }
  g g { animation: drop 1500ms cubic-bezier(0.3, 0, 0.2, 1) infinite; }
  svg > g:first-child > g { animation: none; }
  svg > g:nth-child(2) > g { animation-delay: 140ms; }
  svg > g:nth-child(3) > g { animation-delay: 280ms; }
  @keyframes show { from { visibility: hidden; } }
  @keyframes drop { 0%, 12% { transform: translateY(-9px); opacity: 0; } 32%, 78% { transform: none; opacity: 1; } 94%, 100% { transform: none; opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { g g { animation: none; } }
</style>
