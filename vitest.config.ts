import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Kept separate from vite.config.ts on purpose: that config exists to serve the
// Tauri shell (fixed port, HMR host, src-tauri watch rules) and none of it
// applies here. Vitest replaces rather than merges a root vite config when this
// file is present, so the alias and the React plugin are restated.
export default defineConfig({
  plugins: [react()],

  resolve: {
    alias: {
      "@": new URL("./src", import.meta.url).pathname,
    },
  },

  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
    // Call history resets between tests; the module mocks installed in setup.ts
    // keep their implementations.
    clearMocks: true,
    coverage: {
      provider: "v8",
      include: ["src/store/**", "src/components/**", "src/hooks/**"],
      // Presentation-only modules: nothing to assert that isn't a snapshot of
      // Tailwind classes, which would break on every restyle.
      exclude: ["src/components/shared/icons.tsx", "src/components/shared/identityIcons.tsx"],
    },
  },
});
