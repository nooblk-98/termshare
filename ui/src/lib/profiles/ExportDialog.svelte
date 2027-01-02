<script lang="ts">
  import { app } from "../app.svelte";
  import Icon from "../ui/Icon.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { profilesApi } from "./api";

  let { name, close }: { name: string; close: () => void } = $props();
  const id = $props.id();

  let scope = $state<"one" | "all">("one");
  let format = $state<"json" | "csv">("json");
  let text = $state("");
  let copied = $state(false);
  const which = $derived(scope === "one" ? name : null);

  $effect(() => {
    const [n, csv] = [which, format === "csv"];
    copied = false;
    void profilesApi.export(n, csv).then((t) => n === which && csv === (format === "csv") && (text = t));
  });

  async function copy() {
    await app.copy(text, "Rules copied");
    copied = true;
  }
  async function download() {
    const path = await app.do(profilesApi.exportFile(which, format === "csv"));
    if (!path) return;
    const [name, folder] = path.split(/[\\/]/).reverse();
    app.say(`Saved ${name} in your ${folder} folder`);
  }
  const show = (el: HTMLDialogElement) => el.showModal();
</script>

<dialog {@attach show} aria-labelledby={id} oncancel={(e) => (e.preventDefault(), close())}>
  <div class="row">
    <h2 {id} class="grow">Export rules</h2>
    <button class="h icon shut" aria-label="Close" onclick={close}><Icon name="close" /></button>
  </div>
  <div class="choices">
    <Segmented label="What to export" value={scope} options={app.settings.profiles.length ? [["one", "This profile"], ["all", "All my profiles"]] : [["one", "This profile"]]} change={(v) => (scope = v)} />
    <Segmented label="Format" value={format} options={[["json", "JSON"], ["csv", "CSV"]]} change={(v) => (format = v)} />
  </div>
  <pre class="pick">{text}</pre>
  <div class="row actions">
    <span class="grow mut">Hosts and sign-in details are not included.</span>
    <button class="btn tall" onclick={copy}><Icon name={copied ? "check" : "copy"} size={15} />{copied ? "Copied" : "Copy"}</button>
    <button class="btn tall solid" onclick={download}>Download file</button>
  </div>
</dialog>

<style>
  dialog { width: min(640px, calc(100vw - 40px)); max-height: calc(100vh - 40px); padding: 20px 24px 24px; border: 1px solid var(--line); border-radius: 14px; background: var(--side); color: var(--fg); animation: in 160ms var(--ease); }
  dialog[open] { display: flex; flex-direction: column; gap: 16px; }
  dialog::backdrop { background: rgb(0 0 0 / 0.55); }
  h2 { font-size: 18px; }
  .shut { width: 30px; height: 30px; }
  .choices { display: flex; flex-wrap: wrap; gap: 12px; }
  pre { margin: 0; flex: 0 1 320px; min-height: 120px; overflow: auto; padding: 14px; border-radius: 8px; border: 1px solid var(--line); background: var(--term); font: 400 12px/1.6 var(--mono); white-space: pre-wrap; overflow-wrap: anywhere; }
  .actions { gap: 8px; flex-wrap: wrap; }
  @keyframes in { from { opacity: 0; transform: translateY(8px) scale(0.98); } }
</style>
