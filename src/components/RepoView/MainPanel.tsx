import { useEffect, useState } from "react";
import { CommitDetail } from "@/components/RepoView/CommitDetail";
import { DiffView } from "@/components/RepoView/DiffView";
import { RepoEmptyState } from "@/components/RepoView/RepoEmptyState";
import { StashDetail } from "@/components/RepoView/StashDetail";
import { gitDiff } from "@/hooks/useGit";
import { useProfilesStore } from "@/store/profiles";
import { inStaged, inUnstaged, useReposStore } from "@/store/repos";
import { useUiStore } from "@/store/ui";
import type { ApplyMode, FileDiff } from "@/types";

export function MainPanel() {
  const tab = useUiStore((s) => s.tab);
  const stashView = useUiStore((s) => s.stashView);
  const closeStashView = useUiStore((s) => s.closeStashView);
  const accounts = useProfilesStore((s) => s.accounts);
  const repos = useReposStore((s) => s.repos);
  const repoId = useReposStore((s) => s.repoId);
  const files = useReposStore((s) => s.filesByRepo[repoId]) ?? [];
  const selectedFile = useReposStore((s) => s.selFile);
  const history = useReposStore((s) => s.historyByRepo[repoId]) ?? [];
  const selectedCommit = useReposStore((s) => s.selCommit);
  const stashes = useReposStore((s) => s.stashesByRepo[repoId]) ?? [];

  // Which section the row was clicked in decides the side — a partially staged
  // file is listed under both, so the path alone doesn't say which diff to show.
  const staged = useReposStore((s) => s.selStaged);
  const applyLines = useReposStore((s) => s.applyLines);

  const repo = repos.find((r) => r.id === repoId);
  // Match the side too, not just the path: git reports a staged deletion and
  // the untracked file that replaced it as two entries sharing one path, and
  // picking the wrong one labels added content as "Deleted".
  const inSide = staged ? inStaged : inUnstaged;
  const f = files.find((x) => x.path === selectedFile && inSide(x)) ?? files.find(inSide) ?? files[0];

  // Identifies what's on screen: one file, on one side of the index.
  const target = f ? `${f.path}\0${staged}` : "";

  // Tagged with the target it was fetched for, because a fetch is async and the
  // selection can move while one is in flight.
  const [held, setHeld] = useState<{ target: string; fd: FileDiff } | null>(null);
  useEffect(() => {
    if (tab !== "changes" || !repo || !f) {
      setHeld(null);
      return;
    }
    let alive = true;
    // Refetched on every status change, because moving lines between the index
    // and the working tree leaves the file's total +/- counts untouched — there
    // is no cheaper signal that the diff went stale.
    gitDiff(repo.path, f.path, staged)
      // Hold onto the previous object when the same target came back unchanged,
      // so a background refresh doesn't wipe a selection still being built.
      .then(
        (d) =>
          alive &&
          setHeld((prev) => (prev?.target === target && prev.fd.hash === d.hash ? prev : { target, fd: d })),
      )
      .catch(() => alive && setHeld(null));
    return () => {
      alive = false;
    };
  }, [tab, repo?.path, target, files]);

  // Never show one target's diff under another's heading. Rendering a stale diff
  // for the frame between selecting and fetching would put the wrong content
  // under the wrong label — and would make the viewer scroll to a change that
  // belongs to the file you just navigated away from.
  const diff = held?.target === target ? held.fd : null;

  if (!repo) return null;

  // A stash opened from the toolbar takes over the panel regardless of the tab.
  if (stashView != null) {
    const s = stashes.find((x) => x.index === stashView);
    if (s) return <StashDetail key={s.index} stash={s} repoPath={repo.path} onClose={closeStashView} />;
  }

  if (tab === "history") {
    const c = history.find((x) => x.hash === selectedCommit) ?? history[0];
    if (!c) {
      return (
        <RepoEmptyState title="No commits yet" subtitle="This repository has no commit history." repoPath={repo.path} />
      );
    }
    const a = accounts.find((x) => x.id === c.by);
    return <CommitDetail key={c.hash} commit={c} account={a} repoPath={repo.path} />;
  }

  if (!f) {
    return (
      <RepoEmptyState title="No local changes" subtitle="Working tree clean." repoPath={repo.path} />
    );
  }

  return (
    <DiffView
      path={f.path}
      status={f.status}
      add={f.add}
      del={f.del}
      diff={diff?.lines ?? []}
      staging={
        !diff
          ? undefined
          : {
              staged,
              selectable: diff.selectable,
              reason: diff.reason,
              full: diff.full,
              hash: diff.hash,
              onApply: (lines: number[], mode: ApplyMode) =>
                applyLines(f.path, staged, lines, mode, diff.hash),
            }
      }
    />
  );
}
