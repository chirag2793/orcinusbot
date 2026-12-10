import { describe, expect, it } from "vitest";
import { AVATAR_SHAPES } from "./avatar-types";
import { lookOf } from "./botLook";

describe("lookOf", () => {
  it("uses the stored shape and colour", () => {
    expect(lookOf("Harbor", { avatar: { shape: "barn", color: "abyss" } })).toEqual({
      shape: "barn",
      color: "abyss",
    });
  });

  it("falls back to a stable look when config holds anything else", () => {
    const fallback = lookOf("Harbor");
    for (const avatar of [null, "snowy", { shape: "__proto__", color: "url(x)" }]) {
      expect(lookOf("Harbor", { avatar })).toEqual(fallback);
    }
  });

  it("gives a bot saved with an orca shape the owl in the same place", () => {
    expect(lookOf("Harbor", { avatar: { shape: "pebble", color: "kelp" } }).shape).toBe(
      AVATAR_SHAPES[0],
    );
    expect(lookOf("Harbor", { avatar: { shape: "fluke", color: "kelp" } }).shape).toBe("barn");
    expect(lookOf("Harbor", { avatar: { shape: "pod", color: "kelp" } }).shape).toBe("star");
  });
});
