<p align="center">
  <img src="public/icon.png" alt="GitVerse icon" width="120" />
</p>

<h1 align="center">GitVerse</h1>

<p align="center">
  A local-only, open-source desktop app for managing multiple git identities<br/>
  and switching between them from a desktop widget. No cloud. No login. No telemetry. No AI.
</p>

---

## The problem

Developers working across multiple accounts (personal, work, freelance)
constantly fight with:

- Wrong SSH key active → authentication failures
- Wrong `user.name` / `user.email` → commits under the wrong identity
- An unmanageable `~/.ssh/config`
- Manual, error-prone switching between accounts

## What GitVerse does

- Manages multiple git identities locally via SSH keypairs
- Switches the active identity with one click — updates `~/.gitconfig` and
  `~/.ssh/config`
- Puts a small widget on your desktop that shows the active identity and
  switches it
- Stores everything in plain JSON on your machine — nothing leaves the device

It is **not** a git client, so keep using the one you like. It does **not** do
cloud sync, PR management, AI features, logins, or
telemetry — and never will. See [BRIEF.md](./BRIEF.md) for the full scope.

## Features

- **Identity management** — create and store multiple profiles backed by SSH
  keypairs, generated via the system `ssh-keygen`.
- **One-click switching** — activate a profile to update `~/.gitconfig` and
  `~/.ssh/config` instantly.
- **Desktop widget** — see the active identity and switch with one click. On
  macOS it is a native widget from the system gallery; on Windows and Linux it
  is a small window that stays on top.
- **Native menu** and a focused, dark-only interface.

## Tech stack

- **Tauri v2** — Rust backend, native desktop shell
- **React 19 + TypeScript** — frontend, built with **Vite 7**
- **Zustand** — frontend state management
- **Tailwind CSS v4** — styling, dark mode only

All git and SSH operations shell out to the system `git` and `ssh-keygen` —
GitVerse never reimplements git internals or bundles a git library.

## Download

Grab the latest build from the
[releases page](https://github.com/najamulsaqib/gitverse/releases).
Installers are available for macOS (Intel + Apple Silicon), Linux, and Windows.

## Development

```bash
npm install
npm run start
```

Other useful commands:

```bash
npm run build               # tsc + vite build (frontend only)
cd src-tauri && cargo check # type-check the Rust backend
```

## Status

Latest release: 0.1.1. See [CHANGELOG.md](./CHANGELOG.md) for what shipped.

## License

[MIT](./LICENSE)

## Installing on macOS

GitVerse is currently unsigned (no Apple Developer certificate). macOS will block it on first launch.

**Fix it with one command:**

```bash
xattr -cr /Applications/GitVerse.app
```

Then open it normally.

**Or via System Settings:**
Right-click the app → Open → click **Open Anyway** when prompted.

This is a one-time step. The app runs normally after that.

## Adding the macOS widget

Requires macOS 14 or later.

1. Move GitVerse to `/Applications`, replacing any older copy, and open it once.
   A second copy elsewhere on your Mac can stop the widget from updating.
2. Right-click the desktop and choose **Edit Widgets**.
3. Search for **GitVerse** and add the medium or large size. Click a profile to
   switch to it, without opening GitVerse. Clicking empty space opens the app.

The small size shows the active profile and switches to the next one when
clicked.
