import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/shared/Button";
import { IconButton } from "@/components/shared/IconButton";
import { Modal } from "@/components/shared/Modal";
import { IcMinus, IcPlus, IcUndo, IcX } from "@/components/shared/icons";
import { hl } from "@/components/shared/highlight";
import { isPickable, paintRange, segmentDiff, windowFloor } from "@/components/RepoView/diff";
import type { ApplyMode, DiffLine, FileStatus } from "@/types";

/** Everything the changes tab needs to make a diff's hunks and lines actionable.
 * Absent for the read-only diffs in commit and stash views. */
export interface DiffStaging {
  /** Which side of the index this diff was read from — decided by the section
   * the file was clicked in, so the diff itself offers no switch. */
  staged: boolean;
  /** False for binary files and renames — whole-file staging only. */
  selectable: boolean;
  reason: string;
  /** The diff spans the whole file rather than isolated hunks. */
  full: boolean;
  /** Identity of the rendered diff. When it changes, line indices have moved
   * and any in-flight selection is void. */
  hash: string;
  onApply: (lines: number[], mode: ApplyMode) => Promise<boolean>;
}

interface DiffViewProps {
  path: string;
  status: FileStatus;
  add: number;
  del: number;
  diff: DiffLine[];
  staging?: DiffStaging;
}

function fileName(p: string) {
  const i = p.lastIndexOf("/");
  return { dir: i >= 0 ? p.slice(0, i + 1) : "", base: i >= 0 ? p.slice(i + 1) : p };
}

/**
 * Render diffs in chunks instead of all at once — a large diff would freeze
 * the DOM. We paint CHUNK rows immediately and append another CHUNK each time the
 * bottom sentinel scrolls into view (à la GitHub Desktop), so files of any size
 * stay responsive.
 */
const CHUNK = 500;

/**
 * Progressively grow `count` toward `total` as `sentinel` scrolls into view.
 *
 * The window resets *during render* rather than in an effect. Resetting in an
 * effect would let one frame commit with the previous file's window, and the
 * first change — which callers size `floor` to include — would be missing from
 * the DOM at the exact moment the view is trying to position itself on it.
 */
function useProgressiveCount(total: number, resetKey: unknown, floor = 0) {
  const start = Math.min(total, Math.max(CHUNK, floor));
  const [count, setCount] = useState(start);
  const [seen, setSeen] = useState(resetKey);
  const sentinel = useRef<HTMLDivElement>(null);

  if (seen !== resetKey) {
    setSeen(resetKey);
    setCount(start);
  }

  useEffect(() => {
    if (count >= total) return;
    const el = sentinel.current;
    if (!el) return;
    const io = new IntersectionObserver((entries) => {
      if (entries[0].isIntersecting) setCount((c) => Math.min(c + CHUNK, total));
    });
    io.observe(el);
    return () => io.disconnect();
  }, [count, total]);

  return { count: seen === resetKey ? count : start, sentinel };
}

const GUTTER = "flex-none w-9 text-right pr-1.5 text-[10.5px] text-[#4a4670] select-none tabular-nums";

interface RowProps {
  line: DiffLine;
  selected: boolean;
  live: boolean;
  onDown?: (e: React.MouseEvent, i: number) => void;
  onEnter?: (i: number) => void;
}

