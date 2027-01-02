<script lang="ts">
  import { api } from "../api";
  import { app } from "../app.svelte";
  import Icon from "./Icon.svelte";

  const lines = (text: string) => text.replace(/\r?\n$/, "").split(/\r\n|\r|\n/);
  let name = $derived(app.dialog?.kind === "rename" ? app.dialog.name : "");

  /** The folder that is about to be closed, with its sessions. */
  const closing = $derived.by(() => {
    const d = app.dialog;
    return d?.kind === "close-folder" ? app.groups.find((g) => g.folder?.id === d.folder) : undefined;
  });

  function open(el: HTMLDialogElement) {
    el.showModal();
  }
  function done() {
    app.dialog = null;
    app.focusTerminal();
  }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    const d = app.dialog;
    done();
    if (d?.kind === "rename") void app.do(api.renameSession(d.id, name.trim()));
    else if (d?.kind === "close-folder") app.closeFolder(d.folder);
    else if (d?.kind === "paste") app.terminals.get(d.id)?.insert(d.text);
  }
</script>

{#if app.dialog}
  {#key app.dialog}
    <dialog {@attach open} onclose={done} aria-labelledby="dialog-title">
      <form onsubmit={submit}>
        {#if app.dialog.kind === "rename"}
          <h2 id="dialog-title">Rename session</h2>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="field" aria-label="Name" bind:value={name} maxlength="80" autofocus onfocus={(e) => e.currentTarget.select()} />
        {:else if app.dialog.kind === "close-folder"}
          <h2 id="dialog-title">Close all sessions in {closing?.folder?.name ?? "this folder"}?</h2>
          <p class="mut">{closing?.sessions.length === 1 ? "1 session is" : `${closing?.sessions.length ?? 0} sessions are`} closed, and what runs in them is stopped.</p>
          <ul>
            {#each closing?.sessions ?? [] as s (s.id)}
              <li><Icon name={app.settings.library.hosts.find((h) => h.id === s.host)?.kind ?? "terminal"} size={14} /><span class="cut">{s.name}</span>{#if s.running !== null}<span class="note">running a command</span>{/if}</li>
            {/each}
          </ul>
        {:else}
          {const all = $derived(lines(app.dialog.text))}
          <h2 id="dialog-title">Paste {all.length === 1 ? "1 line" : `${all.length} lines`}?</h2>
          <p class="mut">Each line may run as a command as soon as it is pasted.</p>
          <pre class="mono pick">{all.slice(0, 12).join("\n")}{all.length > 12 ? `\n… ${all.length - 12} more` : ""}</pre>
        {/if}
        <div class="actions">
          <!-- svelte-ignore a11y_autofocus -->
          <button type="button" class="btn tall" autofocus={app.dialog.kind === "close-folder"} onclick={done}>Cancel</button>
          <!-- svelte-ignore a11y_autofocus -->
          <button class={["btn tall", app.dialog.kind === "close-folder" ? "danger" : "solid"]} autofocus={app.dialog.kind === "paste"}>{app.dialog.kind === "paste" ? "Paste" : app.dialog.kind === "close-folder" ? "Close all" : "Save"}</button>
        </div>
      </form>
    </dialog>
  {/key}
{/if}

<style>
  dialog { width: min(460px, calc(100vw - 40px)); padding: 18px; border: 1px solid var(--line); border-radius: 12px; background: var(--side); color: var(--fg); box-shadow: 0 20px 60px rgb(0 0 0 / 0.4); animation: in 160ms var(--ease); }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }
  form { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: 16px; }
  pre { margin: 0; max-height: 240px; overflow: auto; padding: 10px 12px; border-radius: 6px; background: var(--term); font-size: 13px; }
  ul { max-height: 240px; overflow: auto; list-style: none; display: flex; flex-direction: column; gap: 6px; }
  li { display: flex; align-items: center; gap: 8px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
  @keyframes in { from { opacity: 0; transform: translateY(8px) scale(0.98); } }
</style>
