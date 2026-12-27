import { defineConfig } from "@playwright/test";
export default defineConfig({
  workers: 1,
  timeout: 150000,
  expect: { timeout: 16000 },
  use: {
    baseURL: "http://127.0.0.1:18326",
    channel: process.env.PW_CHANNEL || "chrome",
    viewport: { width: 1440, height: 940 },
    trace: "off",
  },
  webServer: {
    command:
      (process.platform === "win32"
        ? "target\\debug\\enishi.exe"
        : "./target/debug/enishi") + " serve --port 18326",
    cwd: "..",
    url: "http://127.0.0.1:18326",
    timeout: 30000,
  },
});
