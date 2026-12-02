import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The Tauri shell (app/src-tauri/tauri.conf.json) expects the dev server on
// port 5173 and the built UI in dist/.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
});
