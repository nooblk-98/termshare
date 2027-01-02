<script lang="ts">
  // Beside the rules: try a command, or the profile's other settings.
  import { app } from "../app.svelte";
  import type { Judgement } from "../bindings/Judgement";
  import type { Part } from "../bindings/Part";
  import type { ProfileView } from "../bindings/ProfileView";
  import type { Verdict } from "../bindings/Verdict";
  import Segmented from "../ui/Segmented.svelte";
  import { profilesApi } from "./api";
  import { AGENTS, INK, VERDICTS } from "./words";

  let { p, settings, command = $bindable(), agent = $bindable(), result, edit, rename, remove }: {
    p: ProfileView;
    settings: boolean;
    command: string;
    agent: string;
    result: Judgement | null;
    edit: (change: Partial<ProfileView>) => void;
    rename: (to: string) => void;
    remove: () => void;
  } = $props();

  const MARK: Record<Verdict, string> = { deny: "✕", prompt: "?", allow: "✓" };
  const PAST: Record<Verdict, string> = { deny: "Not allowed", prompt: "Prompted", allow: "Allowed" };
  const verdict = $derived(!result?.parts.length ? "Type a command to check it" : result.verdict === "deny" ? "Not allowed" : result.verdict === "allow" ? "Runs without asking" : p.hand_off ? "Typed for you to run" : "Prompts you first");

  const rule = (i: number) => `rule ${i + 1}, ${p.rules[i]?.pattern}`;
  const why = (x: Part) => (x.rule !== null ? `${PAST[x.verdict]} by ${rule(x.rule)}` : p.allow_known_reads && x.verdict === "allow" && p.everything_else !== "allow" ? "Allowed: it only reads" : `${PAST[x.verdict]}: no rule matches`);

  const ACTIONS = [["open_connection", "Open a new connection"], ["close_session", "Close a session"], ["answer_program", "Answer a running program"], ["earlier_output", "See output from before joining"]] as const;

  let name = $derived(p.name);
</script>

{#if !settings}
  <section>
    <div class="row head">
      <label class="grow" for="try">Try a command</label>
      <select aria-label="Test as agent" bind:value={agent}>{#each AGENTS as a}<option>{a}</option>{/each}</select>
    </div>
    <textarea id="try" rows="3" spellcheck="false" placeholder="sudo systemctl restart api && cat .env" bind:value={command}></textarea>
    <div class="verdict" role="status" style:color={result?.parts.length ? INK[result.verdict] : "var(--mut)"}>{verdict}</div>
    {#each result?.parts ?? [] as x}
      <div class="part">
        <span class="mark" aria-hidden="true" style:color={INK[x.verdict]}>{MARK[x.verdict]}</span>
        <div class="grow">
          <div class="cmd pick">{x.cmd}</div>
          <div class="note">{why(x)}</div>
          {#if x.beaten.length}<div class="note">Beats {x.beaten.map(rule).join(" and ")}</div>{/if}
        </div>
      </div>
    {/each}
    <p class="mut">A chained command is checked piece by piece. Its strictest piece decides.</p>
  </section>
{:else}
  <section>
    <h2>If two rules match</h2>
    {#if p.built_in}
      <p>{p.strictest ? "Strictest" : "Highest priority"}</p>
    {:else}
      <div><Segmented label="If two rules match" value={p.strictest ? "strict" : "first"} options={[["first", "Highest priority"], ["strict", "Strictest"]]} change={(v) => edit({ strictest: v === "strict" })} /></div>
    {/if}
    <p class="mut">{p.strictest ? "Not allowed beats Prompt, and Prompt beats Allow." : "Rule 1 is checked first, and the first match decides."}</p>
  </section>
  <section>
    <h2>What else agents may do</h2>
    {#each ACTIONS as [key, label] (key)}
      <div class="row action">
        <label class="grow" for="x-{key}">{label}</label>
        <select id="x-{key}" disabled={p.built_in} value={p.actions[key]} onchange={(e) => edit({ actions: { ...p.actions, [key]: e.currentTarget.value as Verdict } })}>
          {#each VERDICTS as [v, n] (v)}<option value={v}>{n}</option>{/each}
        </select>
      </div>
    {/each}
  </section>
  {#if !p.built_in}
    <section>
      <h2>How commands run</h2>
      <label class="check"><input type="checkbox" checked={p.hand_off} onchange={(e) => edit({ hand_off: e.currentTarget.checked })} /><span>Agents only type. You press Enter where a command would prompt.</span></label>
      <label class="check"><input type="checkbox" checked={p.allow_known_reads} onchange={(e) => edit({ allow_known_reads: e.currentTarget.checked })} /><span>Commands that only read, such as ls and df, run even without a rule.</span></label>
    </section>
    <section>
      <h2><label for="pname">Name</label></h2>
      <form class="row rename" onsubmit={(e) => (e.preventDefault(), name.trim() && rename(name))}>
        <input id="pname" class="field grow" maxlength="40" autocomplete="off" bind:value={name} />
        <button class="btn" disabled={!name.trim() || name === p.name}>Rename</button>
      </form>
      <button class="btn danger" onclick={remove}>Delete profile</button>
      {#if app.settings.default_profile === p.name}<p class="note">New sessions start with this profile.</p>{/if}
    </section>
  {/if}
{/if}

<style>
  section { display: flex; flex-direction: column; gap: 10px; }
  .head { gap: 8px; }
  .head label { font-weight: 600; }
  select { height: 32px; padding: 0 8px; border-radius: 6px; border: 1px solid var(--line); background: var(--bg); }
  select:disabled { opacity: 0.7; }
  textarea { width: 100%; flex: none; resize: none; padding: 10px 12px; border-radius: 6px; border: 1px solid var(--line); background: var(--term); color: var(--fg); font: 400 13px/1.5 var(--mono); }
  .verdict { font-size: 16px; font-weight: 600; }
  .part { display: flex; gap: 10px; align-items: baseline; }
  .mark { width: 14px; flex: none; }
  .cmd { font: 400 12px/1.5 var(--mono); overflow-wrap: anywhere; }
  p { text-wrap: pretty; }
  .action { gap: 10px; }
  .action select { width: 118px; flex: none; }
  .check { display: flex; gap: 9px; cursor: pointer; }
  .check input { width: 15px; height: 15px; margin: 3px 0 0; flex: none; accent-color: var(--agent); }
  .rename { gap: 8px; }
</style>
