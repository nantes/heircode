import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";
export default defineConfig({
  build: {
    rolldownOptions: {
      input: {
        main: fileURLToPath(new URL("./index.html", import.meta.url)),
        hostedSession: fileURLToPath(new URL("./hosted-session.html", import.meta.url)),
        rankedQueue: fileURLToPath(new URL("./ranked-queue.html", import.meta.url)),
      },
    },
  },
});
