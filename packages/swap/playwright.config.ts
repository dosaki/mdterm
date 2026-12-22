import { defineConfig, devices } from "@playwright/test";

// The overlay checks run in WebKit: the app runs in macOS's WKWebView, and
// WebKit reproduces its layout.
export default defineConfig({
  testDir: "test",
  testMatch: "*.spec.ts",
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: { baseURL: "http://localhost:4179", viewport: { width: 1000, height: 900 } },
  projects: [{ name: "webkit", use: { ...devices["Desktop Safari"], viewport: { width: 1000, height: 900 } } }],
  webServer: {
    command: "vite test/page --port 4179 --strictPort",
    url: "http://localhost:4179",
    reuseExistingServer: !process.env.CI,
  },
});
