# GitVerse

Local-only, open-source desktop app for managing multiple git identities (SSH
keypairs) and switching between them from a desktop widget. It is not a git
client: no repo, branch, commit, or stash features. No cloud, no login, no
telemetry, no AI features. Full scope: [BRIEF.md](./BRIEF.md).

## Stack

- **Tauri v2** (Rust backend) + **React 19 + TypeScript** (Vite 7 frontend)
- **Zustand** for frontend state
- **Tailwind CSS v4** via `@tailwindcss/vite` — dark mode only

## Non-negotiable principles

- **Local only.** All persisted data lives in `~/.gitverse/profiles.json` and
  `~/.gitverse/widget.json` — plain JSON, no database, nothing leaves the device.
- **Wrap, don't reimplement.** Every git/SSH operation shells out to the
  system's `git` and `ssh-keygen` binaries via `std::process::Command`. Never
  reimplement git internals or bundle a git library.
- **No cloud sync, AI, telemetry, login, or notifications.** Ever. If a task
  seems to need one of these, stop and flag it instead of adding it.
- **Dark mode only.** `color-scheme: dark` is set globally in `src/App.css`.
  Don't add Tailwind `dark:` variants or any light-theme styles — use the
  palette defined via `@theme` in `src/App.css` (sampled from
  `public/icon.svg`): `bg` (#0f0e1a), `surface`, `border`, `indigo` /
  `indigo-light`, and `teal` / `teal-light` as accents, e.g. `bg-bg`,
  `text-teal`.
- **Use the `@/` import alias for everything under `src/`** (e.g.
  `import { useProfile } from "@/hooks/useProfile"`), never relative `./` or
  `../` paths. Configured in `tsconfig.json` (`paths`) and `vite.config.ts`
  (`resolve.alias`).

## Layout

- `src-tauri/src/`
  - `lib.rs` — builds the app: menu, window events, command registration
  - `instance.rs` — macOS: `gitverse --switch <id>`, which the widget runs to
    switch without opening the app, and keeping a single copy running (elsewhere
    `tauri-plugin-single-instance` does that)
  - `models.rs` — shared structs (Profile, SshKeyInfo, WidgetPrefs) — keep field
    names in sync with `src/types/index.ts` (use
    `#[serde(rename_all = "camelCase")]`)
  - `commands/` — one module per domain: `profiles`, `ssh`, `config`, `widget`
- `src/`
  - `main.tsx` — renders `App` or `Widget` depending on the window label
  - `components/` — one folder per feature (Profiles, ProfileSetup, SetupGate,
    Widget, shared/)
  - `store/` — Zustand slices (`profiles.ts`, `ui.ts`)
  - `hooks/` — typed wrappers around `invoke()` and events (`useProfile.ts`,
    `useWidget.ts`)
  - `types/` — shared TS types mirroring the Rust models

- `src-tauri/macos-widget/` — the macOS widget: a WidgetKit extension in Swift,
  built by `build.sh` during `tauri build` (config in `tauri.macos.conf.json`).
  `Reload.swift` is linked into the app itself by `build.rs`. Keep `Profile` in
  `Sources/Profiles.swift` in sync with `models.rs`, the colours in
  `Sources/Views.swift` in sync with `App.css` and `Avatar.tsx`, and
  `Metadata.appintents` in sync with `SwitchIntent` in `Sources/Switch.swift`.
  Icons need no upkeep: `icons.mjs` renders the app's own at build time.
  Rows must stay `Button(intent:)`: a `Link` always opens the app.

The floating widget window is Windows / Linux only (`widget::NATIVE`). Row and
header heights in `components/Widget/Widget.tsx` are mirrored as
constants in `commands/widget.rs`, which sizes the window. Change them together.

## Dev commands

```bash
npm run tauri dev              # run the app (Rust + frontend, hot reload)
npm run build                  # tsc + vite build (frontend only)
cd src-tauri && cargo check    # type-check the Rust backend
npm run tauri build -- --bundles app   # macOS: the only way to get the widget
```

## Known pins

- `time` is pinned to `0.3.47` in `src-tauri/Cargo.lock`. `0.3.48` fails to
  compile under rustc 1.95.0 (E0119 coherence conflict via `cookie`/
  `tauri-utils`). Don't let `cargo update` drift this without re-checking
  `cargo check` first.
