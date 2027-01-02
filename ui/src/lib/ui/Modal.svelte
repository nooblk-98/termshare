<script lang="ts">
  // A dialog over the window. Esc and Cancel call `close`; Enter submits.
  import type { Snippet } from "svelte";

  let { title, close, submit, action = "Save", danger = false, disabled = false, width = 460, cancel = "Cancel", children, extra }: {
    title: string;
    close: () => void;
    /** Without it there is only a Close button. */
    submit?: () => void;
    action?: string;
    danger?: boolean;
    disabled?: boolean;
    width?: number;
    /** The other button, when there is something to submit. */
    cancel?: string;
    children: Snippet;
    /** Left side of the button row. */
    extra?: Snippet;
  } = $props();
  const id = $props.id();

  const open = (el: HTMLDialogElement) => el.showModal();
  function send(e: SubmitEvent) {
    e.preventDefault();
    // A dialog can be opened from inside the form of another one.
    e.stopPropagation();
    if (!disabled) submit?.();
  }
</script>

<dialog {@attach open} oncancel={(e) => (e.preventDefault(), close())} aria-labelledby={id} style:width="min({width}px, calc(100vw - 40px))">
  <form onsubmit={send}>
    <h2 {id}>{title}</h2>
    {@render children()}
    <div class="actions">
      {@render extra?.()}
      <span class="grow"></span>
      <button type="button" class="btn tall" onclick={close}>{submit || cancel !== "Cancel" ? cancel : "Close"}</button>
      {#if submit}<button class={["btn tall", danger ? "danger" : "solid"]} {disabled}>{action}</button>{/if}
    </div>
  </form>
</dialog>

<style>
  dialog { max-height: calc(100vh - 40px); overflow: auto; padding: 18px; border: 1px solid var(--line); border-radius: 12px; background: var(--side); color: var(--fg); box-shadow: 0 20px 60px rgb(0 0 0 / 0.4); animation: in 160ms var(--ease); }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }
  form { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: 16px; }
  .actions { display: flex; align-items: center; gap: 8px; margin-top: 4px; }
  @keyframes in { from { opacity: 0; transform: translateY(8px) scale(0.98); } }
</style>
