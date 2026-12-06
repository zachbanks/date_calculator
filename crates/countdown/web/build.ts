/** Bundles src/main.ts into ../assets/app.js. Run with `npm run build`. */
import { build } from "esbuild";

await build({
  entryPoints: ["src/main.ts"],
  bundle: true,
  format: "iife",
  target: "es2022",
  outfile: "../assets/app.js",
  banner: { js: "// Generated from crates/countdown/web/src by npm run build. Do not edit." },
  logLevel: "warning",
});
