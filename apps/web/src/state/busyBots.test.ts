import { describe, expect, it } from "vitest";
import { reportBusy } from "./busyBots";

describe("busy bots", () => {
  it("merges what each source reports and forgets an emptied source", async () => {
    const { renderHook, act } = await import("@testing-library/react");
    const { useBusyBotIds } = await import("./busyBots");
    const { result } = renderHook(() => useBusyBotIds());
    expect(result.current.size).toBe(0);

    act(() => {
      reportBusy("run", ["a"]);
      reportBusy("tasks", ["b", "a"]);
    });
    expect([...result.current].sort()).toEqual(["a", "b"]);

    act(() => {
      reportBusy("run", []);
    });
    expect([...result.current].sort()).toEqual(["a", "b"]);

    act(() => {
      reportBusy("tasks", []);
    });
    expect(result.current.size).toBe(0);
  });
});
