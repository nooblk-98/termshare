// The words of the question before the app closes.

import type { Interrupted } from "../bindings/Interrupted";

const list = (names: string[]) => new Intl.ListFormat("en-GB").format(names);

export function question({ jobs, agents }: Interrupted, now: number): { said: string; text: string } {
  const [job] = jobs;
  const many = jobs.length > 1;
  const stops = `Closing TermShare stops ${many ? "them" : "it"}${agents.length ? ` and disconnects ${list(agents)}` : ""}.`;
  if (many) return { said: `${jobs.length} commands are still running`, text: `Something is running on ${list(jobs.map((j) => j.session))}. ${stops}` };
  const running = job!.running;
  if (!running) return { said: "A command is still running", text: `Something is still running on ${job!.session}. ${stops}` };
  const minutes = Math.floor((now - running.since) / 60_000);
  const long = minutes < 1 ? "less than a minute" : minutes === 1 ? "a minute" : `${minutes} minutes`;
  const cmd = running.cmd.split("\n")[0]!;
  return { said: "A command is still running", text: `${cmd.length > 90 ? `${cmd.slice(0, 90)}…` : cmd} on ${job!.session} has been running for ${long}. ${stops}` };
}
