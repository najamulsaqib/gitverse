import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// Tauri's IPC bridge only exists inside the app shell — in jsdom there is no
// `window.__TAURI_INTERNALS__`, and an unmocked `invoke` hangs rather than
// failing. Stub the transport once, loudly: tests are meant to mock the typed
// wrappers in `@/hooks/*`, which is the seam the stores actually depend on, so
// reaching the raw transport means a test forgot one.
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn((cmd: string) =>
    Promise.reject(new Error(`Unmocked Tauri command "${cmd}" — mock the @/hooks wrapper instead.`)),
  ),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

// jsdom has no layout engine, so scroll positioning is a no-op rather than a
// crash. Components that place the viewport still run their code paths.
Element.prototype.scrollIntoView = vi.fn();

// Progressive diff rendering observes a sentinel; without this, jsdom throws on
// construction and every DiffView test fails for an unrelated reason.
globalThis.IntersectionObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
  root = null;
  rootMargin = "";
  thresholds = [];
} as unknown as typeof IntersectionObserver;

afterEach(cleanup);
