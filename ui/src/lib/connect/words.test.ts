import { describe, expect, it } from "vitest";
import type { ConnectionView } from "../bindings/ConnectionView";
import type { Failure } from "../bindings/Failure";
import type { Question } from "../bindings/Question";
import { failurePage, sceneOf, stepNames } from "./words";

const view = (more: Partial<ConnectionView> = {}): ConnectionView => ({
  phase: "failed", host: "web-02", user: "deploy", port: 22, done: 0, times: [], trusted: false,
  question: null, failure: null, attempt: 0, retry_at: null, give_up_at: null, unclear: false, offer: null, ...more,
});
const failure = (kind: Failure["kind"], weak: string | null = null): Failure => ({ kind, saved: null, received: null, report: [], weak });

describe("connection screens", () => {
  it("stops the drawing where the connection stopped", () => {
    expect(sceneOf(view())).toBeNull();
    expect(sceneOf(view({ failure: failure("cipher") }))?.step).toBe(2);
    expect(sceneOf(view({ question: { ask: "trust" } as Question }))).toMatchObject({ step: 1, ask: true });
  });

  it("offers only what can be done", () => {
    const actions = (kind: Failure["kind"], alt: string | null = null, weak: string | null = null) =>
      failurePage(view(), failure(kind, weak), true, alt, false).actions.map((a) => a[0]);
    expect(actions("credential")).toEqual(["Try again"]);
    expect(actions("credential", "admin")).toEqual(["Connect as admin", "Try again"]);
    expect(actions("cipher")).toEqual(["Close"]);
    expect(actions("cipher", null, "KexAlgorithms=+x")).toEqual(["Close", "Allow for this host"]);
    expect(actions("changed")).toEqual(["Stop connecting"]);
  });

  it("names the steps as far as they are known", () => {
    expect(stepNames(view({ done: 2, trusted: true }))[1]).toBe("Identity trusted by you");
    expect(stepNames(view({ user: "" }))[3]).toBe("Sign in");
  });
});
