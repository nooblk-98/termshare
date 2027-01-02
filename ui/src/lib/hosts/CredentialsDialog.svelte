<script lang="ts">
  import Icon from "../ui/Icon.svelte";
  import Modal from "../ui/Modal.svelte";
  import { hosts } from "./hosts.svelte";
  import { count, SIGN_IN } from "./inherit";

  const lib = $derived(hosts.lib);
  const used = (id: number) => {
    const on = lib.hosts.filter((h) => h.credentials.includes(id)).length;
    const folders = lib.folders.filter((f) => f.credentials.includes(id)).length;
    return [folders && count(folders, "folder"), on && count(on, "host")].filter(Boolean).join(", ") || "Not used";
  };
</script>

{#snippet add()}<button type="button" class="btn solid tall" onclick={() => (hosts.dialog = { kind: "credential", id: null })}>New credential</button>{/snippet}

<Modal title="Credentials" close={() => (hosts.dialog = null)} width={560} extra={add}>
  <p class="mut">A credential says who signs in and how. Give it to a folder and every host inside can use it. Agents never see credentials.</p>
  {#if lib.credentials.length}
    <ul>
      {#each lib.credentials as c (c.id)}
        <li>
          <span class="grow"><b class="cut">{c.name}</b><span class="note cut">{[c.user, SIGN_IN[c.auth.kind]].filter(Boolean).join(", ")}</span></span>
          <span class="note">{used(c.id)}</span>
          <button type="button" class="h icon" aria-label="Edit {c.name}" title="Edit" onclick={() => (hosts.dialog = { kind: "credential", id: c.id })}><Icon name="edit" /></button>
          <button type="button" class="h icon" aria-label="Delete {c.name}" title="Delete" onclick={() => (hosts.dialog = { kind: "delete-credential", id: c.id })}><Icon name="trash" /></button>
        </li>
      {/each}
    </ul>
  {/if}
</Modal>

<style>
  ul { max-height: calc(100vh - 260px); overflow: auto; list-style: none; border: 1px solid var(--line); border-radius: 9px; }
  li { min-height: 54px; padding: 8px 8px 8px 14px; display: flex; align-items: center; gap: 4px; }
  li + li { border-top: 1px solid var(--line); }
  li > .note { margin-right: 8px; }
  b, li .grow .note { display: block; }
  b { font-weight: 500; }
  .icon { width: 32px; height: 32px; }
</style>
