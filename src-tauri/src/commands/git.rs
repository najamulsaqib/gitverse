use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, FileIdMap};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::models::{
    Branch, Commit, CommitFileChange, CommitRef, DiffLine, FileChange, FileDiff, GitProgress,
    RepoStatus, StashEntry,
};

/// Run a git subcommand in `dir`, returning trimmed stdout. Non-zero exit is an error.
///
/// `core.quotePath=false` forces git to emit paths as raw UTF-8 instead of
/// double-quoting + octal-escaping any non-ASCII bytes (the default). Without it,
/// a file with a unicode name — e.g. a macOS screenshot, whose name contains a
/// narrow no-break space (U+202F) — comes back from `status`/`diff` as a quoted,
/// escaped string. That string is then reused verbatim to stage/stash/diff the
/// file and never matches it on disk, so the file can't be acted on at all.
fn git(dir: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string())
}

/// Like `git`, but hands back raw stdout with nothing trimmed or transcoded.
/// Patch text has to survive byte-for-byte: `git`'s lossy UTF-8 conversion
/// mangles non-UTF-8 content, and its `trim_end` eats trailing whitespace off
/// the last line of a diff. Both silently corrupt a rebuilt patch.
fn git_bytes(dir: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(output.stdout)
}

/// Like `git_bytes`, but returns stdout regardless of exit code — for
/// `diff --no-index`, which exits non-zero by design whenever the files differ.
fn git_bytes_lenient(dir: &str, args: &[&str]) -> Vec<u8> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default()
}

/// Feed a patch to `git apply` on stdin. `extra` selects the target and
/// direction (`--cached`, `--reverse`, `--index`, `--check`).
fn git_apply(dir: &str, patch: &[u8], extra: &[&str]) -> Result<(), String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["apply", "--whitespace=nowarn"])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    child
        .stdin
        .take()
        .ok_or("failed to open git apply stdin")?
        .write_all(patch)
        .map_err(|e| e.to_string())?;

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

fn numstat(dir: &str, cached: bool) -> HashMap<String, (u32, u32)> {
    let mut args = vec!["diff", "--numstat"];
    if cached {
        args.push("--cached");
    }
    let mut map = HashMap::new();
    for line in git(dir, &args).unwrap_or_default().lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 3 {
            let add = parts[0].parse().unwrap_or(0);
            let del = parts[1].parse().unwrap_or(0);
            map.insert(parts[2].to_string(), (add, del));
        }
    }
    map
}

fn map_status(code: char) -> String {
    match code {
        'A' | '?' => "A",
        'D' => "D",
        _ => "M",
    }
    .to_string()
}

fn count_lines(dir: &str, rel: &str) -> u32 {
    std::fs::read_to_string(std::path::Path::new(dir).join(rel))
        .map(|s| s.lines().count() as u32)
        .unwrap_or(0)
}

