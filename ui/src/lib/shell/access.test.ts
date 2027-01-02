import { describe, expect, test } from "vitest";
import { status, times } from "./access";

const agent = (paused = false) => ({ name: "Claude Code", paused });

describe("agent sidebar", () => {
  test("the heading says who can see the session", () => {
    expect(status(false, [], false).title).toBe("This session is private");
    expect(status(true, [], false).title).toBe("Waiting for an agent");
    expect(status(true, [agent()], false).title).toBe("Claude Code is here");
    expect(status(true, [agent(), agent(true)], false).title).toBe("2 agents are here");
    expect(status(true, [agent(true)], false).title).toBe("Claude Code is paused");
    expect(status(true, [agent()], true).dot).toBe("paused");
  });
  test("a host's own time is offered too", () => {
    expect(times(60).map((t) => t[1])).toEqual(["30 min", "1 hour", "No limit"]);
    expect(times(240)[0]).toEqual([240, "4 hours"]);
    expect(times(15)[0]).toEqual([15, "15 min"]);
  });
});
