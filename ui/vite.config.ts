import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// In development Vite serves the UI and proxies the API (and the terminal websocket)
// to a running `mros up`; start it with MROS_DEV_ORIGIN=http://127.0.0.1:5174.
const backend = process.env.MROS_BACKEND ?? "http://127.0.0.1:4801";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    host: "127.0.0.1",
    port: 5174,
    proxy: { "/api": { target: backend, ws: true, changeOrigin: false } },
  },
  build: { outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 2000 },
});
