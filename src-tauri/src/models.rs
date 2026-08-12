use serde::{Deserialize, Serialize};

/// Live progress for a network git op, emitted as `git-progress` events.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitProgress {
    pub pct: u8,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub name: String,
    pub handle: String,
    pub email: String,
    pub color: String,
    #[serde(default)]
    pub icon: String,
    pub host: String,
    pub key: String,
    pub fp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesData {
    pub profiles: Vec<Profile>,
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub branch: String,
    pub path: String,
    pub remote: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReposData {
    pub repos: Vec<Repo>,
    pub active_id: Option<String>,
}

/// A repo resolved together with its owning profile, ready for the toolbar to
/// render without any client-side joining. `remote` is the boolean "tracks a
/// remote" flag rather than the raw URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoOwnerView {
    pub id: String,
    pub name: String,
    pub remote: bool,
    pub owner_color: String,
    pub owner_label: String,
}

/// What `validate_repo` reports back for the confirmation step.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoCandidate {
    pub name: String,
    pub path: String,
    pub branch: String,
    pub remote: String,
}

// ---- live git data (mirrors src/types/index.ts) ----

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub staged: bool,
    /// The file has changes in *both* the index and the working tree — i.e. it
    /// was staged line-by-line, or edited again after being staged. `staged` is
    /// still true for these; `partial` is what tells the UI there's an unstaged
    /// remainder to show alongside.
    pub partial: bool,
    /// Unmerged — the file carries conflict markers from a merge, rebase or
    /// cherry-pick. Neither `staged` nor `partial` applies until it's resolved.
    pub conflicted: bool,
    pub add: u32,
    pub del: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoStatus {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub upstream: bool,
    pub files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRef {
    pub name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub head: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    pub by: String,
    pub when: String,
    pub add: u32,
    pub del: u32,
    pub files: u32,
    pub lane: u32,
    pub parents: Vec<String>,
    pub refs: Vec<CommitRef>,
    pub flag: bool,
}

/// A single entry in the stash list (`git stash list`). `index` is the volatile
/// `stash@{index}` position — never trusted across operations; the frontend
/// re-lists after every action so it always reflects git's current order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashEntry {
    pub index: u32,
    pub message: String,
    pub branch: String,
    pub when: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub current: bool,
    pub remote: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFileChange {
    pub path: String,
    pub status: String,
    pub add: u32,
    pub del: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub t: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<String>,
    /// Position of this line in the file's diff. Line-level staging addresses
    /// lines by this index: the frontend sends back the ones the user picked and
    /// `git_apply_lines` re-parses the same diff to resolve them.
    pub i: u32,
    /// Line number on the old (pre-image) side — absent for added lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old: Option<u32>,
    /// Line number on the new (post-image) side — absent for deleted lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new: Option<u32>,
    /// This line was followed by `\ No newline at end of file`. Dropping the
    /// marker when rebuilding a partial patch silently corrupts the file, so it
    /// rides along with the line that owns it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nonl: bool,
}

/// One file's diff plus whether it supports line-level staging. Binary files,
/// renames and mode-only changes have nothing meaningful to select, so the UI
/// falls back to whole-file staging for them.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub lines: Vec<DiffLine>,
    pub selectable: bool,
    /// Why it isn't selectable — `"binary"`, `"rename"` or `""`.
    pub reason: String,
    /// The diff spans the whole file. False when it fell back to isolated hunks
    /// because the file was too large to show in full.
    pub full: bool,
    /// Identifies this exact diff. Handed back to `git_apply_lines`, which
    /// refuses to act if the file has moved on since — line indices from a stale
    /// diff would otherwise still apply cleanly, just to the wrong lines.
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyInfo {
    pub name: String,
    pub key_type: String,
    pub public_key: String,
    pub comment: String,
    pub fingerprint: String,
}
