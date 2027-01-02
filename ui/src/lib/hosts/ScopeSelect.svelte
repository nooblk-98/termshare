<script lang="ts">
  import { hosts } from "./hosts.svelte";
  import { folderTree, path } from "./inherit";

  let { value = $bindable() }: { value: string } = $props();
  const lib = $derived(hosts.lib);
</script>

<label class="labelled">
  <span>Offer it to</span>
  <select class="field" bind:value>
    <option value="global">Every host</option>
    {#if lib.folders.length}<optgroup label="A folder and what is inside">{#each folderTree(lib) as { folder } (folder.id)}<option value="folder:{folder.id}">{path(lib, folder.id)}</option>{/each}</optgroup>{/if}
    {#if lib.hosts.length}<optgroup label="One host">{#each lib.hosts as h (h.id)}<option value="host:{h.id}">{h.name}</option>{/each}</optgroup>{/if}
  </select>
</label>
