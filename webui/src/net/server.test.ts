import assert from "node:assert/strict";
import test from "node:test";
import { registerHooks } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

(globalThis as typeof globalThis & { localStorage: Storage }).localStorage = {
  getItem: () => null,
  setItem: () => {},
  removeItem: () => {},
  clear: () => {},
  key: () => null,
  length: 0,
} as Storage;
(globalThis as typeof globalThis & { location: URL }).location = new URL("https://bm.piggy.link/menu");
(globalThis as typeof globalThis & { window: unknown }).window = globalThis;
if (!globalThis.document) (globalThis as typeof globalThis & { document: unknown }).document = { documentElement: { lang: "zh-CN" } };

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.[cm]?[jt]sx?$/.test(specifier)) {
      const base = path.resolve(path.dirname(fileURLToPath(context.parentURL)), specifier);
      for (const ext of [".ts", "/index.ts"]) if (existsSync(base + ext)) return nextResolve(pathToFileURL(base + ext).href, context);
    }
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url.endsWith(".json")) return { format: "module", source: `export default ${readFileSync(fileURLToPath(url), "utf8")};`, shortCircuit: true };
    if (url.endsWith("/server.ts")) {
      const game = JSON.stringify("https://bm-game.piggy.link");
      return {
        format: "module-typescript",
        source: readFileSync(fileURLToPath(url), "utf8").replaceAll("import.meta.env?.BM_GAME", game),
        shortCircuit: true,
      };
    }
    return nextLoad(url, context);
  },
});

const server = await import("./server.ts");

test("build-time BM_GAME is the default without changing stored overrides", () => {
  const game = "https://bm-game.piggy.link";
  assert.equal(server.resolveServerBase("", game), game);
  assert.equal(server.resolveServerBase("https://custom.example", game), "https://custom.example");
  assert.equal(server.resolveServerBase("not a url", game), game);
  assert.equal(server.serverBase(), game);
});

test("clearing the server override returns to the build-time game origin", () => {
  server.setServer("https://custom.example");
  assert.equal(server.serverBase(), "https://custom.example");
  server.setServer(null);
  assert.equal(server.serverBase(), "https://bm-game.piggy.link");
});
