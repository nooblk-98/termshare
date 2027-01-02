<script lang="ts">
  let { title }: { title: string } = $props();
</script>

<main><h1>{title}</h1><p class="mut">This screen is not built yet.</p></main>

<style>
  main { flex: 1 1 0; display: flex; flex-direction: column; justify-content: center; align-items: center; gap: 8px; }
</style>
