<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { SessionView } from "../bindings/SessionView";
  import Icon from "../ui/Icon.svelte";
  import { profilesApi } from "./api";

  let { s, close }: { s: SessionView; close: () => void } = $props();
  const id = $props.id();

  // Private is "not shared", and Unrestricted is never offered on the way in.
  const offered = $derived(app.config.profiles.filter((p) => p.name !== "Private" && p.name !== "Unrestricted"));
  /** What is chosen first: what the session or its host has now, else the most careful one. */
  let profile = $state(
    untrack(() => {
      const wanted = [s.shared ? s.profile : "", s.host === null ? "" : app.config.host_profiles[s.host]?.value];
      return wanted.find((n) => offered.some((p) => p.name === n)) ?? "Read-only";
    }),
  );
  const TIMES = [[15, "15 minutes"], [60, "1 hour"], [240, "4 hours"], [null, "Until I end it"]] as const;
  let minutes = $state<number | null>(60);
  let earlier = $state(false);
  let done = $state(false);
  let copied = $state(false);

  const summary = $derived(`${profile} access, ${minutes === null ? "until you end it" : `ends in ${TIMES.find((t) => t[0] === minutes)![1]}`}`);
  const message = $derived(`Join termshare session ${s.code}`);
  const joined = $derived(app.agentsIn(s)[0]);

  // An agent that joined and asks for something must not wait behind this dialog.
  $effect(() => {
    if (done && app.waitingIn(s.id)) close();
  });

  async function share() {
    const ok = await app.do(profilesApi.share(s.id, profile, minutes, earlier).then(() => true));
    if (ok) [done, copied] = [true, false];
  }
  async function copy() {
    await app.do(api.copyText(message));
    copied = true;
  }
  async function cancel() {
    await app.do(api.setProfile(s.id, "Private"));
    app.say("The code no longer opens this session");
    close();
  }
  const show = (el: HTMLDialogElement) => el.showModal();
</script>

<dialog {@attach show} aria-labelledby={id} oncancel={(e) => (e.preventDefault(), close())}>
  <header>
    <div class="grow">
      <h1 {id}>{done ? "Ready for your agent" : `Share ${s.name} with an agent`}</h1>
      <p class="mut">{done ? `The code opens ${s.name} and nothing else.` : "The agent works in this terminal, where you can see every command."}</p>
    </div>
    <button class="h icon shut" aria-label="Close" onclick={close}><Icon name="close" size={12} /></button>
  </header>

  {#if !done}
    <div class="body">
      <section>
        <h2>What it can do</h2>
        <div class="profiles">
          {#each offered as p (p.name)}
            <button class="choice profile" aria-pressed={p.name === profile} onclick={() => (profile = p.name)}>
              <span class="radio" aria-hidden="true"></span><span class="cut name">{p.name}</span><span class="grow mut">{p.description || `Runs without asking: ${p.summary[0]}`}</span>
            </button>
          {/each}
        </div>
      </section>
      <section>
        <h2>For how long</h2>
        <div class="choices">{#each TIMES as [m, name] (name)}<button class="choice" aria-pressed={m === minutes} onclick={() => (minutes = m)}>{name}</button>{/each}</div>
      </section>
      <section>
        <h2>What it can see</h2>
        <div class="choices">
          <button class="choice" aria-pressed={!earlier} onclick={() => (earlier = false)}>From now on</button>
          <button class="choice" aria-pressed={earlier} onclick={() => (earlier = true)}>Everything on screen so far</button>
        </div>
      </section>
      <div class="row foot">
        <p class="grow mut">{summary}</p>
        <button class="btn solid create" onclick={share}>Create join code</button>
      </div>
    </div>
  {:else}
    <div class="body done">
      <div class="code">
        <div class="mono pick">{s.code.slice(0, 3)}-{s.code.slice(3)}</div>
        <p class="mut">{summary}</p>
      </div>
      <section>
        <h2>Paste this to your agent</h2>
        <div class="row message"><span class="grow mono pick">{message}</span><button class="btn solid" onclick={copy}><Icon name={copied ? "check" : "copy"} size={15} />{copied ? "Copied" : "Copy"}</button></div>
      </section>
      <div class="row last">
        <span class="grow mut" role="status">{joined ? `${joined.name} is connected` : "Waiting for an agent to join"}</span>
        <button class="btn" onclick={() => (done = false)}>Change access</button>
        <button class="btn danger" onclick={cancel}>Cancel code</button>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(620px, calc(100vw - 40px)); max-height: calc(100vh - 40px); overflow: auto; padding: 0; border: 1px solid var(--line); border-radius: 14px; background: var(--side); color: var(--fg); animation: in 160ms var(--ease); }
  dialog::backdrop { background: rgb(0 0 0 / 0.55); }
  header { padding: 20px 24px 0; display: flex; align-items: flex-start; gap: 8px; }
  h1 { margin: 0; font-size: 22px; font-weight: 600; letter-spacing: -0.01em; overflow-wrap: anywhere; }
  header p { margin-top: 3px; }
  .shut { width: 30px; height: 30px; }
  .body { padding: 20px 24px 24px; display: flex; flex-direction: column; gap: 20px; }
  .body.done { gap: 18px; }
  h2 { margin-bottom: 8px; }
  .profiles { display: flex; flex-direction: column; gap: 6px; max-height: min(262px, calc(100vh - 430px)); min-height: 104px; overflow: auto; padding: 3px; margin: -3px; }
  .choices { display: flex; flex-wrap: wrap; gap: 6px; }
  .choice { min-height: 34px; padding: 0 14px; border-radius: 8px; border: 1px solid var(--line); font-weight: 500; }
  .choice:hover { background: color-mix(in srgb, var(--raise) 50%, transparent); }
  .choice[aria-pressed="true"] { border-color: var(--fg); background: var(--raise); }
  .choice.profile { flex: none; padding: 10px 14px; display: flex; gap: 12px; align-items: center; font-weight: 400; }
  .radio { width: 14px; height: 14px; flex: none; border-radius: 50%; border: 1.5px solid var(--mut); }
  [aria-pressed="true"] .radio { border: 4px solid var(--fg); }
  .name { width: 112px; flex: none; font-weight: 500; }
  .foot, .message { gap: 12px; }
  .create { height: 38px; padding: 0 18px; }
  .code { padding: 24px; border-radius: 10px; background: var(--term); text-align: center; }
  .code .mono { font-size: 42px; font-weight: 500; letter-spacing: 4px; }
  .code p { margin-top: 6px; }
  .message { padding: 10px 10px 10px 14px; border-radius: 8px; border: 1px solid var(--line); background: var(--bg); }
  .message .mono { font-size: 13px; }
  .last { flex-wrap: wrap; gap: 8px; }
  @keyframes in { from { opacity: 0; transform: translateY(8px) scale(0.98); } }
</style>
