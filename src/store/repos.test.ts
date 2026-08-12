import { beforeEach, describe, expect, it, vi } from "vitest";
import { gitBranches, gitLog, gitStashList, gitStatus } from "@/hooks/useGit";
import { changeRows, inStaged, inUnstaged, useReposStore } from "@/store/repos";
import type { FileChange, Repo } from "@/types";

// Keep the real module and swap only the reads `refresh` performs. Anything not
// overridden falls through to the real wrapper, which hits the rejecting
// transport from setup.ts — so an unmocked call fails loudly instead of hanging.
vi.mock("@/hooks/useGit", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/hooks/useGit")>()),
  gitStatus: vi.fn(),
  gitLog: vi.fn(),
  gitBranches: vi.fn(),
  gitStashList: vi.fn(),
  watchRepo: vi.fn(),
}));

const file = (over: Partial<FileChange> = {}): FileChange => ({
  path: "a.txt",
  status: "M",
  staged: false,
  partial: false,
  conflicted: false,
  add: 1,
  del: 0,
  ...over,
});

const repo: Repo = { id: "r", name: "repo", owner: "", branch: "main", path: "/repo", remote: "" };

/** Point the store at one repo and stage a `git status` result for it. */
function seed(files: FileChange[], selection: { selFile: string | null; selStaged: boolean }) {
  useReposStore.setState({ repos: [repo], repoId: repo.id, ...selection });
  vi.mocked(gitStatus).mockResolvedValue({ branch: "main", ahead: 0, behind: 0, upstream: false, files });
}

beforeEach(() => {
  vi.mocked(gitLog).mockResolvedValue([]);
  vi.mocked(gitBranches).mockResolvedValue([]);
  vi.mocked(gitStashList).mockResolvedValue([]);
  useReposStore.setState({ filesByRepo: {}, selFile: null, selStaged: false, selCommit: null });
});

describe("section membership", () => {
  it("puts an unstaged file only under Changes", () => {
    const f = file();
    expect(inStaged(f)).toBe(false);
    expect(inUnstaged(f)).toBe(true);
  });

  it("puts a fully staged file only under Staged Changes", () => {
    const f = file({ staged: true });
    expect(inStaged(f)).toBe(true);
    expect(inUnstaged(f)).toBe(false);
  });

  it("puts a partially staged file under both", () => {
    // Line-by-line staging leaves content on both sides of the index, and each
    // side is a real diff the user needs to reach.
    const f = file({ staged: true, partial: true });
    expect(inStaged(f)).toBe(true);
    expect(inUnstaged(f)).toBe(true);
  });

  it("keeps a conflicted file out of Staged Changes", () => {
    const f = file({ conflicted: true });
    expect(inStaged(f)).toBe(false);
    expect(inUnstaged(f)).toBe(true);
  });
});

describe("changeRows", () => {
  it("emits one row per side, staged first", () => {
    const rows = changeRows([file({ path: "u.txt" }), file({ path: "s.txt", staged: true })]);
    expect(rows.map((r) => [r.file.path, r.staged])).toEqual([
      ["s.txt", true],
      ["u.txt", false],
    ]);
  });

  it("emits two rows for one partially staged file", () => {
    const rows = changeRows([file({ path: "p.txt", staged: true, partial: true })]);
    expect(rows.map((r) => r.staged)).toEqual([true, false]);
  });

  it("emits two rows when git reports one path twice", () => {
    // Deleting a file and recreating it yields `D  f.txt` plus `?? f.txt` — two
    // status entries sharing a path, describing two different diffs.
    const rows = changeRows([
      file({ path: "f.txt", status: "D", staged: true }),
      file({ path: "f.txt", status: "A" }),
    ]);
    expect(rows.map((r) => [r.file.status, r.staged])).toEqual([
      ["D", true],
      ["A", false],
    ]);
  });
});

describe("refresh keeps the selection sensible", () => {
  it("leaves an still-valid selection alone", async () => {
    seed([file({ path: "a.txt" }), file({ path: "b.txt" })], { selFile: "b.txt", selStaged: false });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().selFile).toBe("b.txt");
    expect(useReposStore.getState().selStaged).toBe(false);
  });

  it("follows a file into Staged Changes when its last change is staged", async () => {
    // The regression this guards: staging a file's final block removed its
    // unstaged row, and the selection jumped to whatever sorted first instead of
    // following the file the user was looking at.
    seed([file({ path: "b.txt", staged: true }), file({ path: "a.txt", staged: true })], {
      selFile: "b.txt",
      selStaged: false,
    });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().selFile).toBe("b.txt");
    expect(useReposStore.getState().selStaged).toBe(true);
  });

  it("keeps the side when a file is listed under both", async () => {
    seed([file({ path: "p.txt", staged: true, partial: true })], { selFile: "p.txt", selStaged: false });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().selStaged).toBe(false);
  });

  it("falls back to the first row when the file is gone entirely", async () => {
    seed([file({ path: "other.txt", staged: true })], { selFile: "vanished.txt", selStaged: false });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().selFile).toBe("other.txt");
    expect(useReposStore.getState().selStaged).toBe(true);
  });

  it("clears the selection when the working tree goes clean", async () => {
    seed([], { selFile: "a.txt", selStaged: false });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().selFile).toBeNull();
  });

  it("stores the files it was given", async () => {
    seed([file({ path: "a.txt" })], { selFile: null, selStaged: false });
    await useReposStore.getState().refresh();
    expect(useReposStore.getState().filesByRepo[repo.id].map((f) => f.path)).toEqual(["a.txt"]);
  });
});
