<script lang="ts">
  import { app } from "../app.svelte";

  const close = () => (app.menu = null);

  function place(el: HTMLElement) {
    const before = document.activeElement;
    const { x, y } = app.menu!;
    el.style.left = `${Math.max(4, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
    el.style.top = `${Math.max(4, Math.min(y, innerHeight - el.offsetHeight - 8))}px`;
    el.querySelector("button")?.focus({ focusVisible: false } as FocusOptions);
    return () => before instanceof HTMLElement && document.activeElement === document.body && before.focus();
  }

  function keys(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    if (e.key === "Escape" || e.key === "Tab") return e.preventDefault(), close();
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!by) return;
    e.preventDefault();
    const items = [...e.currentTarget.querySelectorAll("button")];
    items[(items.indexOf(document.activeElement as HTMLButtonElement) + by + items.length) % items.length]?.focus();
  }
</script>

<svelte:window onblur={close} onresize={close} />

{#if app.menu}
  <div class="back" role="presentation" onpointerdown={close} oncontextmenu={(e) => (e.preventDefault(), close())}></div>
  {#key app.menu}
    <div class="menu" role="menu" tabindex="-1" onkeydown={keys} {@attach place}>
      {#each app.menu.items as item}
        {#if item === "line"}
          <hr />
        {:else}
          <button class={["h", { danger: item.danger }]} role="menuitem" onclick={() => (close(), item.run())}>{item.label}</button>
        {/if}
      {/each}
    </div>
  {/key}
{/if}

<style>
  .back { position: fixed; inset: 0; z-index: 40; }
  .menu {
    position: fixed; z-index: 41; min-width: 190px; padding: 5px; display: flex; flex-direction: column;
    border: 1px solid var(--line); border-radius: 9px; background: var(--side); box-shadow: 0 10px 30px rgb(0 0 0 / 0.35);
    animation: in 110ms var(--ease);
  }
  button { height: 30px; padding: 0 10px; border-radius: 5px; white-space: nowrap; }
  button:focus { background: var(--raise); outline: none; }
  .danger { color: var(--no); }
  hr { width: 100%; margin: 5px 0; border: 0; border-top: 1px solid var(--line); }
  @keyframes in { from { opacity: 0; transform: translateY(-4px); } }
</style>
