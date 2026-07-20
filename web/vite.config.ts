import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { TanStackRouterVite } from "@tanstack/router-vite-plugin";
import { spawn } from "node:child_process";
import path from "node:path";

function codegenWatch(): Plugin {
  let started = false;
  return {
    name: "graphql-codegen-watch",
    configureServer() {
      if (!started) {
        started = true;
        spawn("pnpm", ["codegen:watch"], {
          stdio: "inherit",
          cwd: import.meta.dirname,
        });
      }
    },
  };
}

const daemonUrl = process.env.MAST_DAEMON_URL ?? "http://localhost:3030";

export default defineConfig({
  plugins: [TanStackRouterVite(), codegenWatch(), react()],
  resolve: {
    alias: { "@": path.resolve(__dirname, "./src") },
  },
  build: {
    outDir: "dist",
    // Source maps double the bytes served to users. Emit them only on
    // demand (DEBUG_BUILD=true) so production bundles stay lean.
    sourcemap: process.env.DEBUG_BUILD === "true",
    rollupOptions: {
      output: {
        // Keep the heavy graph stack (xyflow + dagre + d3) out of the
        // entry chunk so routes that never render a graph (e.g. /board)
        // don't pay for it, and split React into a long-lived vendor
        // chunk that survives app-code redeploys for better caching.
        manualChunks: {
          "graph-vendor": [
            "@xyflow/react",
            "@dagrejs/dagre",
            "d3-force",
            "d3-polygon",
            "d3-shape",
          ],
          "react-vendor": ["react", "react-dom"],
        },
      },
    },
  },
  server: {
    port: 5173,
    proxy: {
      "/graphql": { target: daemonUrl, changeOrigin: true },
    },
  },
});
