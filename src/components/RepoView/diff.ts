// Pure diff-shaping logic, deliberately kept out of DiffView.
//
// This is the part of the viewer that is easy to get subtly wrong — which lines
// can be picked, where one change block ends and the next begins, what a drag
// across the gutter selects — and none of it needs a DOM to decide. Keeping it
// here means it can be tested directly instead of through rendered markup.

import type { DiffLine } from "@/types";

/** Only added and removed lines can be staged; context and hunk headers can't. */
export const isPickable = (l: DiffLine) => l.t === "add" || l.t === "del";

/** A run of adjacent rows that render together. `block: true` marks a run of
 * consecutive changed lines — the unit the +/↩ actions operate on. */
export interface Segment {
  /** Diff index of the run's first line; stable across re-renders. */
  key: number;
  block: boolean;
  lines: DiffLine[];
}

/**
 * Split the first `count` diff lines into alternating context and change runs.
 *
 * Blocks come from the *content*, never from `@@` headers. With full context the
 * entire file arrives as one giant hunk, so header-based grouping would collapse
 * every change in the file into a single block; and even with git's default
 * context, one hunk routinely holds several unrelated changes that each deserve
 * their own controls.
 *
 * `full` also means the `@@` headers are noise — the surrounding file is already
 * on screen — so they're dropped from the output entirely.
 */
export function segmentDiff(
  lines: DiffLine[],
  count: number,
  full: boolean,
): { segments: Segment[]; firstKey: number } {
  const segments: Segment[] = [];
  for (const l of lines.slice(0, count)) {
    if (full && l.t === "hunk") continue;
    const block = isPickable(l);
    const last = segments[segments.length - 1];
    if (last && last.block === block) last.lines.push(l);
    else segments.push({ key: l.i, block, lines: [l] });
  }
  return { segments, firstKey: segments.find((s) => s.block)?.key ?? -1 };
}

/**
 * Apply a drag or shift-click across `[from, to]` to `base`.
 *
 * `base` is the selection as it was when the drag started, not the running one:
 * recomputing from the original each time is what lets a sweep back over its own
 * range shrink the selection again instead of leaving a painted trail behind.
 */
export function paintRange(
  base: ReadonlySet<number>,
  pickable: number[],
  from: number,
  to: number,
  on: boolean,
): Set<number> {
  const [lo, hi] = from <= to ? [from, to] : [to, from];
  const next = new Set(base);
  for (const i of pickable) {
    if (i < lo || i > hi) continue;
    if (on) next.add(i);
    else next.delete(i);
  }
  return next;
}

/**
 * Where to start painting so the first change is on screen without the reader
 * scrolling through untouched context to reach it. Returns a line count, not an
 * index — the caller renders `[0, n)`.
 */
export function windowFloor(lines: DiffLine[], chunk: number): number {
  const first = lines.findIndex(isPickable);
  return first < 0 ? 0 : first + chunk;
}
