// Focused React component tests without a browser or an extra test dependency.
// Node strips ordinary TypeScript; Rspack's existing SWC handles TSX and CSS.
import { existsSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { experiments } from "@rspack/core";

export function installReactLoader(): void {
  const g = globalThis as typeof globalThis & { localStorage?: Storage };
  if (!g.localStorage) {
    const values = new Map<string, string>();
    g.localStorage = {
      get length() { return values.size; },
      clear: () => values.clear(),
      getItem: (key) => values.get(key) ?? null,
      key: (index) => [...values.keys()][index] ?? null,
      removeItem: (key) => { values.delete(key); },
      setItem: (key, value) => { values.set(key, value); },
    };
  }
  if (!globalThis.location) (globalThis as typeof globalThis & { location: unknown }).location = new URL("https://game.invalid/menu");
  if (!globalThis.window) (globalThis as typeof globalThis & { window: unknown }).window = globalThis;
  if (!globalThis.addEventListener) (globalThis as typeof globalThis & { addEventListener: unknown }).addEventListener = () => {};
  if (!globalThis.document) {
    (globalThis as typeof globalThis & { document: unknown }).document = { documentElement: { lang: "zh-CN" } };
  }
  registerHooks({
    resolve(specifier, context, nextResolve) {
      if (specifier.endsWith(".css")) return { url: `css:${specifier}`, shortCircuit: true };
      if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.[cm]?[jt]sx?$/.test(specifier)) {
        const base = path.resolve(path.dirname(fileURLToPath(context.parentURL)), specifier);
        for (const ext of [".ts", ".tsx", ".js", ".mjs", ".jsx", "/index.ts", "/index.tsx"]) {
          if (existsSync(base + ext)) return nextResolve(pathToFileURL(base + ext).href, context);
        }
      }
      return nextResolve(specifier, context);
    },
    load(url, context, nextLoad) {
      if (/\.(webp|png|jpe?g|gif|svg)(\?|$)/.test(url)) return { format: "module", source: "export default \"\";", shortCircuit: true };
      if (url.startsWith("css:")) {
        return { format: "module", source: 'export default new Proxy({}, { get: (_, key) => String(key) });', shortCircuit: true };
      }
      if (url.endsWith(".json")) {
        return { format: "module", source: `export default ${readFileSync(fileURLToPath(url), "utf8")};`, shortCircuit: true };
      }
      if (url.endsWith(".tsx")) {
        const source = experiments.swc.transformSync(readFileSync(fileURLToPath(url), "utf8"), {
          jsc: { parser: { syntax: "typescript", tsx: true }, transform: { react: { runtime: "automatic" } }, target: "es2022" },
          module: { type: "es6" },
        }).code;
        return { format: "module", source, shortCircuit: true };
      }
      return nextLoad(url, context);
    },
  });
}
