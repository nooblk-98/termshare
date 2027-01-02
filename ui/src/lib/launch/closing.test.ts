import { describe, expect, test } from "vitest";
import { question } from "./closing";

describe("the question before closing", () => {
  test("names the command, the session and the agent", () => {
    const q = question({ jobs: [{ session: "api-stg", running: { agent: "Claude Code", cmd: "docker compose build", since: 0 } }], agents: ["Claude Code"] }, 200_000);
    expect(q.text).toBe("docker compose build on api-stg has been running for 3 minutes. Closing TermShare stops it and disconnects Claude Code.");
  });

  test("counts several", () => {
    const q = question({ jobs: [{ session: "a", running: null }, { session: "b", running: null }], agents: [] }, 0);
    expect(q).toEqual({ said: "2 commands are still running", text: "Something is running on a and b. Closing TermShare stops them." });
  });
});
