import { viteStaticCopy } from "vite-plugin-static-copy";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [react(), tailwindcss(), viteStaticCopy({
    targets: ["cmaps", "standard_fonts"].map(dir => ({ src: "node_modules/pdfjs-dist/" + dir, dest: "pdf" })),
  })],
  build: { rollupOptions: { output: { manualChunks: { pinyin: ["pinyin-pro"] } } } },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
