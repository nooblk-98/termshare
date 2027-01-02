<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../app.svelte";
  import type { Found } from "../bindings/Found";
  import Modal from "../ui/Modal.svelte";
  import { hostsApi } from "./api";
  import { hosts } from "./hosts.svelte";
  import { count, folderTree, path } from "./inherit";
  import Loader from "./Loader.svelte";

  let found = $state.raw<Found[] | null>(null);
  let chosen = $state<string[]>([]);
  let folder = $state(untrack(() => String(hosts.folder ?? "")));
  let error = $state("");

  const fresh = $derived(found?.filter((f) => !f.known) ?? []);
  const close = () => (hosts.dialog = null);

  // Opening this window is the request to read the file.
  hostsApi.sshConfigHosts().then(
    (all) => ((found = all), (chosen = all.filter((f) => !f.known).map((f) => f.name))),
    (e) => (error = String(e)),
  );

  async function submit() {
    const to = folder ? +folder : null;
    try {
      const added = await hostsApi.importSshHosts(chosen, to);
      app.route = "hosts";
      hosts.pickFolder(to);
      app.say(`${count(added, "host")} added. Nothing connects until you open it.`);
      close();
    } catch (e) {
      error = String(e);
    }
  }
  const toggle = (name: string) => (chosen = chosen.includes(name) ? chosen.filter((c) => c !== name) : [...chosen, name]);
  const address = (f: Found) => `${f.target.user && `${f.target.user}@`}${f.target.address}${f.target.port === 22 ? "" : `:${f.target.port}`}`;
  const extras = (f: Found) => [f.target.key, f.target.extra.replace(/^-J /, "through "), f.needs_file && "more settings stay in your SSH config"].filter(Boolean).join(", ");
</script>

{#snippet all()}
  {#if fresh.length > 1}<button type="button" class="link" onclick={() => (chosen = chosen.length === fresh.length ? [] : fresh.map((f) => f.name))}>{chosen.length === fresh.length ? "Choose none" : "Choose all"}</button>{/if}
{/snippet}

<Modal title="Import from SSH config" {close} submit={fresh.length ? submit : undefined} action="Add {count(chosen.length, "host")}" disabled={!chosen.length} width={580} extra={all}>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if !found}
    <div class="wait" role="status"><Loader /><span class="mut">Reading your SSH config</span></div>
  {:else if !found.length}
    <p class="mut">Your SSH config has no hosts with a name of their own.</p>
  {:else}
    <p class="mut">{fresh.length ? "Choose the hosts to add. Your SSH config stays as it is." : "Every host in your SSH config is here already."}</p>
    <ul>
      {#each found as f (f.name)}
        <li><label class={{ known: f.known }}><input type="checkbox" checked={chosen.includes(f.name)} disabled={f.known} onchange={() => toggle(f.name)} /><span class="grow"><b class="cut">{f.name}</b><span class="mono cut">{address(f)}</span>{#if extras(f)}<span class="note cut" title={extras(f)}>{extras(f)}</span>{/if}</span>{#if f.known}<span class="note">Already here</span>{/if}</label></li>
      {/each}
    </ul>
    {#if fresh.length && hosts.lib.folders.length}
      <label class="labelled"><span>Put them in</span><select class="field" bind:value={folder}><option value="">No folder</option>{#each folderTree(hosts.lib) as { folder: f } (f.id)}<option value={String(f.id)}>{path(hosts.lib, f.id)}</option>{/each}</select></label>
    {/if}
  {/if}
</Modal>

<style>
  .error { color: var(--no); overflow-wrap: anywhere; }
  .wait { height: 180px; display: grid; place-content: center; justify-items: center; gap: 12px; }
  ul { max-height: min(360px, calc(100vh - 340px)); min-height: 120px; overflow: auto; list-style: none; border: 1px solid var(--line); border-radius: 9px; }
  li + li { border-top: 1px solid var(--line); }
  label:not(.labelled) { padding: 9px 12px; display: flex; align-items: center; gap: 12px; }
  label:not(.labelled):hover { background: var(--raise); }
  .known { color: var(--mut); }
  input { width: 16px; height: 16px; flex: none; margin: 0; accent-color: var(--agent); }
  b, .mono, li .note { display: block; }
  b { font-weight: 600; }
  .mono { font-size: 12px; color: var(--mut); }
</style>
