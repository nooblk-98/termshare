<script lang="ts">
  // Three layers that drop into place, for waits.
  let { size = 18 }: { size?: number } = $props();
</script>

<svg aria-hidden="true" width={size} height={size} viewBox="0 0 48 48">
  {#each [16, 8, 0] as drop (drop)}
    <g transform="translate(0 {drop - 8})">
      <path class="top" d="M24 14L44 24L24 34L4 24z" />
      <path class="left" d="M4 24L24 34v4L4 28z" />
      <path class="right" d="M44 24L24 34v4L44 28z" />
    </g>
  {/each}
</svg>

<style>
  svg { flex: none; overflow: visible; }
  .top { fill: var(--mut); }
  .left { fill: color-mix(in srgb, var(--mut) 65%, black); }
  .right { fill: color-mix(in srgb, var(--mut) 40%, black); }
  g { animation: drop 1500ms cubic-bezier(0.3, 0, 0.2, 1) infinite; }
  g:nth-child(2) { animation-delay: 140ms; }
  g:nth-child(3) { animation-delay: 280ms; }
  /* The attribute above gives each layer its place; this moves it from there. */
  @keyframes drop { 0%, 12% { translate: 0 -9px; opacity: 0; } 32%, 78% { translate: 0 0; opacity: 1; } 94%, 100% { translate: 0 0; opacity: 0; } }
  @media (prefers-reduced-motion: reduce) {
    g { animation: none; }
  }
</style>
