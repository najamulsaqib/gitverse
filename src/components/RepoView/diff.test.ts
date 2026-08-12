import { describe, expect, it } from "vitest";
import { isPickable, paintRange, segmentDiff, windowFloor } from "@/components/RepoView/diff";
import type { DiffLine, DiffLineType } from "@/types";

/** Build a diff from a terse spec: "@" hunk, " " context, "+" add, "-" del. */
function lines(spec: string): DiffLine[] {
  const kind: Record<string, DiffLineType> = { "@": "hunk", " ": "ctx", "+": "add", "-": "del" };
  return [...spec].map((c, i) => ({ t: kind[c], i, n: `${c}${i}` }));
}

const keysOf = (segs: { key: number }[]) => segs.map((s) => s.key);
const blockLineIndices = (segs: { block: boolean; lines: DiffLine[] }[]) =>
  segs.filter((s) => s.block).map((s) => s.lines.map((l) => l.i));

describe("isPickable", () => {
  it("accepts only added and removed lines", () => {
    const [hunk, ctx, add, del] = lines("@ +-");
    expect(isPickable(hunk)).toBe(false);
    expect(isPickable(ctx)).toBe(false);
    expect(isPickable(add)).toBe(true);
    expect(isPickable(del)).toBe(true);
  });
});

describe("segmentDiff", () => {
  it("groups each run of consecutive changed lines into its own block", () => {
    // Two separate changes inside one hunk must not merge into one block —
    // each gets its own +/↩ controls, as in VS Code.
    const { segments } = segmentDiff(lines("@ -+  -+ "), 99, false);
    expect(blockLineIndices(segments)).toEqual([
      [2, 3],
      [6, 7],
    ]);
  });

  it("treats a deletion followed immediately by an addition as one block", () => {
    const { segments } = segmentDiff(lines(" --++ "), 99, false);
    expect(blockLineIndices(segments)).toEqual([[1, 2, 3, 4]]);
  });

  it("drops hunk headers when the whole file is on screen", () => {
    const { segments } = segmentDiff(lines("@ -+ "), 99, true);
    expect(segments.flatMap((s) => s.lines).some((l) => l.t === "hunk")).toBe(false);
  });

  it("keeps hunk headers when the diff is only isolated hunks", () => {
    const { segments } = segmentDiff(lines("@ -+ "), 99, false);
    expect(segments.flatMap((s) => s.lines).some((l) => l.t === "hunk")).toBe(true);
  });

  it("does not let a header split one change run in two", () => {
    // With full context the header vanishes; the changes either side of where it
    // sat are still adjacent and must stay a single block.
    const { segments } = segmentDiff(lines("+@+"), 99, true);
    expect(blockLineIndices(segments)).toEqual([[0, 2]]);
  });

  it("honours the render window", () => {
    const { segments } = segmentDiff(lines(" -+ -+ "), 3, false);
    expect(segments.flatMap((s) => s.lines).map((l) => l.i)).toEqual([0, 1, 2]);
  });

  it("reports the first block so the viewer can position on it", () => {
    const { firstKey } = segmentDiff(lines("  -+ "), 99, false);
    expect(firstKey).toBe(2);
  });

  it("reports no first block when nothing changed", () => {
    // A mode-only change has context but no picks.
    const { firstKey } = segmentDiff(lines("   "), 99, false);
    expect(firstKey).toBe(-1);
  });

  it("survives an empty diff", () => {
    expect(segmentDiff([], 99, true)).toEqual({ segments: [], firstKey: -1 });
  });

  it("keys every segment by its first line", () => {
    const { segments } = segmentDiff(lines(" -+ "), 99, false);
    expect(keysOf(segments)).toEqual([0, 1, 3]);
  });
});

describe("paintRange", () => {
  const pickable = [1, 2, 5, 6];

  it("selects only pickable lines inside the range", () => {
    // 3 and 4 are context and must be skipped even though they're spanned.
    expect([...paintRange(new Set(), pickable, 1, 6, true)]).toEqual([1, 2, 5, 6]);
  });

  it("works when dragged upward", () => {
    expect([...paintRange(new Set(), pickable, 6, 1, true)]).toEqual([1, 2, 5, 6]);
  });

  it("leaves lines outside the range untouched", () => {
    expect([...paintRange(new Set([6]), pickable, 1, 2, true)].sort()).toEqual([1, 2, 6]);
  });

  it("deselects across the range when dragging from a selected line", () => {
    expect([...paintRange(new Set([1, 2, 5]), pickable, 1, 5, false)]).toEqual([]);
  });

  it("shrinks again when a sweep is dragged back over itself", () => {
    // The regression this guards: painting from the *running* selection instead
    // of the drag's starting snapshot leaves a trail that never clears.
    const base = new Set<number>();
    const wide = paintRange(base, pickable, 1, 6, true);
    expect([...wide]).toEqual([1, 2, 5, 6]);
    const narrowed = paintRange(base, pickable, 1, 2, true);
    expect([...narrowed]).toEqual([1, 2]);
  });

  it("never mutates the base selection", () => {
    const base = new Set([1]);
    paintRange(base, pickable, 1, 6, true);
    expect([...base]).toEqual([1]);
  });
});

describe("windowFloor", () => {
  it("reaches past the first change so it is painted immediately", () => {
    expect(windowFloor(lines("    +"), 10)).toBe(14);
  });

  it("returns zero when there is nothing to reach", () => {
    expect(windowFloor(lines("    "), 10)).toBe(0);
  });
});
