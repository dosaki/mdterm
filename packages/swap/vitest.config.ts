import { defineConfig } from "vitest/config";

// Playwright's overlay checks (test/*.spec.ts) run with `pnpm test:e2e`.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"] },
});
