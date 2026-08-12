import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DiffView, type DiffStaging } from "@/components/RepoView/DiffView";
import type { DiffLine, DiffLineType } from "@/types";

/** Build a diff from a terse spec: "@" hunk, " " context, "+" add, "-" del. */
function lines(spec: string): DiffLine[] {
  const kind: Record<string, DiffLineType> = { "@": "hunk", " ": "ctx", "+": "add", "-": "del" };
  return [...spec].map((c, i) => ({ t: kind[c], i, n: `${c}${i}`, ...(c === "@" ? { a: "@@ -1 +1 @@" } : {}) }));
}

const onApply = vi.fn(() => Promise.resolve(true));

function mount(spec: string, staging: Partial<DiffStaging> = {}) {
  return render(
    <DiffView
      path="src/thing.ts"
      status="M"
      add={1}
      del={1}
      diff={lines(spec)}
      staging={{ staged: false, selectable: true, reason: "", full: true, hash: "h1", onApply, ...staging }}
    />,
  );
}

beforeEach(() => onApply.mockClear());

describe("header", () => {
  it("labels which side of the index is on screen", () => {
    mount(" -+ ", { staged: true });
    expect(screen.getByText("Staged")).toBeInTheDocument();
  });

  it("counts the lines actually shown, not the file's totals", () => {
    // `add`/`del` from status sum both sides of the index, which double-counts a
    // partially staged file; the header must reflect this diff alone.
    mount(" ++-  ");
    expect(screen.getByText("+2")).toBeInTheDocument();
    expect(screen.getByText("−1")).toBeInTheDocument();
  });
});

describe("block actions", () => {
  it("offers stage and revert on the unstaged side", () => {
    mount(" -+ ");
    expect(screen.getByRole("button", { name: "Stage block" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Revert block" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Unstage block" })).not.toBeInTheDocument();
  });

  it("offers only unstage on the staged side", () => {
    mount(" -+ ", { staged: true });
    expect(screen.getByRole("button", { name: "Unstage block" })).toBeInTheDocument();
    // Reverting from the staged side needs index and worktree to agree, so it is
    // deliberately not offered — unstage first, then revert.
    expect(screen.queryByRole("button", { name: "Revert block" })).not.toBeInTheDocument();
  });

  it("gives each run of changes its own controls", () => {
    mount(" -+  -+ ");
    expect(screen.getAllByRole("button", { name: "Stage block" })).toHaveLength(2);
  });

  it("stages exactly the lines of the block that was clicked", async () => {
    mount(" -+  -+ ");
    await userEvent.click(screen.getAllByRole("button", { name: "Stage block" })[1]);
    expect(onApply).toHaveBeenCalledWith([5, 6], "stage");
  });

  it("confirms before reverting rather than acting immediately", async () => {
    mount(" -+ ");
    await userEvent.click(screen.getByRole("button", { name: "Revert block" }));
    expect(onApply).not.toHaveBeenCalled();
    expect(screen.getByText(/Revert these changes\?/i)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /Revert changes/i }));
    expect(onApply).toHaveBeenCalledWith([1, 2], "discard");
  });

  it("does nothing when the confirmation is cancelled", async () => {
    mount(" -+ ");
    await userEvent.click(screen.getByRole("button", { name: "Revert block" }));
    await userEvent.click(screen.getByRole("button", { name: /Cancel/i }));
    expect(onApply).not.toHaveBeenCalled();
  });
});

describe("files that cannot be staged by line", () => {
  it("explains a binary file instead of offering controls", () => {
    mount(" ", { selectable: false, reason: "binary" });
    expect(screen.getByText(/Binary file/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Stage block" })).not.toBeInTheDocument();
  });

  it("explains an unresolved conflict", () => {
    mount("", { selectable: false, reason: "conflict" });
    expect(screen.getByText(/merge conflict/i)).toBeInTheDocument();
  });

  it("says so when a change carries no content at all", () => {
    // A chmod produces an empty diff; without this the panel is just blank.
    mount("");
    expect(screen.getByText(/only the file's mode or permissions differ/i)).toBeInTheDocument();
  });
});

describe("hunk headers", () => {
  it("hides them when the whole file is on screen", () => {
    mount("@ -+ ", { full: true });
    expect(screen.queryByText("@@ -1 +1 @@")).not.toBeInTheDocument();
  });

  it("keeps them when only isolated hunks were fetched", () => {
    mount("@ -+ ", { full: false });
    expect(screen.getByText("@@ -1 +1 @@")).toBeInTheDocument();
  });
});