/// Line-count many (untracked) files in parallel. These are one disk read each,
/// so on a repo with lots of untracked files counting them serially dominates
/// `git_status`. Fan out across a bounded pool keyed by available cores.
fn count_lines_many(dir: &str, rels: &[String]) -> HashMap<String, u32> {
    if rels.is_empty() {
        return HashMap::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(rels.len());
    let chunk = rels.len().div_ceil(workers);
    std::thread::scope(|s| {
        let handles: Vec<_> = rels
            .chunks(chunk)
            .map(|c| {
                s.spawn(move || {
                    c.iter()
                        .map(|r| (r.clone(), count_lines(dir, r)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

#[tauri::command]
pub async fn git_status(path: String) -> Result<RepoStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = path.as_str();

        // These five queries are independent and each spawns a git process that walks
        // the working tree, so running them serially made wall time the *sum* of all
        // five — the main cost on a large/dirty repo. Run them concurrently instead;
        // wall time is now the slowest single call.
        let (branch, ab, staged_stats, unstaged_stats, porcelain) = std::thread::scope(|s| {
            let branch = s.spawn(|| match git(p, &["rev-parse", "--abbrev-ref", "HEAD"]) {
                Ok(b) if b != "HEAD" => b,
                _ => "detached".to_string(),
            });
            let ab = s.spawn(|| git(p, &["rev-list", "--left-right", "--count", "@{u}...HEAD"]));
            let staged = s.spawn(|| numstat(p, true));
            let unstaged = s.spawn(|| numstat(p, false));
            let porcelain = s.spawn(|| git(p, &["status", "--porcelain=v1", "-z", "-uall"]));
            (
                branch.join().unwrap_or_else(|_| "detached".to_string()),
                ab.join()
                    .unwrap_or_else(|_| Err("rev-list thread panicked".into())),
                staged.join().unwrap_or_default(),
                unstaged.join().unwrap_or_default(),
                porcelain
                    .join()
                    .unwrap_or_else(|_| Err("status thread panicked".into())),
            )
        });

        let (ahead, behind, upstream) = match ab {
            Ok(s) => {
                let mut it = s.split_whitespace();
                let behind = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let ahead = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                (ahead, behind, true)
            }
            Err(_) => (0, 0, false),
        };

        let porcelain = porcelain?;

        // First pass: parse entries, deferring untracked line-counts so they can be
        // computed in one parallel batch rather than one blocking disk read per file.
        struct Entry {
            rel: String,
            code: char,
            staged: bool,
            partial: bool,
            conflicted: bool,
            untracked: bool,
        }
        let mut entries = Vec::new();
        let mut untracked_rels = Vec::new();
        // `-z` makes each record NUL-terminated and the path fully literal (no
        // quoting/escaping, ever — including spaces, quotes, and unicode). Record
        // form is `XY <path>`; a rename/copy emits the original path as the *next*
        // NUL field, which we consume so it isn't parsed as its own entry.
        let mut fields = porcelain.split('\0');
        while let Some(rec) = fields.next() {
            if rec.len() < 4 {
                continue; // trailing empty field, or too short to hold "XY <path>"
            }
            let x = rec.as_bytes()[0] as char;
            let y = rec.as_bytes()[1] as char;
            let rel = rec[3..].to_string();
            if x == 'R' || y == 'R' || x == 'C' || y == 'C' {
                fields.next(); // discard the rename/copy source path
            }

            // Unmerged paths: either side `U`, or both sides added/deleted.
            // These aren't staged in any useful sense — the working tree holds
            // conflict markers — so they belong in one list, not both.
            let conflicted = x == 'U' || y == 'U' || (x == y && (x == 'A' || x == 'D'));
            let staged = !conflicted && x != ' ' && x != '?';
            // Changed on both sides — staged line-by-line, or edited again after
            // staging. The unstaged remainder is a separate diff the UI can show.
            let partial = staged && y != ' ' && y != '?';
            let code = if staged { x } else { y };
            let untracked = x == '?' || y == '?';
            if untracked {
                untracked_rels.push(rel.clone());
            }
            entries.push(Entry {
                rel,
                code,
                staged,
                partial,
                conflicted,
                untracked,
            });
        }

        let counts = count_lines_many(p, &untracked_rels);

        let files = entries
            .into_iter()
            .map(|e| {
                let (add, del) = if e.untracked {
                    (counts.get(&e.rel).copied().unwrap_or(0), 0)
                } else {
                    let s = staged_stats.get(&e.rel).copied().unwrap_or((0, 0));
                    let u = unstaged_stats.get(&e.rel).copied().unwrap_or((0, 0));
                    (s.0 + u.0, s.1 + u.1)
                };
                FileChange {
                    path: e.rel,
                    status: map_status(e.code),
                    staged: e.staged,
                    partial: e.partial,
                    conflicted: e.conflicted,
                    add,
                    del,
                }
            })
            .collect();

        Ok(RepoStatus {
            branch,
            ahead,
            behind,
            upstream,
            files,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn parse_refs(decorate: &str) -> Vec<CommitRef> {
    let mut refs = Vec::new();
    for tok in decorate.split(", ") {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        if let Some(name) = tok.strip_prefix("HEAD -> ") {
            refs.push(CommitRef {
                name: name.to_string(),
                head: true,
            });
        } else if tok == "HEAD" {
            refs.push(CommitRef {
                name: "HEAD".to_string(),
                head: true,
            });
        } else {
            let name = tok.strip_prefix("tag: ").unwrap_or(tok);
            refs.push(CommitRef {
                name: name.to_string(),
                head: false,
            });
        }
    }
    // Collapse a remote-tracking ref (e.g. `origin/main`) when a local branch of
    // the same basename rides the same commit — show the single branch, not both.
    let locals: std::collections::HashSet<String> = refs
        .iter()
        .filter(|r| !r.name.contains('/'))
        .map(|r| r.name.clone())
        .collect();
    refs.retain(|r| match r.name.rsplit_once('/') {
        Some((_, base)) => !locals.contains(base),
        None => true,
    });
    refs
}

/// Pack commits into graph lanes based on parent relationships.
fn assign_lanes(commits: &mut [Commit]) {
    let mut lanes: Vec<Option<String>> = Vec::new();
    let free = |lanes: &mut Vec<Option<String>>| -> usize {
        match lanes.iter().position(|l| l.is_none()) {
            Some(i) => i,
            None => {
                lanes.push(None);
                lanes.len() - 1
            }
        }
    };

    for c in commits.iter_mut() {
        let lane = match lanes
            .iter()
            .position(|l| l.as_deref() == Some(c.hash.as_str()))
        {
            Some(i) => i,
            None => free(&mut lanes),
        };
        c.lane = lane as u32;

        // Converge any other lanes that were waiting on this commit.
        for l in lanes.iter_mut() {
            if l.as_deref() == Some(c.hash.as_str()) {
                *l = None;
            }
        }

        // This lane now continues to the first parent.
        lanes[lane] = c.parents.first().cloned();

        // Extra parents (merges) open new lanes if not already tracked.
        for p in c.parents.iter().skip(1) {
            if !lanes.iter().any(|l| l.as_deref() == Some(p.as_str())) {
                let idx = free(&mut lanes);
                lanes[idx] = Some(p.clone());
            }
        }
    }
}

#[tauri::command]
pub async fn git_log(path: String, limit: u32) -> Result<Vec<Commit>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fmt = "%H%x1f%P%x1f%ae%x1f%ar%x1f%D%x1f%s%x1e";
        let out = git(
            &path,
            &[
                "log",
                // Topological order guarantees a commit is listed before its
                // parents, which the graph layout relies on to assign lanes.
                "--topo-order",
                &format!("--max-count={limit}"),
                &format!("--pretty=format:{fmt}"),
            ],
        )?;

        let mut commits = Vec::new();
        for rec in out.split('\u{1e}') {
            let rec = rec.trim_matches(|c| c == '\n' || c == '\r');
            if rec.is_empty() {
                continue;
            }
            let f: Vec<&str> = rec.split('\u{1f}').collect();
            if f.len() < 6 {
                continue;
            }
            commits.push(Commit {
                hash: f[0].to_string(),
                parents: f[1].split_whitespace().map(String::from).collect(),
                by: f[2].to_string(),
                when: f[3].to_string(),
                refs: parse_refs(f[4]),
                subject: f[5].to_string(),
                add: 0,
                del: 0,
                files: 0,
                lane: 0,
                flag: false,
            });
        }

        assign_lanes(&mut commits);
        Ok(commits)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_branches(path: String) -> Result<Vec<Branch>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out = git(
            &path,
            &[
                "branch",
                "-a",
                "--format=%(HEAD)%00%(refname)%00%(refname:short)",
            ],
        )?;

        let mut locals = std::collections::HashSet::new();
        let mut branches = Vec::new();
        let mut remotes: Vec<String> = Vec::new();
        for line in out.lines() {
            let f: Vec<&str> = line.splitn(3, '\u{0}').collect();
            if f.len() < 3 || f[2].is_empty() {
                continue;
            }
            let (head, full, short) = (f[0], f[1], f[2]);
            if full.starts_with("refs/heads/") {
                locals.insert(short.to_string());
                branches.push(Branch {
                    name: short.to_string(),
                    current: head.trim() == "*",
                    remote: false,
                });
            } else if full.starts_with("refs/remotes/") && !full.ends_with("/HEAD") {
                // e.g. "origin/feature" — defer until locals are known so we can
                // hide remotes that already have a local counterpart.
                remotes.push(short.to_string());
            }
        }
        // Surface only remote branches with no local checkout yet (newly pushed by
        // teammates), so they're discoverable in the menu without duplicating ours.
        for r in remotes {
            let bare = r.split_once('/').map(|(_, b)| b).unwrap_or(&r);
            if !locals.contains(bare) {
                branches.push(Branch {
                    name: r,
                    current: false,
                    remote: true,
                });
            }
        }
        Ok(branches)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- diff parsing ----
//
// The parser below is shared by rendering and by line-level staging, and that
// sharing is the whole contract: the frontend picks lines by their index in the
// rendered diff, and `git_apply_lines` re-runs the *same* git invocation and
// re-parses it to resolve those indices. Anything that changes what gets emitted
// here — or in what order — must change for both, or a partial stage would apply
// to the wrong lines.

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hunk,
    Ctx,
    Add,
    Del,
}

#[derive(Clone, Copy)]
struct HunkHeader {
    old_start: u32,
    old_count: u32,
    new_start: u32,
    new_count: u32,
}

/// A parsed diff line that keeps its raw bytes, so a partial patch can be
/// rebuilt byte-for-byte rather than from `DiffLine`'s lossy display strings.
struct RawLine {
    kind: Kind,
    /// Content without the leading `+`/`-`/space marker. For a hunk, the whole
    /// `@@ ... @@` header line.
    body: Vec<u8>,
    old: Option<u32>,
    new: Option<u32>,
    nonl: bool,
    hunk: Option<HunkHeader>,
}

struct ParsedDiff {
    lines: Vec<RawLine>,
    /// `--- `/`+++ ` lines copied verbatim from git, with `/dev/null` resolved.
    /// Copied rather than synthesised so git's own path quoting is preserved.
    header: Vec<u8>,
    binary: bool,
    rename: bool,
    /// The diff is a combined (`--cc`) diff of an unmerged path.
    conflict: bool,
    /// The diff carries the whole file. False when it fell back to hunks with
    /// git's default context because the file was too large.
    full: bool,
}

/// FNV-1a over every parsed line, identifying the exact diff the user was
/// looking at when they picked lines out of it.
///
/// Hashing the parsed lines rather than git's raw output is deliberate twice
/// over: it covers precisely what the indices address, and it stays stable
/// across the `add -N` an untracked file goes through on its way to a partial
/// stage — the headers change there, the content doesn't.
fn fingerprint(lines: &[RawLine]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for l in lines {
        eat(match l.kind {
            Kind::Hunk => b'@',
            Kind::Ctx => b' ',
            Kind::Add => b'+',
            Kind::Del => b'-',
        });
        for &b in &l.body {
            eat(b);
        }
        eat(if l.nonl { b'\\' } else { b'\n' });
    }
    format!("{h:016x}")
}

/// Parse `@@ -a,b +c,d @@ section`. Counts default to 1 when omitted.
fn parse_hunk_header(l: &[u8]) -> Option<HunkHeader> {
    let rest = l.strip_prefix(b"@@ ")?;
    let end = rest.windows(2).position(|w| w == b"@@")?;
    let spec = std::str::from_utf8(&rest[..end]).ok()?;
    let mut it = spec.split_whitespace();
    let o = it.next()?.strip_prefix('-')?;
    let n = it.next()?.strip_prefix('+')?;
    let pair = |s: &str| -> (u32, u32) {
        match s.split_once(',') {
            Some((a, b)) => (a.parse().unwrap_or(0), b.parse().unwrap_or(0)),
            None => (s.parse().unwrap_or(0), 1),
        }
    };
    let (old_start, old_count) = pair(o);
    let (new_start, new_count) = pair(n);
    Some(HunkHeader {
        old_start,
        old_count,
        new_start,
        new_count,
    })
}

/// Derive one side of a patch header from the other, preserving git's path
/// quoting: `+++ b/path` → `--- a/path` and back, including the quoted form
/// (`+++ "b/od\td"` → `--- "a/od\td"`).
///
/// Needed because a whole-file add or delete diffs against `/dev/null`, but a
/// *partial* stage of one leaves a real file on both sides — so the `/dev/null`
/// side has to be replaced with the actual path or git apply performs the
/// whole-file operation instead.
fn flip_side(line: &[u8], to_new: bool) -> Option<Vec<u8>> {
    let (from, to, from_c, to_c) = if to_new {
        (&b"--- "[..], &b"+++ "[..], b'a', b'b')
    } else {
        (&b"+++ "[..], &b"--- "[..], b'b', b'a')
    };
    let tok = line.strip_prefix(from)?;
    // The path token is either `x/...` or `"x/..."` — the side letter sits at 0 or 1.
    let at = usize::from(tok.first() == Some(&b'"'));
    if tok.get(at) != Some(&from_c) {
        return None;
    }
    let mut out = to.to_vec();
    out.extend_from_slice(&tok[..at]);
    out.push(to_c);
    out.extend_from_slice(&tok[at + 1..]);
    Some(out)
}

/// Parse raw `git diff` output into indexed lines plus the header needed to
/// rebuild a patch.
///
/// Content is located by hunk line budget, not by prefix matching: a context
/// line whose text happens to start with `diff ` or `index ` is content, not a
/// header, and only counting lines per `@@` tells the two apart.
fn parse_raw_diff(out: &[u8]) -> ParsedDiff {
    let mut lines: Vec<RawLine> = Vec::new();
    let (mut minus_line, mut plus_line): (Option<Vec<u8>>, Option<Vec<u8>>) = (None, None);
    let (mut binary, mut rename, mut conflict) = (false, false, false);
    let (mut rem_old, mut rem_new) = (0u32, 0u32);
    let (mut old_no, mut new_no) = (0u32, 0u32);
    let mut in_hunk = false;

    for l in out.split(|&b| b == b'\n') {
        // `\ No newline at end of file` belongs to the line above it, and it can
        // land *after* a hunk's line budget is spent (when the file's very last
        // line is the hunk's last line) — so it's matched before the in-hunk
        // check, not inside it.
        if l.starts_with(b"\\") {
            if let Some(prev) = lines.last_mut() {
                prev.nonl = prev.kind != Kind::Hunk;
            }
            continue;
        }
        if !in_hunk {
            // An unmerged path produces a combined diff: `@@@ -a,b -c,d +e,f @@@`
            // with two marker columns per line. Its shape doesn't map onto
            // single-parent line staging, so flag it and parse no content.
            if l.starts_with(b"@@@") || l.starts_with(b"diff --cc") || l.starts_with(b"diff --combined") {
                conflict = true;
                continue;
            }
            if l.starts_with(b"@@") {
                let h = match parse_hunk_header(l) {
                    Some(h) => h,
                    None => continue,
                };
                old_no = h.old_start;
                new_no = h.new_start;
                rem_old = h.old_count;
                rem_new = h.new_count;
                in_hunk = rem_old > 0 || rem_new > 0;
                lines.push(RawLine {
                    kind: Kind::Hunk,
                    body: l.to_vec(),
                    old: None,
                    new: None,
                    nonl: false,
                    hunk: Some(h),
                });
                continue;
            }
            // Everything outside a hunk is file header. Keep only the two path
            // lines a content-only patch needs; `new file`/`deleted file`, rename
            // and mode lines would make git apply the whole-file operation too.
            if l.starts_with(b"--- ") {
                minus_line = Some(l.to_vec());
            } else if l.starts_with(b"+++ ") {
                plus_line = Some(l.to_vec());
            } else if l.starts_with(b"Binary files") || l.starts_with(b"GIT binary patch") {
                binary = true;
            } else if l.starts_with(b"rename from") || l.starts_with(b"copy from") {
                rename = true;
            }
            continue;
        }

        let (marker, body) = l.split_first().unwrap_or((&b' ', &[][..]));
        match marker {
            b'+' => {
                lines.push(RawLine {
                    kind: Kind::Add,
                    body: body.to_vec(),
                    old: None,
                    new: Some(new_no),
                    nonl: false,
                    hunk: None,
                });
                new_no += 1;
                rem_new = rem_new.saturating_sub(1);
            }
            b'-' => {
                lines.push(RawLine {
                    kind: Kind::Del,
                    body: body.to_vec(),
                    old: Some(old_no),
                    new: None,
                    nonl: false,
                    hunk: None,
                });
                old_no += 1;
                rem_old = rem_old.saturating_sub(1);
            }
            _ => {
                lines.push(RawLine {
                    kind: Kind::Ctx,
                    body: body.to_vec(),
                    old: Some(old_no),
                    new: Some(new_no),
                    nonl: false,
                    hunk: None,
                });
                old_no += 1;
                new_no += 1;
                rem_old = rem_old.saturating_sub(1);
                rem_new = rem_new.saturating_sub(1);
            }
        }
        if rem_old == 0 && rem_new == 0 {
            in_hunk = false;
        }
    }

    // Resolve whichever side is `/dev/null` (a whole-file add or delete) to the
    // real path, since a partial patch leaves a file on both sides.
    let mut header = Vec::new();
    let devnull = |l: &Option<Vec<u8>>| l.as_deref().is_none_or(|l| l.ends_with(b"/dev/null"));
    if devnull(&minus_line) {
        minus_line = plus_line.as_deref().and_then(|l| flip_side(l, false));
    } else if devnull(&plus_line) {
        plus_line = minus_line.as_deref().and_then(|l| flip_side(l, true));
    }
    if let (Some(m), Some(p)) = (&minus_line, &plus_line) {
        header.extend_from_slice(m);
        header.push(b'\n');
        header.extend_from_slice(p);
        header.push(b'\n');
    }

    ParsedDiff {
        lines,
        header,
        binary,
        rename,
        conflict,
        full: true,
    }
}

impl ParsedDiff {
    /// Project onto the wire shape the UI renders. Content goes through a lossy
    /// UTF-8 conversion here — fine for display, never for patch building.
    fn to_file_diff(&self) -> FileDiff {
        let lines = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let text = String::from_utf8_lossy(&l.body).into_owned();
                let (t, n, a) = match l.kind {
                    Kind::Hunk => ("hunk", None, Some(text)),
                    Kind::Add => ("add", Some(text), None),
                    Kind::Del => ("del", Some(text), None),
                    Kind::Ctx => ("ctx", Some(text), None),
                };
                DiffLine {
                    t: t.into(),
                    n,
                    a,
                    i: i as u32,
                    old: l.old,
                    new: l.new,
                    nonl: l.nonl,
                }
            })
            .collect();

        let (selectable, reason) = if self.binary {
            (false, "binary")
        } else if self.conflict {
            (false, "conflict")
        } else if self.rename {
            (false, "rename")
        } else {
            (true, "")
        };
        FileDiff {
            lines,
            selectable,
            reason: reason.into(),
            full: self.full,
            hash: fingerprint(&self.lines),
        }
    }
}

fn parse_diff(out: &str) -> Vec<DiffLine> {
    parse_raw_diff(out.as_bytes()).to_file_diff().lines
}

/// Context lines requested either side of a change. The large value asks git for
/// the whole file in one go, so the viewer can show a change in the context of
/// the file it lives in rather than a keyhole of three lines.
const FULL_CONTEXT: &str = "--unified=100000";

/// Above this many diff lines, full context stops being worth its cost (a
/// generated file or a lockfile) and we fall back to git's default keyhole.
const MAX_FULL_LINES: usize = 20_000;

fn read_diff(path: &str, file: &str, staged: bool, context: &[&str]) -> Result<Vec<u8>, String> {
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    args.extend_from_slice(context);
    args.extend(["--", file]);

    let out = git_bytes(path, &args)?;
    if staged || !out.iter().all(u8::is_ascii_whitespace) {
        return Ok(out);
    }
    // Nothing tracked to diff — likely an untracked file, so diff it against an
    // empty tree instead.
    let mut args = vec!["diff", "--no-index"];
    args.extend_from_slice(context);
    args.extend(["--", "/dev/null", file]);
    Ok(git_bytes_lenient(path, &args))
}

/// Read one file's diff from either side of the index, with as much surrounding
/// context as is reasonable.
///
/// Both `git_diff` and `git_apply_lines` go through here, so the context
/// decision has to be a pure function of the file's current state — the two must
/// agree on the diff, or the line indices between them would mean different
/// things.
fn diff_for(path: &str, file: &str, staged: bool) -> Result<ParsedDiff, String> {
    let full = parse_raw_diff(&read_diff(path, file, staged, &[FULL_CONTEXT])?);
    if full.lines.len() <= MAX_FULL_LINES {
        return Ok(full);
    }
    let mut trimmed = parse_raw_diff(&read_diff(path, file, staged, &[])?);
    trimmed.full = false;
    Ok(trimmed)
}

#[tauri::command]
pub fn git_diff(path: String, file: String, staged: bool) -> Result<FileDiff, String> {
    Ok(diff_for(&path, &file, staged)?.to_file_diff())
}

// ---- line-level staging ----

/// Rebuild a unified patch carrying only the `selected` lines.
///
/// Every unselected change has to become one of two things: a line that is
/// *present* in the file being patched (emit it as context, so the patch carries
/// it through untouched) or one that is *absent* (drop it entirely). Which is
/// which flips with direction, because a reverse patch is applied against its
/// new side:
///
/// | unselected line | forward | reverse |
/// |-----------------|---------|---------|
/// | `+` add         | drop    | context |
/// | `-` del         | context | drop    |
///
/// Hunks with nothing selected are omitted, and every emitted header is
/// recounted against a running offset so later hunks still anchor correctly
/// after earlier ones were trimmed or dropped. `None` if nothing was selected.
fn build_patch(diff: &ParsedDiff, selected: &HashSet<u32>, reverse: bool) -> Option<Vec<u8>> {
    let mut out = diff.header.clone();
    let mut offset: i64 = 0;
    let mut any = false;
    let mut i = 0;

    while i < diff.lines.len() {
        let h = match diff.lines[i].hunk {
            Some(h) => h,
            None => {
                i += 1;
                continue;
            }
        };
        let start = i + 1;
        let mut end = start;
        while end < diff.lines.len() && diff.lines[end].hunk.is_none() {
            end += 1;
        }

        let mut body: Vec<u8> = Vec::new();
        let (mut old_count, mut new_count) = (0u32, 0u32);
        let mut touched = false;

        for (n, l) in diff.lines[start..end].iter().enumerate() {
            let sel = selected.contains(&((start + n) as u32));
            let marker = match (l.kind, sel) {
                (Kind::Ctx, _) => Some(b' '),
                (Kind::Add, true) => {
                    touched = true;
                    Some(b'+')
                }
                (Kind::Del, true) => {
                    touched = true;
                    Some(b'-')
                }
                (Kind::Add, false) => reverse.then_some(b' '),
                (Kind::Del, false) => (!reverse).then_some(b' '),
                (Kind::Hunk, _) => None,
            };
            let m = match marker {
                Some(m) => m,
                None => continue,
            };
            match m {
                b'+' => new_count += 1,
                b'-' => old_count += 1,
                _ => {
                    old_count += 1;
                    new_count += 1;
                }
            }
            body.push(m);
            body.extend_from_slice(&l.body);
            body.push(b'\n');
            if l.nonl {
                body.extend_from_slice(b"\\ No newline at end of file\n");
            }
        }

        // How far this hunk's result drifts from what the original diff
        // described. Accumulated for skipped hunks too — a hunk we drop still
        // shifts every later hunk's anchor on the side being written.
        let delta =
            (new_count as i64 - old_count as i64) - (h.new_count as i64 - h.old_count as i64);

        if touched {
            any = true;
            // The side being *read* keeps git's original numbering; only the
            // side being *written* moves with the offset.
            let (o, n) = if reverse {
                (h.old_start as i64 - offset, h.new_start as i64)
            } else {
                (h.old_start as i64, h.new_start as i64 + offset)
            };
            // A zero-count side legitimately anchors at 0 (git's "insert after
            // line N" convention); anything with content starts at line 1.
            let at = |v: i64, count: u32| if count > 0 { v.max(1) } else { v.max(0) };
            out.extend_from_slice(
                format!(
                    "@@ -{},{} +{},{} @@\n",
                    at(o, old_count),
                    old_count,
                    at(n, new_count),
                    new_count
                )
                .as_bytes(),
            );
            out.extend_from_slice(&body);
        }

        offset += delta;
        i = end;
    }

    any.then_some(out)
}

fn is_untracked(dir: &str, file: &str) -> bool {
    git(dir, &["ls-files", "--error-unmatch", "--", file]).is_err()
}

/// Stage, unstage or discard individual lines of one file.
///
/// `lines` are indices into the diff `git_diff(path, file, staged)` returned —
/// this re-runs that same query and re-parses it to resolve them, so no patch
/// text ever crosses the IPC boundary. `hash` is that diff's fingerprint: if the
/// file moved on in between, the indices would point at different lines and
/// still apply cleanly, so the mismatch is rejected rather than acted on.
#[tauri::command]
pub fn git_apply_lines(
    path: String,
    file: String,
    staged: bool,
    lines: Vec<u32>,
    mode: String,
    hash: String,
) -> Result<(), String> {
    let selected: HashSet<u32> = lines.into_iter().collect();
    if selected.is_empty() {
        return Err("No lines selected.".into());
    }

    let diff = diff_for(&path, &file, staged)?;
    if diff.binary || diff.rename || diff.conflict {
        return Err("This file can only be staged as a whole.".into());
    }
    if fingerprint(&diff.lines) != hash {
        return Err("This file changed since the diff was shown — nothing applied.".into());
    }

    let changed: Vec<u32> = diff
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| matches!(l.kind, Kind::Add | Kind::Del))
        .map(|(i, _)| i as u32)
        .collect();
    if changed.is_empty() {
        return Err("Those lines are no longer in the diff — refresh and try again.".into());
    }

    // Selecting every change in a file is a whole-file operation, so hand it to
    // the plain git commands rather than a patch. A patch can only rewrite
    // *content*: deleting every line of a removed file would leave an empty file
    // staged where git should have recorded the deletion, and the same blind
    // spot covers file creation and mode changes.
    if changed.iter().all(|i| selected.contains(i)) {
        return match mode.as_str() {
            "stage" => git_stage(path, file),
            "unstage" => git_unstage(path, file),
            "discard" => git_discard_file(path, file),
            other => Err(format!("Unknown apply mode: {other}")),
        };
    }

    // Staging *part* of an untracked file needs an index entry to patch against.
    // `add -N` creates an empty one without staging content, and the `git diff`
    // that follows has the same all-additions shape — and so the same line
    // indices — as the `--no-index` diff the UI rendered.
    let diff = if mode == "stage" && !staged && is_untracked(&path, &file) {
        git(&path, &["add", "-N", "--", &file])?;
        diff_for(&path, &file, staged)?
    } else {
        diff
    };

    let patch = build_patch(&diff, &selected, mode != "stage")
        .ok_or("Those lines are no longer in the diff — refresh and try again.")?;

    let mut flags: Vec<&str> = Vec::new();
    match mode.as_str() {
        "stage" => flags.push("--cached"),
        "unstage" => flags.extend(["--cached", "--reverse"]),
        // Discarding from the unstaged side rewrites only the working tree.
        // From the staged side the lines have to leave the index *and* the
        // working tree, which is what `--index` adds.
        "discard" => {
            if staged {
                flags.push("--index");
            }
            flags.push("--reverse");
        }
        other => return Err(format!("Unknown apply mode: {other}")),
    }

    let mut check = flags.clone();
    check.push("--check");
    git_apply(&path, &patch, &check)
        .map_err(|e| format!("{e}\n\nThe file may have changed on disk — refresh and retry."))?;
    git_apply(&path, &patch, &flags)
}

#[tauri::command]
pub fn git_commit_changes(path: String, hash: String) -> Result<Vec<CommitFileChange>, String> {
    // `-m --first-parent` makes merge commits report their diff against the
    // first parent. Without it git defaults to a combined (`--cc`) diff, which
    // for a clean merge lists nothing in --name-status (while --numstat still
    // emits rows) — the two outputs then misalign and no changes show.
    let names = git(
        &path,
        &[
            "show",
            "-m",
            "--first-parent",
            "--name-status",
            "--format=",
            &hash,
        ],
    )?;
    let nums = git(
        &path,
        &[
            "show",
            "-m",
            "--first-parent",
            "--numstat",
            "--format=",
            &hash,
        ],
    )?;

    let mut changes = Vec::new();
    for (ns, st) in nums.lines().zip(names.lines()) {
        let np: Vec<&str> = ns.split('\t').collect();
        let sp: Vec<&str> = st.split('\t').collect();
        if np.len() < 3 || sp.len() < 2 {
            continue;
        }
        changes.push(CommitFileChange {
            path: sp.last().unwrap().to_string(),
            status: map_status(sp[0].chars().next().unwrap_or('M')),
            add: np[0].parse().unwrap_or(0),
            del: np[1].parse().unwrap_or(0),
        });
    }
    Ok(changes)
}

#[tauri::command]
pub fn git_commit_diff(path: String, hash: String, file: String) -> Result<Vec<DiffLine>, String> {
    // See git_commit_changes: `-m --first-parent` so merge commits diff against
    // their first parent instead of an empty combined diff.
    let out = git(
        &path,
        &[
            "show",
            "-m",
            "--first-parent",
            "--format=",
            &hash,
            "--",
            &file,
        ],
    )?;
    Ok(parse_diff(&out))
}

// ---- stash ----

/// Reflog selector `stash@{N}` for the given index, the canonical way to address
/// a stash entry in every `git stash` subcommand.
fn stash_ref(index: u32) -> String {
    format!("stash@{{{index}}}")
}

/// Split a stash reflog subject into (branch, message). git writes either
/// `WIP on <branch>: <sha> <subject>` (auto) or `On <branch>: <message>`
/// (custom `-m`). Anything unrecognised is returned whole as the message.
fn parse_stash_subject(subject: &str) -> (String, String) {
    let rest = subject
        .strip_prefix("WIP on ")
        .or_else(|| subject.strip_prefix("On "));
    match rest.and_then(|r| r.split_once(": ")) {
        Some((branch, message)) => (branch.to_string(), message.to_string()),
        None => (String::new(), subject.to_string()),
    }
}

#[tauri::command]
pub fn git_stash_list(path: String) -> Result<Vec<StashEntry>, String> {
    let out = git(&path, &["stash", "list", "--format=%gd%x1f%gs%x1f%cr"])?;
    let mut entries = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\u{1f}').collect();
        if f.len() < 3 {
            continue;
        }
        // %gd is e.g. "stash@{2}" — pull the integer out of the braces.
        let index = f[0]
            .split_once('{')
            .and_then(|(_, r)| r.strip_suffix('}'))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let (branch, message) = parse_stash_subject(f[1]);
        entries.push(StashEntry {
            index,
            message,
            branch,
            when: f[2].to_string(),
        });
    }
    Ok(entries)
}

#[tauri::command]
pub fn git_stash_save(
    path: String,
    message: String,
    include_untracked: bool,
    files: Vec<String>,
) -> Result<(), String> {
    let msg = message.trim().to_string();
    let mut args: Vec<&str> = vec!["stash", "push"];
    if include_untracked {
        args.push("--include-untracked");
    }
    if !msg.is_empty() {
        args.push("-m");
        args.push(&msg);
    }
    // A non-empty pathspec limits the stash to those files; empty stashes the
    // whole working tree.
    if !files.is_empty() {
        args.push("--");
        args.extend(files.iter().map(String::as_str));
    }
    let out = git(&path, &args)?;
    // `git stash push` exits 0 with this message when there's nothing to stash —
    // surface it as an error so the UI can tell the user instead of silently no-op.
    if out.contains("No local changes to save") {
        return Err("No local changes to stash.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn git_stash_apply(path: String, index: u32) -> Result<(), String> {
    git(&path, &["stash", "apply", &stash_ref(index)]).map(|_| ())
}

#[tauri::command]
pub fn git_stash_pop(path: String, index: u32) -> Result<(), String> {
    git(&path, &["stash", "pop", &stash_ref(index)]).map(|_| ())
}

#[tauri::command]
pub fn git_stash_drop(path: String, index: u32) -> Result<(), String> {
    git(&path, &["stash", "drop", &stash_ref(index)]).map(|_| ())
}

#[tauri::command]
pub fn git_stash_changes(path: String, index: u32) -> Result<Vec<CommitFileChange>, String> {
    let r = stash_ref(index);
    // `-u` so files stashed while untracked (e.g. via the "include untracked"
    // option) are listed too, not just tracked changes.
    let names = git(&path, &["stash", "show", "-u", "--name-status", &r])?;
    let nums = git(&path, &["stash", "show", "-u", "--numstat", &r])?;

    let mut changes = Vec::new();
    for (ns, st) in nums.lines().zip(names.lines()) {
        let np: Vec<&str> = ns.split('\t').collect();
        let sp: Vec<&str> = st.split('\t').collect();
        if np.len() < 3 || sp.len() < 2 {
            continue;
        }
        changes.push(CommitFileChange {
            path: sp.last().unwrap().to_string(),
            status: map_status(sp[0].chars().next().unwrap_or('M')),
            add: np[0].parse().unwrap_or(0),
            del: np[1].parse().unwrap_or(0),
        });
    }
    Ok(changes)
}

/// git's well-known empty tree object — diffing against it renders a file as
/// all-additions, which is how an untracked file in a stash should appear.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[tauri::command]
pub fn git_stash_diff(path: String, index: u32, file: String) -> Result<Vec<DiffLine>, String> {
    // `git stash show -p -- <file>` doesn't work — stash show treats the pathspec
    // as a second revision ("Too many revisions specified"). Diff the stash commit
    // against its base parent instead, which honours a pathspec normally.
    let r = stash_ref(index);
    let base = format!("{r}^1");
    let out = git(&path, &["diff", &base, &r, "--", &file])?;
    if !out.trim().is_empty() {
        return Ok(parse_diff(&out));
    }

    // Empty tracked diff: the file may have been untracked when stashed, in which
    // case it lives in the stash's third parent (`stash@{N}^3`, created by `-u`).
    // Diff that tree against the empty tree so the new file shows as additions.
    let untracked = format!("{r}^3");
    if git(&path, &["rev-parse", "--verify", "--quiet", &untracked]).is_ok() {
        let out = git(&path, &["diff", EMPTY_TREE, &untracked, "--", &file])?;
        return Ok(parse_diff(&out));
    }

    Ok(parse_diff(&out))
}

// ---- write actions ----

#[tauri::command]
pub fn git_stage(path: String, file: String) -> Result<(), String> {
    git(&path, &["add", "--", &file]).map(|_| ())
}

/// `reset`, not `restore --staged`: in a repo with no commits `restore` aborts
/// with "could not resolve HEAD" and leaves the file staged, while `reset`
/// special-cases the missing HEAD to the empty tree. Both behave identically
/// once a commit exists.
#[tauri::command]
pub fn git_unstage(path: String, file: String) -> Result<(), String> {
    git(&path, &["reset", "-q", "HEAD", "--", &file]).map(|_| ())
}

/// Stage exactly the given files. The changes list's section header acts on the
/// rows it is showing, which is not the whole worktree once a filter is on.
#[tauri::command]
pub fn git_stage_files(path: String, files: Vec<String>) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut args = vec!["add", "--"];
    args.extend(files.iter().map(String::as_str));
    git(&path, &args).map(|_| ())
}

#[tauri::command]
pub fn git_unstage_files(path: String, files: Vec<String>) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut args = vec!["reset", "-q", "HEAD", "--"];
    args.extend(files.iter().map(String::as_str));
    git(&path, &args).map(|_| ())
}

/// Discard all uncommitted changes to a single file, reverting it to HEAD.
/// Handles every state: unstages first, then restores tracked files from HEAD
/// (covering modified/deleted/staged), or removes the file if it's untracked
/// or a brand-new add. This permanently drops the file's working changes.
#[tauri::command]
pub fn git_discard_file(path: String, file: String) -> Result<(), String> {
    // Unstage anything first so the "tracked?" check reflects HEAD, not the index.
    let _ = git(&path, &["reset", "-q", "HEAD", "--", &file]);

    if git(&path, &["ls-files", "--error-unmatch", "--", &file]).is_ok() {
        git(&path, &["checkout", "HEAD", "--", &file]).map(|_| ())
    } else {
        git(&path, &["clean", "-fd", "--", &file]).map(|_| ())
    }
}

#[tauri::command]
pub fn git_stage_all(path: String) -> Result<(), String> {
    git(&path, &["add", "-A"]).map(|_| ())
}

#[tauri::command]
pub fn git_unstage_all(path: String) -> Result<(), String> {
    git(&path, &["reset", "--quiet", "HEAD", "--"]).map(|_| ())
}

#[tauri::command]
pub fn git_commit(
    path: String,
    summary: String,
    description: String,
    co_authors: Vec<String>,
) -> Result<(), String> {
    let mut msg = summary;
    if !description.trim().is_empty() {
        msg.push_str("\n\n");
        msg.push_str(description.trim());
    }
    if !co_authors.is_empty() {
        msg.push_str("\n\n");
        for email in co_authors {
            msg.push_str(&format!("Co-authored-by: {email} <{email}>\n"));
        }
    }
    git(&path, &["commit", "-m", &msg]).map(|_| ())
}

#[tauri::command]
pub fn git_checkout(
    path: String,
    branch: String,
    create: bool,
    from: Option<String>,
) -> Result<(), String> {
    let base = from.unwrap_or_default();
    let args: Vec<&str> = if create {
        let mut a = vec!["checkout", "-b", branch.as_str()];
        if !base.is_empty() {
            a.push(base.as_str());
        }
        a
    } else {
        vec!["checkout", branch.as_str()]
    };
    git(&path, &args).map(|_| ())
}

// ---- commit actions (from the history graph) ----

/// Apply the changes introduced by `hash` as a new commit on the current branch.
/// A conflict leaves the cherry-pick in progress and returns git's message.
#[tauri::command]
pub fn git_cherry_pick(path: String, hash: String) -> Result<(), String> {
    git(&path, &["cherry-pick", &hash]).map(|_| ())
}

/// Create a new commit that undoes the changes in `hash` (non-interactive).
/// A conflict leaves the revert in progress and returns git's message.
#[tauri::command]
pub fn git_revert(path: String, hash: String) -> Result<(), String> {
    git(&path, &["revert", "--no-edit", &hash]).map(|_| ())
}

/// Move the current branch to `hash`. `mode` is `soft` (keep changes staged),
/// `mixed` (keep changes unstaged, the default), or `hard` (discard all changes).
#[tauri::command]
pub fn git_reset(path: String, hash: String, mode: String) -> Result<(), String> {
    let flag = match mode.as_str() {
        "soft" => "--soft",
        "hard" => "--hard",
        _ => "--mixed",
    };
    git(&path, &["reset", flag, &hash]).map(|_| ())
}

/// Best-effort name of the repo's default branch: the remote's `origin/HEAD`,
/// else a local `main`/`master`, else whatever HEAD points at.
#[tauri::command]
pub fn git_default_branch(path: String) -> Result<String, String> {
    if let Ok(head) = git(
        &path,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        if let Some(name) = head.rsplit('/').next() {
            if !name.is_empty() {
                return Ok(name.to_string());
            }
        }
    }
    for cand in ["main", "master"] {
        if git(
            &path,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{cand}"),
            ],
        )
        .is_ok()
        {
            return Ok(cand.to_string());
        }
    }
    git(&path, &["rev-parse", "--abbrev-ref", "HEAD"])
}

/// Pull the percent + label out of a git progress line such as
/// `Receiving objects:  67% (4/6)` → `(67, "Receiving objects")`.
fn parse_progress(line: &str) -> Option<(u8, String)> {
    let pct_pos = line.find('%')?;
    let digits: String = line[..pct_pos]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        return None;
    }
    let pct = digits.parse::<u8>().ok()?.min(100);
    let text = line.split(':').next().unwrap_or("").trim().to_string();
    Some((pct, text))
}

/// Run a network git op with `--progress`, emitting `git-progress` events as
/// git reports progress on stderr (`\r`-delimited lines). Returns the captured
/// stderr on non-zero exit so callers can detect access failures.
fn git_progress(app: &AppHandle, dir: &str, args: &[&str]) -> Result<(), String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    let mut stderr = child.stderr.take().ok_or("failed to capture git output")?;
    let mut chunk = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    let mut full: Vec<u8> = Vec::new();

    loop {
        let n = stderr.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        for &b in &chunk[..n] {
            if b == b'\r' || b == b'\n' {
                if !line.is_empty() {
                    full.extend_from_slice(&line);
                    full.push(b'\n');
                    let text = String::from_utf8_lossy(&line);
                    if let Some((pct, label)) = parse_progress(&text) {
                        let _ = app.emit("git-progress", GitProgress { pct, text: label });
                    }
                    line.clear();
                }
            } else {
                line.push(b);
            }
        }
    }
    if !line.is_empty() {
        full.extend_from_slice(&line);
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&full).trim().to_string())
    }
}

/// Run a network op on a blocking thread so it never stalls the main command
/// thread — otherwise the webview can't repaint the busy state or process the
/// `git-progress` events until the whole op finishes.
async fn git_network(app: AppHandle, args: Vec<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (dir, rest) = refs.split_first().expect("dir + args");
        git_progress(&app, dir, rest)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_fetch(app: AppHandle, path: String) -> Result<(), String> {
    git_network(
        app,
        vec![path, "fetch".into(), "--prune".into(), "--progress".into()],
    )
    .await
}

#[tauri::command]
pub async fn git_push(app: AppHandle, path: String) -> Result<(), String> {
    git_network(app, vec![path, "push".into(), "--progress".into()]).await
}

#[tauri::command]
pub async fn git_pull(app: AppHandle, path: String) -> Result<(), String> {
    git_network(
        app,
        vec![path, "pull".into(), "--ff-only".into(), "--progress".into()],
    )
    .await
}

/// Background fetch used by the periodic auto-fetch: updates remote-tracking
/// refs and prunes deleted ones so the UI can surface "behind" counts and newly
/// pushed remote branches. Runs on a blocking thread with prompts disabled so it
/// never hangs on a passphrase or host-verification question — failures (e.g. no
/// access, offline) are returned for the caller to swallow silently.
#[tauri::command]
pub async fn git_fetch_silent(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args(["fetch", "--prune"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=8",
            )
            .output()
            .map_err(|e| e.to_string())?;

        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Probe whether the active identity can reach the repo's `origin` remote.
/// Runs `ls-remote` with prompts disabled so it never hangs on a passphrase or
/// host-verification question — a permission failure returns its stderr.
#[tauri::command]
pub async fn git_check_access(path: String) -> Result<(), String> {
    // The network round-trip can take seconds; run it on a blocking thread so it
    // never stalls the main command thread (and with it, identity switching).
    tauri::async_runtime::spawn_blocking(move || {
        let output = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args(["ls-remote", "origin", "HEAD"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=8",
            )
            .output()
            .map_err(|e| e.to_string())?;

        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- live file watching ----

/// Holds the active watcher (one repo at a time — the selected repo). The
/// debouncer coalesces filesystem-event storms (gc, fetch, a build writing into
/// the tree) into one batched callback before anything crosses the IPC boundary,
/// so load on the frontend stays flat regardless of event volume.
#[derive(Default)]
pub struct WatchState(pub Mutex<Option<Debouncer<RecommendedWatcher, FileIdMap>>>);

/// What kind of change a path represents, which decides how the frontend
/// refreshes. Working-tree edits only need `git status`; ref changes additionally
/// need the (expensive) `git log` + `git branch`. Noise is dropped entirely.
enum PathKind {
    /// Transient `.git` churn that must never trigger a refresh — most importantly
    /// `.git/index`, which `git status` itself rewrites (stat-cache refresh).
    /// Without this, every refresh's `git status` would re-fire the watcher in an
    /// endless loop. Also `*.lock`, `objects/**` (gc/fetch), `logs/**` (reflog).
    Noise,
    /// `.git` metadata that moves refs: `HEAD` (checkout), `refs/**` and
    /// `packed-refs` (commit/branch), `FETCH_HEAD`/`ORIG_HEAD` (fetch/merge).
    GitMeta,
    /// A working-tree file edit.
    Worktree,
}

fn classify(p: &Path) -> PathKind {
    let mut in_git = false;
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    for comp in p.components() {
        let c = comp.as_os_str();
        if in_git {
            tail.push(c);
        } else if c == ".git" {
            in_git = true;
        }
    }
    if !in_git {
        return PathKind::Worktree;
    }
    if p.extension().map(|e| e == "lock").unwrap_or(false) {
        return PathKind::Noise; // *.lock (index.lock, ref locks, …)
    }
    match tail.first().and_then(|s| s.to_str()) {
        Some("index" | "objects" | "logs") => PathKind::Noise,
        _ => PathKind::GitMeta,
    }
}

/// Typed payload telling the frontend *what* changed, so a plain file save only
/// re-runs `git status` instead of also re-querying the log and branch list.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RepoChange {
    worktree: bool,
    refs: bool,
}

/// Watch a repo's working tree + `.git` and emit a typed `repo-changed` event on
/// any meaningful change. Events are debounced and classified server-side.
/// Replaces any previously active watcher.
#[tauri::command]
pub async fn watch_repo(app: AppHandle, path: String) -> Result<(), String> {
    // Building the watcher scans the working tree (notify's recursive watch plus
    // the debouncer's file-id cache seeding) — seconds on a large repo. Do it on
    // a blocking thread so switching repos never freezes the UI; the watcher just
    // comes online a moment after the switch instead of blocking it.
    let handle = app.clone();
    let debouncer = tauri::async_runtime::spawn_blocking(
        move || -> Result<Debouncer<RecommendedWatcher, FileIdMap>, String> {
            // 120ms: long enough to fully coalesce an event storm (gc, checkout, a
            // build writing files all fire within a few ms and keep resetting the
            // timer), short enough that a single save feels instant. The frontend
            // doesn't debounce on top of this — the store coalesces refreshes itself.
            let mut debouncer = new_debouncer(
                Duration::from_millis(120),
                None,
                move |res: DebounceEventResult| {
                    let Ok(events) = res else { return };
                    let mut change = RepoChange {
                        worktree: false,
                        refs: false,
                    };
                    for ev in &events {
                        for p in &ev.paths {
                            match classify(p) {
                                PathKind::Noise => {}
                                PathKind::GitMeta => change.refs = true,
                                PathKind::Worktree => change.worktree = true,
                            }
                        }
                    }
                    // Drop batches that were entirely noise (e.g. our index rewrite).
                    if change.worktree || change.refs {
                        let _ = handle.emit("repo-changed", change);
                    }
                },
            )
            .map_err(|e| e.to_string())?;

            debouncer
                .watcher()
                .watch(Path::new(&path), RecursiveMode::Recursive)
                .map_err(|e| e.to_string())?;
            // The cache tracks file ids so renames are reported correctly across the
            // debounce window; it must be seeded with the same root we watch.
            debouncer
                .cache()
                .add_root(Path::new(&path), RecursiveMode::Recursive);
            Ok(debouncer)
        },
    )
    .await
    .map_err(|e| e.to_string())??;

    *app.state::<WatchState>()
        .0
        .lock()
        .map_err(|e| e.to_string())? = Some(debouncer);
    Ok(())
}

#[tauri::command]
pub fn unwatch_repo(state: State<WatchState>) -> Result<(), String> {
    *state.0.lock().map_err(|e| e.to_string())? = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway repo in the temp dir. Each test gets its own, named after
    /// itself so a failure leaves an inspectable tree behind.
    fn scratch(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("gitverse-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.to_str().unwrap().to_string();
        git(&p, &["init", "-q", "-b", "main"]).unwrap();
        git(&p, &["config", "user.email", "t@example.com"]).unwrap();
        git(&p, &["config", "user.name", "Test"]).unwrap();
        // Keep line endings byte-exact so the CRLF test means what it says.
        git(&p, &["config", "core.autocrlf", "false"]).unwrap();
        p
    }

    fn write(dir: &str, file: &str, content: &str) {
        std::fs::write(Path::new(dir).join(file), content).unwrap();
    }

    fn worktree(dir: &str, file: &str) -> String {
        std::fs::read_to_string(Path::new(dir).join(file)).unwrap()
    }

    /// Exact bytes of the file as currently staged, via the index blob.
    fn indexed(dir: &str, file: &str) -> String {
        let out = git_bytes(dir, &["show", &format!(":{file}")]).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn commit_all(dir: &str, msg: &str) {
        git(dir, &["add", "-A"]).unwrap();
        git(dir, &["commit", "-q", "-m", msg]).unwrap();
    }

    fn diff(dir: &str, file: &str, staged: bool) -> FileDiff {
        git_diff(dir.into(), file.into(), staged).unwrap()
    }

    /// Index of the diff line of kind `t` whose content is `text`.
    fn at(d: &FileDiff, t: &str, text: &str) -> u32 {
        d.lines
            .iter()
            .find(|l| l.t == t && l.n.as_deref() == Some(text))
            .unwrap_or_else(|| panic!("no {t} line {text:?} in diff"))
            .i
    }

    fn apply(dir: &str, file: &str, staged: bool, lines: &[u32], mode: &str) -> Result<(), String> {
        let hash = diff(dir, file, staged).hash;
        git_apply_lines(
            dir.into(),
            file.into(),
            staged,
            lines.to_vec(),
            mode.into(),
            hash,
        )
    }

    /// Apply against a fingerprint captured earlier, as the UI does.
    fn apply_with(
        dir: &str,
        file: &str,
        staged: bool,
        lines: &[u32],
        mode: &str,
        hash: &str,
    ) -> Result<(), String> {
        git_apply_lines(
            dir.into(),
            file.into(),
            staged,
            lines.to_vec(),
            mode.into(),
            hash.into(),
        )
    }

    fn numbered(range: std::ops::RangeInclusive<u32>) -> String {
        range.map(|n| format!("l{n}\n")).collect()
    }

    #[test]
    fn stages_one_line_and_leaves_the_rest() {
        let d = scratch("stage-one");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");

        let mut edited = numbered(1..=20);
        edited = edited.replace("l5\n", "FIVE\n").replace("l15\n", "FIFTEEN\n");
        write(&d, "f.txt", &edited);

        let f = diff(&d, "f.txt", false);
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l5"), at(&f, "add", "FIVE")],
            "stage",
        )
        .unwrap();

        // Only the l5 change reached the index; l15 is untouched there.
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=20).replace("l5\n", "FIVE\n"));
        // The working tree still has both edits.
        assert_eq!(worktree(&d, "f.txt"), edited);
    }

    /// The one that catches bad hunk-header arithmetic: hunk 1 is skipped and
    /// changes the file length, so hunk 2 only applies if its anchor was
    /// recomputed against the running offset.
    #[test]
    fn later_hunks_anchor_correctly_when_earlier_ones_are_skipped() {
        let d = scratch("offset");
        write(&d, "f.txt", &numbered(1..=30));
        commit_all(&d, "base");

        // An insertion near the top (changes length) plus an edit further down.
        let edited = numbered(1..=30)
            .replace("l2\n", "l2\nx1\nx2\nx3\n")
            .replace("l25\n", "TWENTYFIVE\n");
        write(&d, "f.txt", &edited);

        let f = diff(&d, "f.txt", false);
        // Stage only the second hunk's change, skipping the three inserted lines.
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l25"), at(&f, "add", "TWENTYFIVE")],
            "stage",
        )
        .unwrap();

        assert_eq!(
            indexed(&d, "f.txt"),
            numbered(1..=30).replace("l25\n", "TWENTYFIVE\n")
        );
        assert_eq!(worktree(&d, "f.txt"), edited);
    }

    #[test]
    fn unstages_one_line_of_a_staged_file() {
        let d = scratch("unstage-one");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");

        let edited = numbered(1..=20)
            .replace("l5\n", "FIVE\n")
            .replace("l15\n", "FIFTEEN\n");
        write(&d, "f.txt", &edited);
        git(&d, &["add", "--", "f.txt"]).unwrap();

        let f = diff(&d, "f.txt", true);
        apply(
            &d,
            "f.txt",
            true,
            &[at(&f, "del", "l15"), at(&f, "add", "FIFTEEN")],
            "unstage",
        )
        .unwrap();

        // The l15 change came back out of the index; l5 stayed staged.
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=20).replace("l5\n", "FIVE\n"));
        assert_eq!(worktree(&d, "f.txt"), edited);
    }

    #[test]
    fn discards_one_line_from_the_working_tree() {
        let d = scratch("discard-one");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");

        let edited = numbered(1..=20)
            .replace("l5\n", "FIVE\n")
            .replace("l15\n", "FIFTEEN\n");
        write(&d, "f.txt", &edited);

        let f = diff(&d, "f.txt", false);
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l5"), at(&f, "add", "FIVE")],
            "discard",
        )
        .unwrap();

        // l5 reverted on disk, l15 edit survives, index untouched.
        assert_eq!(
            worktree(&d, "f.txt"),
            numbered(1..=20).replace("l15\n", "FIFTEEN\n")
        );
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=20));
    }

    /// Dropping the `\ No newline at end of file` marker silently appends a
    /// newline the user never typed. The file is deliberately short enough that
    /// its unterminated last line falls inside the context window — and so that
    /// the marker arrives *after* the hunk's line budget is spent, which is the
    /// position that's easy to parse straight past.
    #[test]
    fn preserves_a_missing_trailing_newline() {
        let d = scratch("nonl");
        write(&d, "f.txt", "a\nb\nc");
        commit_all(&d, "base");
        write(&d, "f.txt", "A\nb\nc");

        let f = diff(&d, "f.txt", false);
        assert!(
            f.lines.iter().any(|l| l.nonl),
            "parser lost the no-newline marker"
        );

        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "a"), at(&f, "add", "A")],
            "stage",
        )
        .unwrap();
        assert_eq!(indexed(&d, "f.txt"), "A\nb\nc");
    }

    #[test]
    fn stages_part_of_an_untracked_file() {
        let d = scratch("untracked");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        write(&d, "new.txt", "n1\nn2\nn3\n");

        let f = diff(&d, "new.txt", false);
        apply(&d, "new.txt", false, &[at(&f, "add", "n2")], "stage").unwrap();

        assert_eq!(indexed(&d, "new.txt"), "n2\n");
        assert_eq!(worktree(&d, "new.txt"), "n1\nn2\nn3\n");

        // And it now reports as partially staged, not just staged.
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let e = st.files.iter().find(|f| f.path == "new.txt").unwrap();
        assert!(e.staged && e.partial, "expected partial, got {e:?}");
    }

    /// The common real flow: stage a line, then go back for another. The second
    /// round reads an index-to-worktree diff rather than a HEAD-to-worktree one,
    /// so its hunk anchors come from a different pre-image than the first.
    #[test]
    fn stages_a_second_time_on_top_of_a_partial_stage() {
        let d = scratch("twice");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");

        let edited = numbered(1..=20)
            .replace("l3\n", "THREE\n")
            .replace("l10\n", "TEN\n")
            .replace("l17\n", "SEVENTEEN\n");
        write(&d, "f.txt", &edited);

        let f = diff(&d, "f.txt", false);
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l3"), at(&f, "add", "THREE")],
            "stage",
        )
        .unwrap();

        // Round two, off the freshly narrowed unstaged diff.
        let f = diff(&d, "f.txt", false);
        // It's still on screen — full context shows the whole file — but as an
        // unchanged context line, since index and working tree now agree on it.
        assert!(
            f.lines
                .iter()
                .any(|l| l.n.as_deref() == Some("THREE") && l.t == "ctx"),
            "already-staged line should show as context"
        );
        assert!(
            !f.lines
                .iter()
                .any(|l| l.n.as_deref() == Some("THREE") && (l.t == "add" || l.t == "del")),
            "already-staged line should no longer be a pending change"
        );
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l17"), at(&f, "add", "SEVENTEEN")],
            "stage",
        )
        .unwrap();

        assert_eq!(
            indexed(&d, "f.txt"),
            numbered(1..=20)
                .replace("l3\n", "THREE\n")
                .replace("l17\n", "SEVENTEEN\n")
        );
        assert_eq!(worktree(&d, "f.txt"), edited);

        // And the remaining l10 edit unstages back out cleanly from the staged side.
        let s = diff(&d, "f.txt", true);
        apply(
            &d,
            "f.txt",
            true,
            &[at(&s, "del", "l3"), at(&s, "add", "THREE")],
            "unstage",
        )
        .unwrap();
        assert_eq!(
            indexed(&d, "f.txt"),
            numbered(1..=20).replace("l17\n", "SEVENTEEN\n")
        );
        assert_eq!(worktree(&d, "f.txt"), edited);
    }

    #[test]
    fn stages_part_of_a_deleted_file() {
        let d = scratch("deleted");
        write(&d, "f.txt", &numbered(1..=5));
        commit_all(&d, "base");
        std::fs::remove_file(Path::new(&d).join("f.txt")).unwrap();

        let f = diff(&d, "f.txt", false);
        apply(&d, "f.txt", false, &[at(&f, "del", "l2")], "stage").unwrap();

        // Partial deletion: the file survives in the index minus that one line.
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=5).replace("l2\n", ""));
    }

    /// The viewer shows a change inside the file it lives in, not a keyhole of
    /// three lines either side.
    #[test]
    fn shows_the_whole_file_around_a_change() {
        let d = scratch("fullctx");
        write(&d, "f.txt", &numbered(1..=30));
        commit_all(&d, "base");
        write(&d, "f.txt", &numbered(1..=30).replace("l15\n", "FIFTEEN\n"));

        let f = diff(&d, "f.txt", false);
        assert!(f.full);
        for n in [1u32, 2, 13, 17, 29, 30] {
            let want = format!("l{n}");
            assert!(
                f.lines.iter().any(|l| l.n.as_deref() == Some(want.as_str())),
                "line l{n} is missing — diff is not showing the whole file"
            );
        }
    }

    /// Past the size ceiling, full context is abandoned rather than shipping a
    /// vast payload for a one-line change in a generated file.
    #[test]
    fn falls_back_to_hunks_on_a_very_large_file() {
        let d = scratch("bigfile");
        let big: String = (1..=25_000u32).map(|n| format!("l{n}\n")).collect();
        write(&d, "f.txt", &big);
        commit_all(&d, "base");
        write(&d, "f.txt", &big.replace("l12500\n", "MIDDLE\n"));

        let f = diff(&d, "f.txt", false);
        assert!(!f.full, "expected the hunk fallback");
        assert!(f.lines.len() < 100, "fallback diff should be small, got {}", f.lines.len());

        // Staging still works against the fallback diff.
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "l12500"), at(&f, "add", "MIDDLE")],
            "stage",
        )
        .unwrap();
        assert_eq!(indexed(&d, "f.txt"), big.replace("l12500\n", "MIDDLE\n"));
    }

    #[test]
    fn preserves_crlf_line_endings() {
        let d = scratch("crlf");
        let base = "a\r\nb\r\nc\r\nd\r\ne\r\n";
        write(&d, "f.txt", base);
        commit_all(&d, "base");
        write(&d, "f.txt", "a\r\nB\r\nc\r\nd\r\nE\r\n");

        let f = diff(&d, "f.txt", false);
        apply(
            &d,
            "f.txt",
            false,
            &[at(&f, "del", "b\r"), at(&f, "add", "B\r")],
            "stage",
        )
        .unwrap();
        assert_eq!(indexed(&d, "f.txt"), "a\r\nB\r\nc\r\nd\r\ne\r\n");
    }

    #[test]
    fn reports_binary_files_as_unselectable() {
        let d = scratch("binary");
        std::fs::write(Path::new(&d).join("b.bin"), [0u8, 1, 2, 0, 3, 4]).unwrap();
        commit_all(&d, "base");
        std::fs::write(Path::new(&d).join("b.bin"), [0u8, 9, 9, 0, 7]).unwrap();

        let f = diff(&d, "b.bin", false);
        assert!(!f.selectable);
        assert_eq!(f.reason, "binary");
        assert!(apply(&d, "b.bin", false, &[0], "stage").is_err());
    }

    /// Every changed line in the diff — what the "stage block" button sends when
    /// a file's changes form a single block.
    fn all_changed(d: &FileDiff) -> Vec<u32> {
        d.lines
            .iter()
            .filter(|l| l.t == "add" || l.t == "del")
            .map(|l| l.i)
            .collect()
    }

    #[test]
    fn stages_a_whole_untracked_file_as_one_block() {
        let d = scratch("untracked-all");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        write(&d, "new.txt", "n1\nn2\nn3\n");

        let f = diff(&d, "new.txt", false);
        apply(&d, "new.txt", false, &all_changed(&f), "stage").unwrap();

        assert_eq!(indexed(&d, "new.txt"), "n1\nn2\nn3\n");
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let e = st.files.iter().find(|f| f.path == "new.txt").unwrap();
        assert!(e.staged && !e.partial, "should be fully staged, got {e:?}");
    }

    #[test]
    fn stages_a_whole_deleted_file_as_one_block() {
        let d = scratch("deleted-all");
        write(&d, "f.txt", &numbered(1..=5));
        commit_all(&d, "base");
        std::fs::remove_file(Path::new(&d).join("f.txt")).unwrap();

        let f = diff(&d, "f.txt", false);
        apply(&d, "f.txt", false, &all_changed(&f), "stage").unwrap();

        assert!(
            git(&d, &["ls-files", "--error-unmatch", "--", "f.txt"]).is_err(),
            "staging every line of a deleted file must stage the deletion, \
             not leave an empty file in the index"
        );
    }

    #[test]
    fn discards_lines_from_the_staged_side() {
        let d = scratch("discard-staged");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");
        let edited = numbered(1..=20)
            .replace("l5\n", "FIVE\n")
            .replace("l15\n", "FIFTEEN\n");
        write(&d, "f.txt", &edited);
        git(&d, &["add", "--", "f.txt"]).unwrap();

        let s = diff(&d, "f.txt", true);
        apply(
            &d,
            "f.txt",
            true,
            &[at(&s, "del", "l5"), at(&s, "add", "FIVE")],
            "discard",
        )
        .unwrap();

        // Gone from both the index and the working tree.
        let want = numbered(1..=20).replace("l15\n", "FIFTEEN\n");
        assert_eq!(indexed(&d, "f.txt"), want);
        assert_eq!(worktree(&d, "f.txt"), want);
    }

    #[test]
    fn works_in_a_repo_with_no_commits() {
        let d = scratch("no-head");
        write(&d, "a.txt", "one\ntwo\nthree\n");

        let f = diff(&d, "a.txt", false);
        apply(&d, "a.txt", false, &[at(&f, "add", "two")], "stage").unwrap();
        assert_eq!(indexed(&d, "a.txt"), "two\n");

        // And the staged side renders without a HEAD to diff against.
        let s = diff(&d, "a.txt", true);
        assert!(s.lines.iter().any(|l| l.n.as_deref() == Some("two")));
    }

    #[test]
    fn handles_paths_with_spaces_and_unicode() {
        let d = scratch("odd-path");
        let name = "dir with spaces/café ☕.txt";
        std::fs::create_dir_all(Path::new(&d).join("dir with spaces")).unwrap();
        write(&d, name, &numbered(1..=10));
        commit_all(&d, "base");
        write(&d, name, &numbered(1..=10).replace("l4\n", "FOUR\n"));

        let f = diff(&d, name, false);
        apply(
            &d,
            name,
            false,
            &[at(&f, "del", "l4"), at(&f, "add", "FOUR")],
            "stage",
        )
        .unwrap();
        assert_eq!(indexed(&d, name), numbered(1..=10).replace("l4\n", "FOUR\n"));
    }

    /// Scoping a diff to one path hides the rename's source from git, so a
    /// renamed file reads as a new file at its new path — which is exactly what
    /// a per-file viewer wants, and it stages like any other new file.
    #[test]
    fn treats_a_rename_as_a_new_file_at_the_new_path() {
        let d = scratch("rename");
        write(&d, "old.txt", &numbered(1..=20));
        commit_all(&d, "base");
        git(&d, &["mv", "old.txt", "new.txt"]).unwrap();

        let f = diff(&d, "new.txt", true);
        assert!(f.selectable);
        assert!(f.lines.iter().all(|l| l.t != "del"));
        assert_eq!(f.lines.iter().filter(|l| l.t == "add").count(), 20);

        // Status lists it once, at the new path.
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().any(|f| f.path == "new.txt"));
        assert!(!st.files.iter().any(|f| f.path == "old.txt"));

        // And unstaging part of it puts those lines back without touching the rest.
        apply(&d, "new.txt", true, &[at(&f, "add", "l3")], "unstage").unwrap();
        assert_eq!(indexed(&d, "new.txt"), numbered(1..=20).replace("l3\n", ""));
    }

    #[test]
    fn reports_a_conflicted_file_as_unselectable() {
        let d = scratch("conflict");
        write(&d, "f.txt", &numbered(1..=10));
        commit_all(&d, "base");

        git(&d, &["checkout", "-q", "-b", "other"]).unwrap();
        write(&d, "f.txt", &numbered(1..=10).replace("l5\n", "THEIRS\n"));
        commit_all(&d, "theirs");

        git(&d, &["checkout", "-q", "main"]).unwrap();
        write(&d, "f.txt", &numbered(1..=10).replace("l5\n", "OURS\n"));
        commit_all(&d, "ours");

        // Expected to fail — that's the conflict we want.
        let _ = git(&d, &["merge", "other"]);

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let e = st.files.iter().find(|f| f.path == "f.txt").unwrap();
        assert!(e.conflicted, "status should flag the conflict, got {e:?}");

        let f = diff(&d, "f.txt", false);
        assert!(!f.selectable, "a conflicted file can't be staged line by line");
        assert_eq!(f.reason, "conflict");
    }

    /// A chmod carries no content, so there is nothing to select — but the file
    /// must still show up and still be stageable as a whole.
    #[test]
    fn handles_a_mode_only_change() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch("chmod");
        write(&d, "s.sh", "#!/bin/sh\necho hi\n");
        commit_all(&d, "base");
        let f = Path::new(&d).join("s.sh");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().any(|f| f.path == "s.sh"), "mode change should be listed");

        let fd = diff(&d, "s.sh", false);
        assert!(fd.lines.iter().all(|l| l.t != "add" && l.t != "del"), "no content changed");

        // Nothing selectable, so line staging has nothing to do — but the plain
        // whole-file path still works.
        git_stage(d.clone(), "s.sh".into()).unwrap();
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().find(|f| f.path == "s.sh").unwrap().staged);
    }

    #[test]
    fn handles_an_empty_file() {
        let d = scratch("empty-file");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        write(&d, "blank.txt", "");

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().any(|f| f.path == "blank.txt"));

        let fd = diff(&d, "blank.txt", false);
        assert!(fd.lines.iter().all(|l| l.t != "add"), "an empty file adds no lines");
        git_stage(d.clone(), "blank.txt".into()).unwrap();
        assert_eq!(indexed(&d, "blank.txt"), "");
    }

    /// Staged-side discard needs index and working tree to agree, so on a
    /// partially staged file it must refuse cleanly rather than half-apply.
    #[test]
    fn refuses_staged_discard_when_the_worktree_has_diverged() {
        let d = scratch("discard-conflict");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");
        write(&d, "f.txt", &numbered(1..=20).replace("l5\n", "FIVE\n"));
        git(&d, &["add", "--", "f.txt"]).unwrap();
        // Diverge the working tree from the index.
        let worktree_now = numbered(1..=20)
            .replace("l5\n", "FIVE\n")
            .replace("l18\n", "EIGHTEEN\n");
        write(&d, "f.txt", &worktree_now);

        let s = diff(&d, "f.txt", true);
        let before_index = indexed(&d, "f.txt");
        let err = apply(
            &d,
            "f.txt",
            true,
            &[at(&s, "del", "l5")],
            "discard",
        )
        .unwrap_err();

        assert!(!err.is_empty());
        // Nothing moved on either side.
        assert_eq!(indexed(&d, "f.txt"), before_index);
        assert_eq!(worktree(&d, "f.txt"), worktree_now);
    }

    /// Deleted in the index, then recreated on disk — both sides have content
    /// and each must diff against the right thing.
    #[test]
    fn handles_a_file_deleted_then_recreated() {
        let d = scratch("del-recreate");
        write(&d, "f.txt", &numbered(1..=6));
        commit_all(&d, "base");
        git(&d, &["rm", "-q", "--", "f.txt"]).unwrap();
        write(&d, "f.txt", "fresh1\nfresh2\n");

        // git reports this as two records — `D  f.txt` and `?? f.txt` — so one
        // path yields two entries, and only the pair together describes it.
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let entries: Vec<_> = st.files.iter().filter(|f| f.path == "f.txt").collect();
        assert_eq!(entries.len(), 2, "expected a staged deletion and an untracked file: {entries:?}");
        assert!(entries.iter().any(|e| e.staged && e.status == "D"));
        assert!(entries.iter().any(|e| !e.staged && e.status == "A"));

        // Staged side: the deletion of the original.
        let s = diff(&d, "f.txt", true);
        assert_eq!(s.lines.iter().filter(|l| l.t == "del").count(), 6);
        // Unstaged side: the new content appearing.
        let u = diff(&d, "f.txt", false);
        assert!(u.lines.iter().any(|l| l.n.as_deref() == Some("fresh1")));

        apply(&d, "f.txt", false, &[at(&u, "add", "fresh1")], "stage").unwrap();
        assert_eq!(indexed(&d, "f.txt"), "fresh1\n");
    }

    #[test]
    fn handles_a_symlink() {
        let d = scratch("symlink");
        write(&d, "target.txt", "hello\n");
        write(&d, "other.txt", "other\n");
        std::os::unix::fs::symlink("target.txt", Path::new(&d).join("link")).unwrap();
        commit_all(&d, "base");

        // Repoint the link: git stores the target path as the blob's content.
        std::fs::remove_file(Path::new(&d).join("link")).unwrap();
        std::os::unix::fs::symlink("other.txt", Path::new(&d).join("link")).unwrap();

        let f = diff(&d, "link", false);
        assert!(f.selectable);
        apply(&d, "link", false, &all_changed(&f), "stage").unwrap();
        assert_eq!(indexed(&d, "link"), "other.txt");
    }

    #[test]
    fn handles_a_submodule_gitlink() {
        let d = scratch("submodule");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");

        // A nested repo with a commit: `git add` records it as a gitlink.
        let sub = Path::new(&d).join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let subp = sub.to_str().unwrap().to_string();
        git(&subp, &["init", "-q", "-b", "main"]).unwrap();
        git(&subp, &["config", "user.email", "t@example.com"]).unwrap();
        git(&subp, &["config", "user.name", "Test"]).unwrap();
        write(&subp, "inner.txt", "inner\n");
        commit_all(&subp, "sub base");

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().any(|f| f.path.starts_with("sub")), "submodule should be listed: {:?}", st.files);

        // The gitlink diff is a single `Subproject commit` line, so "stage block"
        // selects everything and takes the whole-file path.
        let f = diff(&d, "sub", false);
        if !f.lines.is_empty() {
            apply(&d, "sub", false, &all_changed(&f), "stage").unwrap();
            let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
            assert!(st.files.iter().any(|f| f.path.starts_with("sub") && f.staged));
        }
    }

    /// `.gitattributes` can force a text file to be treated as binary.
    #[test]
    fn honours_gitattributes_forcing_binary() {
        let d = scratch("attr-binary");
        write(&d, ".gitattributes", "*.dat -diff\n");
        write(&d, "data.dat", &numbered(1..=10));
        commit_all(&d, "base");
        write(&d, "data.dat", &numbered(1..=10).replace("l3\n", "THREE\n"));

        let f = diff(&d, "data.dat", false);
        assert!(!f.selectable, "a -diff file must not offer line staging");
        assert_eq!(f.reason, "binary");
        assert!(apply(&d, "data.dat", false, &[0], "stage").is_err());
        // Whole-file staging still works.
        git_stage(d.clone(), "data.dat".into()).unwrap();
        assert_eq!(indexed(&d, "data.dat"), numbered(1..=10).replace("l3\n", "THREE\n"));
    }

    /// macOS is case-insensitive, so a case-only rename is a trap: both names
    /// refer to one file on disk.
    #[test]
    fn handles_a_case_only_rename() {
        let d = scratch("case-rename");
        write(&d, "readme.md", &numbered(1..=8));
        commit_all(&d, "base");
        git(&d, &["mv", "-f", "readme.md", "README.md"]).unwrap();

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(!st.files.is_empty(), "a case-only rename must still be reported");
        // Whichever path git reports, its diff must render without panicking.
        for e in &st.files {
            let _ = diff(&d, &e.path, e.staged);
        }
    }

    /// A user can leave a file in intent-to-add state themselves, before the UI
    /// ever touches it.
    #[test]
    fn handles_a_pre_existing_intent_to_add() {
        let d = scratch("intent");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        write(&d, "new.txt", "a\nb\nc\n");
        git(&d, &["add", "-N", "--", "new.txt"]).unwrap();

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let e = st.files.iter().find(|f| f.path == "new.txt").unwrap();
        assert!(!e.conflicted, "intent-to-add is not a conflict: {e:?}");

        // Its content is all additions and stages line by line like anything else.
        let f = diff(&d, "new.txt", false);
        apply(&d, "new.txt", false, &[at(&f, "add", "b")], "stage").unwrap();
        assert_eq!(indexed(&d, "new.txt"), "b\n");
    }

    /// Legacy Mac line endings: the whole file is one `\r`-joined line, so the
    /// diff is a single replacement and the bytes must survive it.
    #[test]
    fn preserves_cr_only_line_endings() {
        let d = scratch("cr-only");
        write(&d, "f.txt", "a\rb\rc\r");
        commit_all(&d, "base");
        write(&d, "f.txt", "a\rB\rc\r");

        let f = diff(&d, "f.txt", false);
        apply(&d, "f.txt", false, &all_changed(&f), "stage").unwrap();
        assert_eq!(indexed(&d, "f.txt"), "a\rB\rc\r");
    }

    #[test]
    fn handles_a_new_file_in_a_new_nested_directory() {
        let d = scratch("nested");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        std::fs::create_dir_all(Path::new(&d).join("a/b/c")).unwrap();
        write(&d, "a/b/c/deep.txt", "d1\nd2\nd3\n");

        // `-uall` must surface the file itself, not just the directory.
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(st.files.iter().any(|f| f.path == "a/b/c/deep.txt"), "got {:?}", st.files);

        let f = diff(&d, "a/b/c/deep.txt", false);
        apply(&d, "a/b/c/deep.txt", false, &[at(&f, "add", "d2")], "stage").unwrap();
        assert_eq!(indexed(&d, "a/b/c/deep.txt"), "d2\n");
    }

    /// Unstaging every line of the only block leaves the file wholly unstaged.
    #[test]
    fn unstaging_the_last_block_clears_the_staged_side() {
        let d = scratch("unstage-last");
        write(&d, "f.txt", &numbered(1..=10));
        commit_all(&d, "base");
        write(&d, "f.txt", &numbered(1..=10).replace("l4\n", "FOUR\n"));
        git(&d, &["add", "--", "f.txt"]).unwrap();

        let s = diff(&d, "f.txt", true);
        apply(&d, "f.txt", true, &all_changed(&s), "unstage").unwrap();

        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let e = st.files.iter().find(|f| f.path == "f.txt").unwrap();
        assert!(!e.staged && !e.partial, "should be fully unstaged, got {e:?}");
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=10));
    }

    /// `restore --staged` aborts on a repo with no commits, silently leaving the
    /// file staged. Unstaging has to work from the very first file a user adds.
    #[test]
    fn unstages_in_a_repo_with_no_commits() {
        let d = scratch("unstage-no-head");
        write(&d, "f.txt", "a\nb\n");
        write(&d, "g.txt", "x\n");
        git(&d, &["add", "--", "f.txt", "g.txt"]).unwrap();

        git_unstage(d.clone(), "f.txt".into()).unwrap();
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        assert!(
            !st.files.iter().find(|f| f.path == "f.txt").unwrap().staged,
            "f.txt should be unstaged: {:?}",
            st.files
        );
        // The other staged file is untouched.
        assert!(st.files.iter().find(|f| f.path == "g.txt").unwrap().staged);
    }

    /// The section header acts on the rows it shows, which is not the whole
    /// worktree once a filter narrows the list.
    #[test]
    fn stages_only_the_named_files() {
        let d = scratch("stage-some");
        write(&d, "seed.txt", "seed\n");
        commit_all(&d, "base");
        for n in ["a.txt", "b.txt", "c.txt"] {
            write(&d, n, "content\n");
        }

        git_stage_files(d.clone(), vec!["a.txt".into(), "c.txt".into()]).unwrap();
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let staged: Vec<_> = st.files.iter().filter(|f| f.staged).map(|f| f.path.as_str()).collect();
        assert_eq!(staged, vec!["a.txt", "c.txt"], "b.txt must stay untouched");

        git_unstage_files(d.clone(), vec!["a.txt".into()]).unwrap();
        let st = tauri::async_runtime::block_on(git_status(d.clone())).unwrap();
        let staged: Vec<_> = st.files.iter().filter(|f| f.staged).map(|f| f.path.as_str()).collect();
        assert_eq!(staged, vec!["c.txt"]);
    }

    /// A stale selection must be rejected outright, never half-applied.
    #[test]
    fn rejects_a_selection_that_no_longer_matches() {
        let d = scratch("stale");
        write(&d, "f.txt", &numbered(1..=20));
        commit_all(&d, "base");
        write(&d, "f.txt", &numbered(1..=20).replace("l5\n", "FIVE\n"));

        let f = diff(&d, "f.txt", false);
        let picked = vec![at(&f, "del", "l5"), at(&f, "add", "FIVE")];

        // The file changes underneath the rendered diff. The stale indices would
        // still resolve against the fresh diff and apply cleanly — only the
        // fingerprint catches that they now mean different lines.
        write(&d, "f.txt", "totally different\n");
        assert!(apply_with(&d, "f.txt", false, &picked, "stage", &f.hash).is_err());
        assert_eq!(indexed(&d, "f.txt"), numbered(1..=20));
    }
}
