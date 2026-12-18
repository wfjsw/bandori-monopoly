import assert from "node:assert/strict";
import test from "node:test";
import { registerHooks } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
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
    return nextLoad(url, context);
  },
});

const { loginUrl, safeLocalPath } = await import("./oidc.ts");

test("safeLocalPath keeps only local paths", () => {
  assert.equal(safeLocalPath("/deck?slot=1#cards"), "/deck?slot=1#cards");
  assert.equal(safeLocalPath("//evil.example/path"), "/");
  assert.equal(safeLocalPath("https://evil.example/path"), "/");
  assert.equal(safeLocalPath("/\\evil.example"), "/");
  assert.equal(safeLocalPath("deck"), "/");
  assert.equal(loginUrl("/deck?slot=1"), "/api/auth/login?return_to=%2Fdeck%3Fslot%3D1");
});

test("session and cloud operations use the same-origin CSRF contract", async () => {
  const original = globalThis.fetch;
  const calls: { url: string; init?: RequestInit }[] = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify({ authenticated: true, ok: true, revision: 2 }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  try {
    const { getSession, getCloudProfile, importCloudProfile, updateCloudProfile, logout } = await import("./oidc.ts");
    assert.equal((await getSession()).authenticated, true);
    await getCloudProfile();
    await importCloudProfile({ playerName: "Guest" }, "csrf");
    await updateCloudProfile({ playerName: "Guest" }, 1, "csrf");
    await logout("csrf");
    assert.equal(calls[0].init?.credentials, "same-origin");
    assert.equal(calls[1].url, "/api/profile");
    assert.equal(calls[1].init?.credentials, "same-origin");
    assert.equal(calls[2].url, "/api/auth/profile/import");
    assert.equal(calls[2].init?.headers?.["X-CSRF-Token"], "csrf");
    assert.equal(calls[2].init?.body, JSON.stringify({ profile: JSON.stringify({ playerName: "Guest" }) }));
    assert.equal(calls[3].url, "/api/profile");
    assert.equal(calls[3].init?.method, "PUT");
    assert.equal(calls[3].init?.headers?.["X-CSRF-Token"], "csrf");
    assert.equal(calls[3].init?.body, JSON.stringify({ profile: JSON.stringify({ playerName: "Guest" }), baseRevision: 1 }));
    assert.equal(calls[4].url, "/api/auth/logout");
    assert.equal(calls[4].init?.headers?.["X-CSRF-Token"], "csrf");
  } finally {
    globalThis.fetch = original;
  }
});