function DiffRow({ line, selected, live, onDown, onEnter }: RowProps) {
  if (line.t === "hunk") {
    return (
      <div className="flex items-start min-h-5.25 pr-4.5 bg-indigo/6">
        <span className={GUTTER} />
        <span className={GUTTER} />
        <span className="flex-none w-4" />
        <span className="flex-1 whitespace-pre-wrap wrap-break-word pl-1.5 text-indigo-light opacity-80">{line.a}</span>
      </div>
    );
  }

  const pick = live && isPickable(line);
  const sign = line.t === "add" ? "+" : line.t === "del" ? "-" : "";
  // Spelled out rather than interpolated — Tailwind only sees literal class names.
  const rowBg =
    line.t === "add"
      ? selected
        ? "bg-teal/[0.17]"
        : "bg-teal/[0.07]"
      : line.t === "del"
        ? selected
          ? "bg-red/[0.17]"
          : "bg-red/[0.07]"
        : "";
  const signColor = line.t === "add" ? "text-teal" : line.t === "del" ? "text-red" : "text-[#4a4670]";

  return (
    <div className={`relative flex items-start min-h-5.25 pr-4.5 ${rowBg}`}>
      {selected && <span className="absolute left-0 inset-y-0 w-0.75 bg-indigo" />}
      {/* The number gutter is the drag handle, not the whole row — sweeping it
          must not fight the text selection people use to copy code out. */}
      <span
        className={`flex items-start flex-none select-none ${pick ? "cursor-pointer" : ""}`}
        onMouseDown={pick ? (e) => onDown?.(e, line.i) : undefined}
        onMouseEnter={pick ? () => onEnter?.(line.i) : undefined}
      >
        <span className={GUTTER}>{line.old ?? ""}</span>
        <span className={GUTTER}>{line.new ?? ""}</span>
        <span className={`flex-none w-4 text-center text-[11px] font-semibold ${signColor}`}>{sign}</span>
      </span>
      <span
        className="flex-1 whitespace-pre-wrap wrap-break-word pl-1.5 text-text-2"
        dangerouslySetInnerHTML={{ __html: hl(line.n ?? "") }}
      />
    </div>
  );
}

/** One of the floating per-hunk commands, in the shape VS Code puts them: an
 * icon-only button that appears when the block is hovered. */
function HunkAction({
  title,
  danger,
  onClick,
  disabled,
  children,
}: {
  title: string;
  danger?: boolean;
  onClick: () => void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <IconButton
      title={title}
      aria-label={title}
      disabled={disabled}
      className={`w-6 h-6 rounded-md duration-100 disabled:opacity-40 ${danger ? "text-text-2 hover:bg-red/18 hover:text-red" : "text-text-2 hover:bg-indigo/25 hover:text-text"}`}
      onClick={onClick}
    >
      {children}
    </IconButton>
  );
}

