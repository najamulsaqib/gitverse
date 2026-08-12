// Shared types for GitVerse — mirrors the eventual Rust models in
// src-tauri/src/models.rs (camelCase on both sides via serde rename_all).

export interface Account {
  id: string;
  label: string;
  kind: string;
  name: string;
  handle: string;
  email: string;
  color: string;
  icon: string;
  host: string;
  key: string;
  fp: string;
}

export interface SshKeyInfo {
  name: string;
  keyType: string;
  publicKey: string;
  comment: string;
  fingerprint: string;
}

export interface ProfilesData {
  profiles: Account[];
  activeId: string | null;
}

export interface Repo {
  id: string;
  name: string;
  owner: string;
  branch: string;
  path: string;
  remote: string;
}

export interface ReposData {
  repos: Repo[];
  activeId: string | null;
}

/** A repo resolved with its owning profile, computed by the `repo_view` command
 * so the toolbar renders it without joining repos to accounts on the client.
 * `remote` is the "tracks a remote" flag, not the raw URL. */
export interface RepoOwnerView {
  id: string;
  name: string;
  remote: boolean;
  ownerColor: string;
  ownerLabel: string;
}

/** Details reported by `validate_repo` for the add-repo confirmation step. */
export interface RepoCandidate {
  name: string;
  path: string;
  branch: string;
  remote: string;
}

export interface Branch {
  name: string;
  current: boolean;
  remote: boolean;
}

export interface SyncState {
  ahead: number;
  behind: number;
  /** Whether the branch tracks an upstream — false means nothing is pushed yet. */
  upstream: boolean;
  lastFetch: string;
}

/** Whether the active identity can reach a repo's remote. */
export type AccessState = "ok" | "denied" | "unknown";

export type FileStatus = "M" | "A" | "D";

export interface FileChange {
  path: string;
  status: FileStatus;
  staged: boolean;
  /** Changed in both the index and the working tree — staged line-by-line, or
   * edited again after staging. `staged` is still true; `partial` is what tells
   * the UI there's an unstaged remainder to offer alongside. */
  partial: boolean;
  /** Unmerged — the file carries conflict markers from a merge, rebase or
   * cherry-pick. `staged` and `partial` are both false until it's resolved. */
  conflicted: boolean;
  add: number;
  del: number;
}

export type DiffLineType = "hunk" | "ctx" | "add" | "del";

export interface DiffLine {
  t: DiffLineType;
  n?: string;
  a?: string;
  /** Position in the file's diff. Line-level staging addresses lines by this. */
  i: number;
  /** Line number on the old side — absent for added lines. */
  old?: number;
  /** Line number on the new side — absent for deleted lines. */
  new?: number;
  /** Followed by `\ No newline at end of file`. */
  nonl?: boolean;
}

export type ApplyMode = "stage" | "unstage" | "discard";

/** One file's diff plus whether its lines can be staged individually. */
export interface FileDiff {
  lines: DiffLine[];
  /** False for binary files, renames and mode-only changes — the UI falls back
   * to whole-file staging for those. */
  selectable: boolean;
  /** Why it isn't selectable: `"binary"`, `"rename"` or `""`. */
  reason: string;
  /** The diff spans the whole file. False when it fell back to isolated hunks
   * because the file was too large to render in full. */
  full: boolean;
  /** Fingerprint of this exact diff, handed back on apply so a selection made
   * against a stale diff is rejected instead of hitting the wrong lines. */
  hash: string;
}

export interface CommitRef {
  name: string;
  head?: boolean;
}

export interface CommitFileChange {
  path: string;
  status: FileStatus;
  add: number;
  del: number;
}

/** A single `git stash` entry. `index` is the volatile `stash@{index}` position;
 * the store re-lists after every action so it always matches git's order. */
export interface StashEntry {
  index: number;
  message: string;
  branch: string;
  when: string;
}

export interface Commit {
  hash: string;
  subject: string;
  by: string;
  when: string;
  add: number;
  del: number;
  files: number;
  lane: number;
  parents: string[];
  refs?: CommitRef[];
  flag?: boolean;
  changes?: CommitFileChange[];
}

export type SyncPhase = "idle" | "fetching" | "pushing" | "pulling";

/** Live progress for a network git op (mirrors Rust `GitProgress`). */
export interface GitProgress {
  pct: number;
  text: string;
}

export interface ToastMessage {
  id: number;
  title: string;
  sub?: string;
  color?: string;
}
