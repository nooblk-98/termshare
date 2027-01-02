<script lang="ts">
  // A new master password, typed twice, with what it means to forget it.
  let { value = $bindable(), again = $bindable(), focus = false }: { value: string; again: string; focus?: boolean } = $props();
</script>

<label>New master password
  <!-- svelte-ignore a11y_autofocus -->
  <input class="field" type="password" autocomplete="new-password" autofocus={focus} bind:value />
</label>
<label>Type it again
  <input class="field" type="password" autocomplete="new-password" bind:value={again} />
</label>
<p class="note">Use at least 10 characters. A few unrelated words work well.</p>
<p class="warn"><strong>Nobody can recover a forgotten master password.</strong> The passwords in the vault would be lost. Write it down somewhere safe.</p>

<style>
  label { display: flex; flex-direction: column; gap: 5px; font-weight: 500; }
  .warn { padding: 9px 11px; border: 1px solid var(--ask); border-radius: 6px; font-size: 13px; }
</style>
