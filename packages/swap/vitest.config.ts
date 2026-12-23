import { defineConfig } from "vitest/config";

// Playwright's overlay checks (test/*.spec.ts) run with `pnpm test:e2e`.
export default defineConfig({
  // Replaying a recorded session takes about 1 s here and several on a
  // Windows CI runner.
  test: { include: ["test/**/*.test.ts"], testTimeout: 30_000 },
});
