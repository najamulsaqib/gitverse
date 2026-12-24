# GitVerse — Project Brief

> A local-only, open-source desktop app for managing multiple git identities
> and switching between them from a desktop widget.
> No cloud. No login. No telemetry. Fully in the developer's control.

---

## The Problem

Developers working across multiple accounts (personal, work, freelance) constantly fight with:

- Wrong SSH key active → authentication failures
- Wrong `user.name` / `user.email` → commits under the wrong identity
- `~/.ssh/config` becoming unmanageable over time
- Switching between accounts is manual, error-prone, and tedious

GitVerse solves exactly this, and nothing else.

---

## Scope

1. **Profile management** — create, edit, and delete git identities, each backed by an SSH keypair.
2. **Desktop widget** — shows the active profile and switches to another in one click. On macOS it is a native widget from the system gallery; on Windows and Linux it is a small always-on-top window.

### Out of scope

GitVerse is not a git client. An earlier version included repository, branch, commit, diff, stash, and history views; these were removed because established git clients already do that job well. Don't add them back.

Also permanently out of scope: cloud sync, AI features, PR / issue management, login or OAuth, telemetry, notifications.

---

## How Identity Switching Works

When a profile is activated, the app:

1. Updates `~/.gitconfig` → sets `user.name` and `user.email` via `git config --global`
2. Updates the GitVerse-managed block in `~/.ssh/config` → points `IdentityFile` to the profile's SSH key
3. Refreshes the SSH agent → `ssh-add -D`, then `ssh-add <key_path>`

---

## The Widget

### macOS

A WidgetKit extension written in Swift (`src-tauri/macos-widget/`), bundled in the app's `Contents/PlugIns`. It needs macOS 14 or later.

- **Reading:** WidgetKit extensions are sandboxed. An entitlement gives this one read-only access to `~/.gitverse/`, and nothing else in the home folder.
- **Switching:** a click runs an App Intent inside the widget, so GitVerse never opens. The sandbox keeps the widget itself away from git and `~/.ssh`, so the intent asks a small XPC service bundled with it, which only the widget can reach, to run `gitverse --switch <profile>`. That does the switch without a window or Dock icon and quits. If GitVerse is open, it is told to refresh. If the switch fails, the widget shows why for a few seconds.
- **Refreshing:** the app and the widget's own clicks ask WidgetKit to reload the widget after every profile change.
- **Icons:** `macos-widget/icons.mjs` renders the app's React icons to SVG files at build time, so both always look the same.
- **Building:** `macos-widget/build.sh` runs before bundling and needs only the Xcode Command Line Tools and the app's own `node_modules`.

The small size is a single click target, so it shows the active profile and switches to the next one. Medium lists up to 3 profiles and large up to 6.

### Windows and Linux

A second app window: frameless, draggable, always on top. It loads the same frontend as the main window, and the window label decides what is rendered. Its height follows the number of profiles, and it is hidden while there are none. Closing the main window leaves it running; when neither window is open, the app quits.

---

## Local Data Files

```
~/.gitverse/
  profiles.json    ← saved identities (name, email, SSH key name, host, colour) and the active one
  widget.json      ← Windows / Linux: whether the widget is shown, and where
```

Plain human-readable JSON that the developer owns.

---

## Tech Stack

| Layer         | Choice                 |
| ------------- | ---------------------- |
| Desktop shell | **Tauri v2**           |
| Backend       | **Rust**               |
| Frontend      | **React + TypeScript** |
| State         | **Zustand**            |
| Styling       | **Tailwind CSS**       |
| Distribution  | **GitHub Releases**    |

Git and SSH operations shell out to the system's `git`, `ssh-keygen`, and `ssh-add`.

---

## Principles

- **Local only.** All profile data lives on the developer's machine.
- **Transparent.** The config files are plain JSON anyone can read and edit.
- **Focused.** Features are added only if they make managing or switching identities better.
- **Open source.** MIT licensed. No paid tier, no upsell, no premium features.
