import { describe, expect, it } from "vitest";
import { hostChord, parsePanel, type ChordPress } from "./panel";

const press = (key: string, held = "", editable = false): ChordPress => ({
  key,
  ctrlKey: held.includes("c"),
  shiftKey: held.includes("s"),
  altKey: held.includes("a"),
  metaKey: held.includes("m"),
  altGraph: held.includes("g"),
  editable,
});

describe("parsePanel", () => {
  it("finds the repository in the query, and no panel without one", () => {
    expect(parsePanel("?panel=C%3A%5Ca%20b%5Cr%26d%231")).toEqual({ repository: "C:\\a b\\r&d#1" });
    expect(parsePanel("")).toBeNull();
    expect(parsePanel("?panel=")).toBeNull();
  });
});

describe("hostChord", () => {
  it("hands over the chords a panel has no use for", () => {
    expect(hostChord(press("G", "cs"))).toBe("ctrl+shift+g");
    expect(hostChord(press("h", "a"))).toBe("alt+h");
    expect(hostChord(press("ArrowLeft", "a"))).toBe("alt+left");
    expect(hostChord(press("Tab", "cs"))).toBe("ctrl+shift+tab");
    expect(hostChord(press("t", "c"))).toBe("ctrl+t");
    expect(hostChord(press("F11"))).toBe("f11");
  });

  it("keeps FerGit's own keys", () => {
    for (const own of [press("j"), press("G", "s"), press("f", "c"), press("d", "c"), press("F10", "s")]) {
      expect(hostChord(own)).toBeNull();
    }
  });

  it("keeps lone modifiers, AltGr characters and text editing", () => {
    expect(hostChord(press("Shift", "cs"))).toBeNull();
    expect(hostChord(press("@", "cag"))).toBeNull();
    expect(hostChord(press("ArrowLeft", "cs", true))).toBeNull();
    expect(hostChord(press("G", "cs", true))).toBe("ctrl+shift+g");
  });
});
