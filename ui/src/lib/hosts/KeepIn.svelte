<script lang="ts">
  // Where a password or passphrase is kept: two places, or nowhere.
  import { app } from "../app.svelte";
  import Icon from "../ui/Icon.svelte";

  let { place = $bindable(), ask = $bindable(), system, vault, askText }: {
    place: "system" | "vault";
    ask: boolean;
    system: string;
    vault: string;
    askText: string;
  } = $props();
  const id = $props.id();

  const tiles = $derived([
    ["system", app.windows ? "Windows" : "This computer", "win", system],
    ["vault", "Vault", "vault", vault],
  ] as const);
</script>

<fieldset>
  <legend>Keep it in</legend>
  <div class="tiles">
    {#each tiles as [value, name, icon, text] (value)}
      <label class={["tile", { on: !ask && place === value }]}>
        <input type="radio" name={id} {value} checked={!ask && place === value} onclick={() => ((place = value), (ask = false))} />
        <span class="name"><Icon name={icon} size={18} />{name}</span>
        <span class="note">{text}</span>
      </label>
    {/each}
  </div>
  <label class="check"><input type="checkbox" bind:checked={ask} />{askText}</label>
</fieldset>

<style>
  fieldset { margin: 0; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 8px; font-size: 13px; color: var(--mut); }
  .tiles { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .tile { position: relative; min-height: 84px; padding: 12px 14px; display: flex; flex-direction: column; gap: 5px; border: 1px solid var(--line); border-radius: 11px; background: var(--bg); cursor: pointer; }
  .tile.on { border-color: var(--fg); box-shadow: inset 0 0 0 1px var(--fg); background: var(--raise); }
  .tile:has(:focus-visible) { outline: 2px solid var(--agent); outline-offset: 1px; }
  .tile input { position: absolute; opacity: 0; pointer-events: none; }
  .name { display: flex; align-items: center; gap: 9px; font-weight: 600; }
  .note { text-wrap: pretty; line-height: 1.4; }
  .check { margin-top: 11px; display: flex; align-items: center; gap: 10px; cursor: pointer; }
  .check input { width: 16px; height: 16px; margin: 0; accent-color: var(--agent); }
</style>
