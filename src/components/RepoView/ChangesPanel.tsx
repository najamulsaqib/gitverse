import { useState } from "react";
import { IconButton } from "@/components/shared/IconButton";
import { IcCheck, IcChevron, IcFilter, IcMinus, IcPlus, IcStash, IcUndo } from "@/components/shared/icons";
import { Input } from "@/components/shared/Input";
import { StatusBadge } from "@/components/shared/StatusBadge";
import { useClickOutside } from "@/hooks/useClickOutside";
import { inStaged, inUnstaged, useReposStore } from "@/store/repos";
import { useUiStore } from "@/store/ui";
import type { FileChange } from "@/types";

type FilterMode = "all" | "M" | "A" | "D";

const FILTER_OPTIONS: { mode: FilterMode; label: string }[] = [
  { mode: "all", label: "All changes" },
  { mode: "M", label: "Modified" },
  { mode: "A", label: "Added" },
  { mode: "D", label: "Deleted" },
];

function fileName(p: string) {
  const i = p.lastIndexOf("/");
  return { dir: i >= 0 ? p.slice(0, i + 1) : "", base: i >= 0 ? p.slice(i + 1) : p };
}

/** Small hover-revealed action, the way VS Code surfaces per-row git commands. */
function RowAction({
  title,
  danger,
  onClick,
  children,
}: {
  title: string;
  danger?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <IconButton
      title={title}
      aria-label={title}
      className={`w-5.5 h-5.5 rounded-md flex-none duration-100 ${danger ? "text-text-3 hover:bg-red/15 hover:text-red" : "text-text-3 hover:bg-surface-3 hover:text-text"}`}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      {children}
    </IconButton>
  );
}

interface SectionProps {
  label: string;
  files: FileChange[];
  staged: boolean;
}

function Section({ label, files, staged }: SectionProps) {
  const selFile = useReposStore((s) => s.selFile);
  const selStaged = useReposStore((s) => s.selStaged);
  const selectFile = useReposStore((s) => s.selectFile);
  const stageFile = useReposStore((s) => s.stageFile);
  const unstageFile = useReposStore((s) => s.unstageFile);
  const setStagedFiles = useReposStore((s) => s.setStagedFiles);
  const openFileMenu = useUiStore((s) => s.openFileMenu);
  const openDiscardFile = useUiStore((s) => s.openDiscardFile);

  const [open, setOpen] = useState(true);
  if (!files.length) return null;

  return (
    <div className="flex flex-col">
      <div className="group/sec sticky top-0 z-10 flex items-center gap-1 px-2 py-1.5 bg-[#13111f] border-b border-border-soft">
        <button
          className="flex items-center gap-1 min-w-0 text-[11px] font-semibold uppercase tracking-[0.06em] text-text-3 transition-colors duration-100 hover:text-text-2"
          onClick={() => setOpen((o) => !o)}
          aria-expanded={open}
        >
          <IcChevron s={11} className={`transition-transform duration-150 ${open ? "" : "-rotate-90"}`} />
          {label}
        </button>
        <span className="text-[11px] font-mono text-text-3 bg-surface-3 rounded-full px-1.5">{files.length}</span>
        <span className="ml-auto flex items-center gap-0.5 opacity-0 group-hover/sec:opacity-100 transition-opacity duration-100">
          <RowAction
            title={staged ? "Unstage all changes" : "Stage all changes"}
            onClick={() => setStagedFiles(files.map((f) => f.path), !staged)}
          >
            {staged ? <IcMinus s={13} /> : <IcPlus s={13} />}
          </RowAction>
        </span>
      </div>

      {open &&
        files.map((f) => {
          const { dir, base } = fileName(f.path);
          const active = selFile === f.path && selStaged === staged;
          return (
            <div
              key={f.path}
              className={`group/row relative flex items-center gap-1.5 pl-3 pr-2 py-1.5 cursor-pointer transition-colors duration-150 ${active ? "bg-indigo/13" : "hover:bg-surface-2"}`}
              onClick={() => selectFile(f.path, staged)}
              onContextMenu={(e) => {
                e.preventDefault();
                selectFile(f.path, staged);
                openFileMenu(f.path, e.clientX, e.clientY);
              }}
            >
              {active && (
                <span
                  className="absolute left-0 inset-y-0 w-0.75"
                  style={{ background: "#7b72e8", boxShadow: "0 0 12px 1.5px #7b72e8" }}
                />
              )}
              <span className="flex-1 min-w-0 text-[12.5px] whitespace-nowrap overflow-hidden text-ellipsis [direction:rtl] text-left">
                <span className="text-text-3">{dir}</span>
                {base}
              </span>
              {f.conflicted && (
                <span
                  className="flex-none text-[10px] font-semibold uppercase tracking-wider text-red bg-red/12 px-1.5 py-0.5 rounded-full"
                  title="Unresolved merge conflict — stage the file to mark it resolved"
                >
                  Conflict
                </span>
              )}
              <span className="flex items-center gap-0.5 opacity-0 group-hover/row:opacity-100 transition-opacity duration-100">
                {staged ? (
                  <RowAction title="Unstage changes" onClick={() => unstageFile(f.path)}>
                    <IcMinus s={13} />
                  </RowAction>
                ) : (
                  <>
                    <RowAction title="Discard changes" danger onClick={() => openDiscardFile(f.path)}>
                      <IcUndo s={12.5} />
                    </RowAction>
                    <RowAction title="Stage changes" onClick={() => stageFile(f.path)}>
                      <IcPlus s={13} />
                    </RowAction>
                  </>
                )}
              </span>
              <StatusBadge status={f.status} />
            </div>
          );
        })}
    </div>
  );
}

