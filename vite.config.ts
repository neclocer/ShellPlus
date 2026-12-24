import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Один бандл на все окна: окно выбирает экран по своей метке (label).
// Тяжёлые части (редактор, терминал, 3D) грузятся отдельными чанками по требованию.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  base: "./",
  server: { port: 5173, strictPort: true },
  build: {
    target: "chrome110",
    chunkSizeWarningLimit: 1500,
  },
});
