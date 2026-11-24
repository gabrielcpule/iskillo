// PROTOTYPE: throwaway Vite config for the iskillo UI prototype.
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  server: { port: 5199 },
});
