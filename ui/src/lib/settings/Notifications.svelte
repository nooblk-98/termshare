<script lang="ts">
  // Which Windows notifications are shown, and what may be done from them.
  import { app } from "../app.svelte";
  import type { AllowFromToast } from "../bindings/AllowFromToast";
  import type { NotifyPrefs } from "../bindings/NotifyPrefs";
  import { launchApi } from "../launch/api";
  import Toggle from "../ui/Toggle.svelte";

  type Switch = Exclude<keyof NotifyPrefs, "allow">;
  const GROUPS: [string, [Switch, string, string][]][] = [
    ["Needs your answer", [
      ["approvals", "Command approvals", "When a rule says to ask you first."],
      ["joins", "Agents joining a session", "When an agent joins with a join code."],
      ["access_ending", "Access about to end", "Five minutes before the time limit, if the agent is still working."],
    ]],
    ["Good to know", [
      ["long_commands", "Long commands finish", "For commands that take more than 30 seconds, yours included."],
      ["connection_lost", "Connections lost", "After TermShare has given up reconnecting."],
      ["command_stopped", "Commands stopped by a rule", "Every one is in Activity either way."],
    ]],
  ];
  const ALLOW: [AllowFromToast, string][] = [["when-it-fits", "When the whole command fits"], ["not-production", "Same, but never in Production"], ["never", "Never, always open TermShare"]];

  const prefs = $derived(app.settings.notify);
  const change = (patch: Partial<NotifyPrefs>) => app.set({ notify: { ...prefs, ...patch } });

  async function test() {
    if ((await app.do(launchApi.testNotification())) !== undefined) app.say("A test notification was sent.");
  }
</script>

<div class="head">
  <div class="grow">
    <h1>Notifications</h1>
    <p class="mut">{app.windows ? "Shown by Windows when TermShare is in the background." : "Notifications work on Windows only."}</p>
  </div>
  {#if app.windows}<button class="btn tall" onclick={test}>Send a test</button>{/if}
</div>

{#if !app.settings.notifications}
  <div class="off" role="status">
    <span class="grow">Notifications are turned off.</span>
    <button class="btn" onclick={() => app.set({ notifications: true })}>Turn on</button>
  </div>
{/if}

{#snippet row(title: string, text: string, key: Switch)}
  <div class="line">
    <div class="grow"><div class="name">{title}</div><div class="mut">{text}</div></div>
    <Toggle on={prefs[key]} label={title} change={(on) => change({ [key]: on })} />
  </div>
{/snippet}

{#each GROUPS as [group, rows] (group)}
  <section>
    <h2>{group}</h2>
    {#each rows as [key, title, text] (key)}{@render row(title, text, key)}{/each}
  </section>
{/each}

<section>
  <h2>Safety</h2>
  <div class="line">
    <label class="grow" for="allow-from">
      <span class="name">Allow commands from the notification</span>
      <span class="mut">Long or destructive commands always open TermShare.</span>
    </label>
    <select id="allow-from" class="field" value={prefs.allow} onchange={(e) => change({ allow: e.currentTarget.value as AllowFromToast })}>
      {#each ALLOW as [id, name] (id)}<option value={id}>{name}</option>{/each}
    </select>
  </div>
  {@render row("Hide details on the lock screen", "Shows that an agent is waiting, not the command or the host.", "hide_when_locked")}
</section>

<style>
  .head, .off { display: flex; align-items: center; gap: 16px; }
  .off { padding: 12px 14px; border: 1px solid var(--line); border-radius: 8px; background: var(--side); }
  .head p { margin-top: 4px; }
  .line { display: flex; align-items: center; gap: 24px; padding: 16px 0; border-bottom: 1px solid var(--line); }
  .name { display: block; font-weight: 500; }
  .mut { text-wrap: pretty; }
  select { width: 270px; flex: none; }
</style>
