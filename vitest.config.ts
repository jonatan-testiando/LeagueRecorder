import { defineConfig } from "vitest/config";

// Separado de vite.config.ts a propósito: los tests no necesitan los plugins de
// la app ni el servidor de Tauri. Por defecto corren en Node; los que tocan
// `document` piden jsdom con `// @vitest-environment jsdom` en el propio fichero.
export default defineConfig({
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
