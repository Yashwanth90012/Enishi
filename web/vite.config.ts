import { defineConfig } from "vite";
import { readFileSync } from "node:fs";
const notes = readFileSync(
  new URL("../docs/PASSPORT.md", import.meta.url),
  "utf8",
).split("## Measurements")[1];
const context = notes
  .split(/\r?\n/)
  .find((line) => line.startsWith("Run "))
  ?.split(". ")
  .slice(1)
  .join(". ");
const records = notes
  .split(/\r?\n/)
  .filter((line) => line.startsWith("|") && line.includes("µs"))
  .map((line) =>
    line
      .split("|")
      .slice(1, -1)
      .map((field) => field.trim()),
  );
if (!context || !records.length)
  throw new Error("Missing recorded passport measurements");
export default defineConfig({
  define: { __PASSPORT_BENCH__: JSON.stringify({ context, records }) },
  server: {
    proxy: {
      "/live": "http://127.0.0.1:8000",
      "/receipt": "http://127.0.0.1:8000",
      "/.well-known": "http://127.0.0.1:8000",
      "/health": "http://127.0.0.1:8000",
    },
  },
});
