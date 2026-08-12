import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ChangesPanel } from "@/components/RepoView/ChangesPanel";
import { useReposStore } from "@/store/repos";
import type { FileChange } from "@/types";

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

const actions = {
  selectFile: vi.fn(),
  stageFile: vi.fn(),
  unstageFile: vi.fn(),
  setStagedFiles: vi.fn(),
};

function mount(files: FileChange[], filter = "") {
  useReposStore.setState({
    repoId: "r",
    filesByRepo: { r: files },
    filter,
    selFile: null,
    selStaged: false,
    ...actions,
  });
  return render(<ChangesPanel />);
}

/** A whole section, found via its collapse toggle. A string `name` matches the
 * accessible name in full, which matters here: "Changes" is also a substring of
 * "Staged Changes" and of "Stage all changes". */
const section = (label: string) =>
  screen.getByRole("button", { name: label }).closest("div")!.parentElement!;

beforeEach(() => {
  Object.values(actions).forEach((fn) => fn.mockReset());
});

describe("sections", () => {
  it("splits files into Staged Changes and Changes", () => {
    mount([file({ path: "staged.txt", staged: true }), file({ path: "loose.txt" })]);
    expect(screen.getByText(/Staged Changes/i)).toBeInTheDocument();
    expect(screen.getByText(/^Changes$/i)).toBeInTheDocument();
    expect(screen.getByText("staged.txt")).toBeInTheDocument();
    expect(screen.getByText("loose.txt")).toBeInTheDocument();
  });

  it("hides a section that has no files", () => {
    mount([file({ path: "loose.txt" })]);
    expect(screen.queryByText(/Staged Changes/i)).not.toBeInTheDocument();
  });

  it("lists a partially staged file under both sections", () => {
    mount([file({ path: "p.txt", staged: true, partial: true })]);
    // One row per side, so the same name appears twice.
    expect(screen.getAllByText("p.txt")).toHaveLength(2);
  });

  it("marks a conflicted file", () => {
    mount([file({ path: "c.txt", conflicted: true })]);
    expect(screen.getByText(/conflict/i)).toBeInTheDocument();
  });
});

describe("row actions", () => {
  it("selects a row with the side of the section it sits in", async () => {
    mount([file({ path: "p.txt", staged: true, partial: true })]);
    const rows = screen.getAllByText("p.txt");

    await userEvent.click(rows[0]);
    expect(actions.selectFile).toHaveBeenLastCalledWith("p.txt", true);

    await userEvent.click(rows[1]);
    expect(actions.selectFile).toHaveBeenLastCalledWith("p.txt", false);
  });

  it("stages from the Changes section", async () => {
    mount([file({ path: "loose.txt" })]);
    await userEvent.click(screen.getByRole("button", { name: "Stage changes" }));
    expect(actions.stageFile).toHaveBeenCalledWith("loose.txt");
  });

  it("unstages from the Staged Changes section", async () => {
    mount([file({ path: "s.txt", staged: true })]);
    await userEvent.click(screen.getByRole("button", { name: "Unstage changes" }));
    expect(actions.unstageFile).toHaveBeenCalledWith("s.txt");
  });

  it("offers no discard for staged rows", () => {
    mount([file({ path: "s.txt", staged: true })]);
    expect(screen.queryByRole("button", { name: "Discard changes" })).not.toBeInTheDocument();
  });

  it("does not select the row when a row action is clicked", async () => {
    mount([file({ path: "loose.txt" })]);
    await userEvent.click(screen.getByRole("button", { name: "Stage changes" }));
    expect(actions.selectFile).not.toHaveBeenCalled();
  });
});

describe("section header actions", () => {
  it("stages every row it is showing", async () => {
    mount([file({ path: "a.txt" }), file({ path: "b.txt" })]);
    await userEvent.click(screen.getByRole("button", { name: "Stage all changes" }));
    expect(actions.setStagedFiles).toHaveBeenCalledWith(["a.txt", "b.txt"], true);
  });

  it("stages only the filtered rows, never the whole worktree", async () => {
    // The regression this guards: the header counted the rows on screen but
    // staged everything, so "2" could quietly stage five files.
    mount([file({ path: "keep.txt" }), file({ path: "keep2.txt" }), file({ path: "other.txt" })], "keep");
    await userEvent.click(screen.getByRole("button", { name: "Stage all changes" }));
    expect(actions.setStagedFiles).toHaveBeenCalledWith(["keep.txt", "keep2.txt"], true);
  });

  it("counts only the rows it is showing", () => {
    mount([file({ path: "keep.txt" }), file({ path: "other.txt" })], "keep");
    const changes = section("Changes");
    expect(within(changes).getByText("1")).toBeInTheDocument();
  });

  it("unstages every staged row it is showing", async () => {
    mount([file({ path: "s.txt", staged: true })]);
    await userEvent.click(screen.getByRole("button", { name: "Unstage all changes" }));
    expect(actions.setStagedFiles).toHaveBeenCalledWith(["s.txt"], false);
  });
});
