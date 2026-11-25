import { defineConfig } from "@playwright/test";
// Keep UI tests independent from a running Tauri development server.
export default defineConfig({ testDir: "./tests", use: { baseURL: "http://127.0.0.1:1430", viewport: { width: 1600, height: 900 }, launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE || "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" } }, webServer: { command: "npm run dev -- --host 127.0.0.1 --port 1430", url: "http://127.0.0.1:1430", reuseExistingServer: !process.env.CI } });
