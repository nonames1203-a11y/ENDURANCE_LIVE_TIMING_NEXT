import { defineConfig } from "vite";

// Keep the CEF-compatible target explicit until the actual FiveM runtime matrix is tested.
export default defineConfig({
  build: {
    target: "chrome100",
    sourcemap: true,
  },
});
