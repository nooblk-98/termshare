// What the connection screens say, and how the drawing stops for each reason.

import type { ConnectionView } from "../bindings/ConnectionView";
import type { Failure } from "../bindings/Failure";
import type { Kind } from "../bindings/Kind";
import type { Question } from "../bindings/Question";

/** How the drawing stops: at which step, and where each part comes to rest. */
export type Scene = {
  step: number;
  rest: number[];
  /** A question, not a failure. */
  ask?: boolean;
  /** The part that shakes. */
  jolt?: "car" | "pins" | "collar" | "key";
  red?: "pins" | "seal";
  /** The cable is cut, the socket is not there, the socket is capped, the key is missing. */
  cut?: boolean;
  ghost?: boolean;
  cap?: boolean;
  nokey?: boolean;
};

const FAILED: Record<Kind, Scene> = {
  offline: { step: 0, rest: [0], cut: true },
  "not-found": { step: 0, rest: [0.6], ghost: true },
  timeout: { step: 0, rest: [0.36] },
  jump: { step: 0, rest: [0.36] },
  other: { step: 0, rest: [0.36] },
  refused: { step: 0, rest: [0.66], cap: true, jolt: "car" },
  changed: { step: 1, rest: [0.84, 0], red: "pins", jolt: "pins" },
  "not-trusted": { step: 1, rest: [1, 0.45] },
  cipher: { step: 2, rest: [1, 1, 0.22], red: "seal", jolt: "collar" },
  credential: { step: 3, rest: [1, 1, 1, 0.58], jolt: "key" },
  "no-key": { step: 3, rest: [1, 1, 1, 0], nokey: true },
  locked: { step: 3, rest: [0.5, 1, 0, 0], jolt: "car" },
  shell: { step: 4, rest: [1, 1, 1, 1, 0] },
};
const TRUST: Scene = { step: 1, rest: [1, 0.45], ask: true };
const PASSWORD: Scene = { step: 3, rest: [1, 1, 1, 0.32], ask: true };
const CODE: Scene = { step: 3, rest: [1, 1, 1, 0.6], ask: true };
/** A connection that was up and broke. */
export const LOST: Scene = { step: 0, rest: [0.3], jolt: "car" };

export function sceneOf(c: ConnectionView): Scene | null {
  if (c.question) return c.question.ask === "trust" ? TRUST : c.question.ask === "password" || c.question.ask === "passphrase" ? PASSWORD : CODE;
  return c.failure ? FAILED[c.failure.kind] : null;
}

export function stepNames(c: ConnectionView): string[] {
  const identity = c.done <= 1 ? "Check the server’s identity" : c.failure?.kind === "changed" ? "New identity saved" : c.trusted ? "Identity trusted by you" : "Identity matches the saved key";
  return [`Reach ${c.host} on port ${c.port}`, identity, c.done > 2 ? "Connection encrypted" : "Encrypt the connection", c.user ? `Sign in as ${c.user}` : "Sign in", "Open the shell"];
}

export type Page = { title: string; text: string };

export function questionPage(c: ConnectionView, q: Question): Page {
  const who = q.user ?? c.user;
  const host = q.host ?? c.host;
  const server = q.on_the_way ? `${host}, a server on the way,` : host;
  switch (q.ask) {
    case "trust":
      return {
        title: "Is this the right server?",
        text: `This is your first time connecting to ${q.on_the_way ? `${host}, a server on the way` : host}. Compare its fingerprint with the one your administrator gave you.`,
      };
    case "password":
      return { title: who ? `Password for ${who}` : "Password", text: `${server} wants a password. It goes straight to the server, and agents never see it.` };
    case "passphrase":
      return { title: "Passphrase for your key", text: `The key file is locked with a passphrase. It is used on this PC only, and agents never see it.` };
    case "pin":
      return { title: "PIN for your security key", text: "Type the PIN. Agents never see it." };
    case "code":
      return { title: "Enter your sign-in code", text: `${server} also wants a code, such as the one from your authenticator app.` };
    default:
      return { title: `${host} has a question`, text: `${server} asks for this before it lets you in. Agents never see your answer.` };
  }
}

export type Action = "retry" | "cancel" | "edit" | "other-login" | "allow" | "terminal";
export type FailurePage = Page & {
  /** The first is the main one. */
  actions: [string, Action][];
};

/** `auto` is the "reconnect by itself" setting, `alt` the name of another login for this host. */
export function failurePage(c: ConnectionView, f: Failure, auto: boolean, alt: string | null, password: boolean): FailurePage {
  const host = c.host;
  const page = (title: string, text: string, ...actions: ([string, Action] | false)[]): FailurePage => ({ title, text, actions: actions.filter((a) => !!a) });
  const other: [string, Action] | false = !!alt && [`Connect as ${alt}`, "other-login"];
  const again: [string, Action] = ["Try again", "retry"];
  switch (f.kind) {
    case "offline":
      return page("You’re offline", `Your computer has no network. ${auto ? `${host} will connect by itself when the network is back.` : "Try again when the network is back."}`, ["Try now", "retry"], ["Cancel", "cancel"]);
    case "not-found":
      return page(`Can’t find ${host}`, "No server goes by this name. Check the spelling. If it’s on a private network, turn on your VPN first.", again, ["Edit address", "edit"]);
    case "timeout":
      return page(`${host} isn’t answering`, `Nothing came back. The server may be off, or a firewall may be blocking port ${c.port}.`, again, ["Edit address", "edit"]);
    case "refused":
      return page(`${host} refused the connection`, `The server is on, but nothing accepts SSH on port ${c.port}. SSH may be stopped, or it may use another port.`, again, ["Change port", "edit"]);
    case "changed":
      return page(`${host} is not the server you saved`, "Its identity has changed since you saved it. It may have been rebuilt, or someone may be intercepting you. Your password or key was not sent.", ["Stop connecting", "cancel"]);
    case "not-trusted":
      return page("You did not trust this server", "Nothing was sent to it.", again, ["Close", "cancel"]);
    case "cipher":
      return page(
        `${host} only offers weak encryption`,
        f.weak ? "This server is out of date. Updating its SSH is the safe fix. You can allow the old method for this host alone." : "This server is out of date and offers nothing SSH still uses. Its SSH needs an update.",
        ["Close", "cancel"],
        !!f.weak && ["Allow for this host", "allow"],
      );
    case "credential":
      return page(
        password ? `${host} refused your password` : `${host} refused your key`,
        password ? `The password for ${c.user} isn’t accepted here.` : `The key for ${c.user} isn’t accepted here. Use another login, or ask for your key to be added to the server.`,
        other,
        again,
      );
    case "no-key":
      return page("Your key file is missing", `The key for ${c.user} isn’t at the place you saved it. It may have been moved or renamed.`, other, ["Choose key file", "edit"]);
    case "locked":
      return page(`${host} stopped listening to you`, "It closed the connection after too many sign-in tries. Some servers block you for a few minutes, so trying again at once can make the wait longer.", other, again);
    case "shell":
      return page("Signed in, but no terminal opened", `${host} accepted ${c.user}, then closed the session. This account may not be allowed to use a terminal.`, other, again);
    case "jump":
      return page("A server on the way did not let you through", "Check the jump host in this host’s settings, and that you can sign in to it.", again, ["Edit address", "edit"]);
    default:
      return page(`Could not connect to ${host}`, "SSH gave up. What it reported is below, and in the terminal.", again, ["Show terminal", "terminal"]);
  }
}
