// U1.2: the component gallery's server, for the component tests only (docs/U1-2-COMPONENTS.md). It
// serves ui/gallery, which imports the app's components and theme; it is never part of the app's
// build (ui/dist), and it talks to no MROS.
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";

export default defineConfig({
  root: fileURLToPath(new URL("./gallery", import.meta.url)),
  plugins: [react(), tailwindcss()],
  server: { host: "127.0.0.1", port: 5181, strictPort: true, fs: { allow: [fileURLToPath(new URL(".", import.meta.url))] } },
});
