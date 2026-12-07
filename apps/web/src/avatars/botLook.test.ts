import { describe, expect, it } from "vitest";
import { lookOf } from "./botLook";

describe("lookOf", () => {
  it("uses the stored shape and colour", () => {
    expect(lookOf("Harbor", { avatar: { shape: "reef", color: "abyss" } })).toEqual({
      shape: "reef",
      color: "abyss",
    });
  });

  it("falls back to a stable look when config holds anything else", () => {
    const fallback = lookOf("Harbor");
    for (const avatar of [null, "fin", { shape: "__proto__", color: "url(x)" }]) {
      expect(lookOf("Harbor", { avatar })).toEqual(fallback);
    }
  });
});