export function ChangesPanel() {
  const repoId = useReposStore((s) => s.repoId);
  const files = useReposStore((s) => s.filesByRepo[repoId]) ?? [];
  const filter = useReposStore((s) => s.filter);
  const setFilter = useReposStore((s) => s.setFilter);
  const openStashModal = useUiStore((s) => s.openStashModal);

  const [mode, setMode] = useState<FilterMode>("all");
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useClickOutside<HTMLDivElement>(() => setMenuOpen(false));

  const shown = files.filter(
    (f) => (mode === "all" || f.status === mode) && f.path.toLowerCase().includes(filter.toLowerCase()),
  );
  // A file can appear in both sections — partially staged, or a staged deletion
  // alongside the untracked file that replaced it. Each row is one real diff.
  const stagedFiles = shown.filter(inStaged);
  const unstagedFiles = shown.filter(inUnstaged);

  return (
    <>
      <div className="flex items-center gap-2 px-3 py-2.25 border-b border-border-soft">
        <div ref={menuRef} className="relative">
          <button
            className={`flex items-center gap-px p-1 rounded-md transition-colors duration-100 hover:bg-surface-2 ${mode !== "all" ? "text-indigo-light" : "text-text-3 hover:text-text-2"
              }`}
            title="Filter by status"
            onClick={() => setMenuOpen((o) => !o)}
            aria-expanded={menuOpen}
          >
            <IcFilter s={13} />
            <IcChevron s={11} />
          </button>
          {menuOpen && (
            <div className="absolute top-[calc(100%+6px)] left-0 z-40 w-44 bg-surface border border-border rounded-xl shadow-[0_24px_60px_-18px_rgba(0,0,0,0.7)] overflow-hidden animate-pop p-1.5">
              {FILTER_OPTIONS.map((o) => (
                <button
                  key={o.mode}
                  className={`flex items-center gap-2.25 w-full px-2.5 py-1.75 rounded-lg text-[12.5px] text-text-2 transition-colors duration-100 hover:bg-surface-2 hover:text-text ${mode === o.mode ? "text-text bg-indigo/10" : ""
                    }`}
                  onClick={() => {
                    setMode(o.mode);
                    setMenuOpen(false);
                  }}
                >
                  <span className="flex-1 text-left">{o.label}</span>
                  {mode === o.mode && <IcCheck s={13} className="text-teal flex-none" />}
                </button>
              ))}
            </div>
          )}
        </div>
        <Input
          inputSize="sm"
          surface="surface"
          className="flex-1"
          placeholder="Filter changed files"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <button
          className="flex-none flex items-center justify-center p-1.5 rounded-md text-text-3 transition-colors duration-100 hover:bg-surface-2 hover:text-text-2"
          title="Stash all changes"
          onClick={openStashModal}
        >
          <IcStash s={14} />
        </button>
      </div>

      <div className="flex-1 overflow-auto">
        <Section label="Staged Changes" files={stagedFiles} staged />
        <Section label="Changes" files={unstagedFiles} staged={false} />
      </div>
    </>
  );
}
