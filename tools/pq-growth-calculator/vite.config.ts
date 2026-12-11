import { defineConfig } from "vite";
import { viteSingleFile } from "vite-plugin-singlefile";

// One self-contained dist/index.html: opens from disk, or serves from any path.
export default defineConfig({
  base: "./",
  plugins: [viteSingleFile()],
  build: { outDir: "dist" },
  // Bind to every interface at a fixed port so the dev server can be forwarded
  // out of a container (VS Code Ports panel, or docker -p 5173:5173).
  server: { host: true, port: 5173, strictPort: true },
});