export function DiffView({ path, status, add, del, diff, staging }: DiffViewProps) {
  const { dir, base } = fileName(path);
  const live = !!staging?.selectable;
  const staged = !!staging?.staged;
  const full = !!staging?.full;

  // With the whole file on screen the first change can sit well past the first
  // chunk, so paint enough to reach it rather than making the user scroll
  // through untouched context to find anything.
  const { count, sentinel } = useProgressiveCount(
    diff.length,
    `${path}\0${staged}\0${staging?.hash ?? ""}`,
    useMemo(() => windowFloor(diff, CHUNK), [diff]),
  );
  const [sel, setSel] = useState<ReadonlySet<number>>(() => new Set());
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<number[] | null>(null);
  // Snapshot the selection when a drag starts so sweeping back over the range
  // shrinks it again instead of leaving a painted trail.
  const drag = useRef<{ from: number; on: boolean; base: ReadonlySet<number> } | null>(null);
  const [anchor, setAnchor] = useState<number | null>(null);

  // Any change to the diff invalidates every index in it. Keyed on the hash
  // rather than the array so a background refresh that found nothing new leaves
  // an in-progress selection alone.
  const hash = staging?.hash;
  useEffect(() => {
    setSel(new Set());
    setAnchor(null);
  }, [hash]);

  /** Pickable line indices, in render order. */
  const pickable = useMemo(() => diff.filter(isPickable).map((l) => l.i), [diff]);

  const { segments, firstKey } = useMemo(() => segmentDiff(diff, count, full), [diff, count, full]);

  // Open the file already looking at its first change, the way VS Code does.
  //
  // This sets scrollTop directly in a layout effect rather than calling
  // scrollIntoView from a normal effect: it lands before the browser paints, so
  // there is no visible travel from the top of the file — the view is simply
  // already there. No dependency array, because the refs become available on
  // whichever render finally has both the container and a change block in the
  // DOM; the ref guard makes every later render a no-op.
  const scrollBox = useRef<HTMLDivElement>(null);
  const firstBlock = useRef<HTMLDivElement>(null);
  const placed = useRef("");
  const placeKey = `${path}\0${staged}`;
  useLayoutEffect(() => {
    if (placed.current === placeKey) return;
    const box = scrollBox.current;
    const el = firstBlock.current;
    // Height of 0 means layout hasn't settled — retry on the next render rather
    // than spend the one-shot guard on a position measured against nothing.
    if (!box || !el || !box.clientHeight) return;
    placed.current = placeKey;
    // Measured, not offsetTop — the block's offsetParent isn't the scroller.
    const top = el.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop;
    box.scrollTop = Math.max(0, top - box.clientHeight / 3);
  });

  const paint = useCallback(
    (base: ReadonlySet<number>, from: number, to: number, on: boolean) =>
      setSel(paintRange(base, pickable, from, to, on)),
    [pickable],
  );

  const onDown = useCallback(
    (e: React.MouseEvent, i: number) => {
      e.preventDefault(); // don't start a text selection while sweeping rows
      if (e.shiftKey && anchor !== null) {
        paint(sel, anchor, i, true);
        return;
      }
      const on = !sel.has(i);
      drag.current = { from: i, on, base: sel };
      setAnchor(i);
      paint(sel, i, i, on);
    },
    [anchor, paint, sel],
  );

  const onEnter = useCallback(
    (i: number) => {
      const d = drag.current;
      if (d) paint(d.base, d.from, i, d.on);
    },
    [paint],
  );

  useEffect(() => {
    const up = () => {
      drag.current = null;
    };
    window.addEventListener("mouseup", up);
    return () => window.removeEventListener("mouseup", up);
  }, []);

  const run = useCallback(
    async (lines: number[], mode: ApplyMode) => {
      if (!staging || !lines.length || busy) return;
      setBusy(true);
      const ok = await staging.onApply(lines, mode);
      setBusy(false);
      if (ok) setSel(new Set());
    },
    [busy, staging],
  );

  // Show the counts for the side actually on screen — `add`/`del` from status
  // sum both sides, which double-counts a partially staged file.
  const shownAdd = staging ? diff.filter((l) => l.t === "add").length : add;
  const shownDel = staging ? diff.filter((l) => l.t === "del").length : del;
  const picked = [...sel];

  return (
    <div className="flex-1 flex flex-col min-h-0">
      <div className="flex items-center gap-3 px-4.5 py-3 border-b border-border-soft bg-[#13111f] flex-none">
        <div className="text-[13px] font-mono text-text-2 min-w-0 truncate">
          <span className="text-text-3">{dir}</span>
          <strong className="text-text font-semibold">{base}</strong>
        </div>
        {staging && (
          <span
            className={`flex-none text-[10.5px] font-semibold uppercase tracking-wider px-2 py-0.5 rounded-full ${staged ? "text-teal bg-teal/12" : "text-text-3 bg-surface-3"}`}
          >
            {staged ? "Staged" : "Changes"}
          </span>
        )}
        <div className="ml-auto flex items-center gap-3 font-mono text-[12px] flex-none">
          <span className="text-teal">+{shownAdd}</span>
          <span className="text-red">−{shownDel}</span>
          <span className="font-sans text-[11px] text-text-3 border border-border px-2.25 py-0.5 rounded-full">
            {status === "A" ? "Added" : status === "D" ? "Deleted" : "Modified"}
          </span>
        </div>
      </div>

      {staging && !staging.selectable && (
        <div className="flex-none px-4.5 py-2 border-b border-border-soft text-[11.5px] text-text-3 bg-surface/40">
          {staging.reason === "binary"
            ? "Binary file — stage or discard it as a whole from the changes list."
            : staging.reason === "conflict"
              ? "Unresolved merge conflict — resolve the markers in your editor, then stage the file to mark it resolved."
              : "Renamed file — stage or discard it as a whole from the changes list."}
        </div>
      )}

      {picked.length > 0 && (
        <div className="flex items-center gap-2.5 px-4.5 py-2 border-b border-border-soft bg-indigo/8 flex-none animate-pop">
          <span className="text-[12px] text-text-2 font-medium">
            {picked.length} line{picked.length !== 1 ? "s" : ""} selected
          </span>
          <div className="ml-auto flex items-center gap-2">
            {staged ? (
              <Button className="px-3 py-1.25 rounded-lg text-[12px]" disabled={busy} onClick={() => run(picked, "unstage")}>
                Unstage lines
              </Button>
            ) : (
              <>
                <Button className="px-3 py-1.25 rounded-lg text-[12px]" disabled={busy} onClick={() => run(picked, "stage")}>
                  Stage lines
                </Button>
                <button
                  className="px-3 py-1.25 rounded-lg text-[12px] font-semibold text-red transition-colors duration-100 hover:bg-red/12 disabled:opacity-50"
                  disabled={busy}
                  onClick={() => setConfirm(picked)}
                >
                  Revert
                </button>
              </>
            )}
            <button
              className="px-2.5 py-1.25 rounded-lg text-[12px] font-semibold text-text-3 transition-colors duration-100 hover:bg-surface-2 hover:text-text-2"
              onClick={() => setSel(new Set())}
            >
              Clear
            </button>
          </div>
        </div>
      )}

      <div ref={scrollBox} className="flex-1 overflow-auto font-mono text-[12.5px] leading-[1.7] py-2 select-text">
        {/* A permission or mode change has no content to show. Only say so once
            the diff has actually loaded — `staging` is absent until then. */}
        {staging && !diff.length && (
          <div className="font-sans text-[12.5px] text-text-3 text-center px-6 py-10">
            No textual changes — only the file's mode or permissions differ.
          </div>
        )}
        {segments.map((s) => {
          const rows = s.lines.map((l) => (
            <DiffRow key={l.i} line={l} selected={sel.has(l.i)} live={live} onDown={onDown} onEnter={onEnter} />
          ));
          if (!s.block) return <div key={s.key}>{rows}</div>;

          const lines = s.lines.map((l) => l.i);
          return (
            <div key={s.key} ref={s.key === firstKey ? firstBlock : undefined} className="group/blk relative">
              {live && (
                <div className="absolute right-4.5 -top-3 z-10 hidden group-hover/blk:flex items-center gap-0.5 p-0.5 rounded-lg bg-surface border border-border shadow-[0_8px_24px_-10px_rgba(0,0,0,0.8)]">
                  {staged ? (
                    <HunkAction title="Unstage block" disabled={busy} onClick={() => run(lines, "unstage")}>
                      <IcMinus s={14} />
                    </HunkAction>
                  ) : (
                    <>
                      <HunkAction title="Revert block" danger disabled={busy} onClick={() => setConfirm(lines)}>
                        <IcUndo s={13} />
                      </HunkAction>
                      <HunkAction title="Stage block" disabled={busy} onClick={() => run(lines, "stage")}>
                        <IcPlus s={14} />
                      </HunkAction>
                    </>
                  )}
                </div>
              )}
              {rows}
            </div>
          );
        })}
        {count < diff.length && (
          <div
            ref={sentinel}
            className="font-sans text-[12px] text-text-3 text-center px-4 py-4 mt-1.5 border-t border-border-soft"
          >
            Loading more… {count.toLocaleString()} of {diff.length.toLocaleString()} lines
          </div>
        )}
      </div>

      {confirm && (
        <Modal onClose={() => setConfirm(null)} className="w-100 max-w-[calc(100%-40px)]">
          <div className="relative">
            <IconButton
              className="absolute top-3.5 right-3.5 w-7.5 h-7.5 rounded-lg z-2 text-text-3 hover:bg-surface-2 hover:text-text"
              onClick={() => setConfirm(null)}
            >
              <IcX s={15} />
            </IconButton>
            <div className="pt-6.5 px-7 pb-5 flex flex-col gap-3.5">
              <h2 className="text-[19px] font-semibold tracking-[-0.01em]">Revert these changes?</h2>
              <p className="text-[13px] text-text-2 leading-[1.55] -mt-1">
                {confirm.length} line{confirm.length !== 1 ? "s" : ""} in{" "}
                <code className="font-mono text-[11.5px] text-indigo-light break-all">{base}</code> will be reverted in
                the working tree. This can't be undone.
              </p>
            </div>
          </div>
          <div className="flex items-center justify-end gap-2.25 px-6 py-3.5 border-t border-border-soft bg-[#13111f]">
            <Button variant="ghost" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
            <button
              className="flex items-center gap-1.75 px-4.5 py-2.25 rounded-lg text-[13px] font-semibold text-white bg-linear-to-b from-red to-[#c43d57] transition-all shadow-[0_6px_18px_-8px_rgba(232,80,110,0.6)] hover:brightness-110"
              onClick={() => {
                const lines = confirm;
                setConfirm(null);
                run(lines, "discard");
              }}
            >
              <IcUndo s={14} /> Revert changes
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
