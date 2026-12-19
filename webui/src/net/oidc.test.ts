import assert from "node:assert/strict";
import test from "node:test";
import { registerHooks } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const memory = new Map<string, string>();
const storage: Storage = {
  get length() { return memory.size; },
  clear: () => memory.clear(),
  getItem: (key) => memory.get(key) ?? null,
  key: (index) => [...memory.keys()][index] ?? null,
  removeItem: (key) => { memory.delete(key); },
  setItem: (key, value) => { memory.set(key, String(value)); },
};
(globalThis as typeof globalThis & { localStorage: Storage }).localStorage = storage;
let href = "https://bm.piggy.link/menu";
const location = {
  get href() { return href; },
  get pathname() { return new URL(href).pathname; },
  get search() { return new URL(href).search; },
  get hash() { return new URL(href).hash; },
  get origin() { return new URL(href).origin; },
  assign: (next: string) => { href = new URL(next, href).href; },
};
(globalThis as typeof globalThis & { location: typeof location }).location = location;
const replaced: string[] = [];
(globalThis as typeof globalThis & { history: unknown }).history = {
  replaceState: (_state: unknown, _title: string, url: string) => { replaced.push(url); href = new URL(url, href).href; },
};
if (!globalThis.document) (globalThis as typeof globalThis & { document: unknown }).document = { documentElement: { lang: "zh-CN" } };

// Keep this test independent of the deployment's BM_PROFILE default, while
// asserting the production key is the one used by the built application.
const PROFILE_BASE = "https://bm-profile.piggy.link";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "../core/store" && context.parentURL?.endsWith("/net/profile.ts")) {
      return { url: `data:text/javascript,${encodeURIComponent('export function getProfile(){ return { playerName: "Uploader" }; }')}`, shortCircuit: true };
    }
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.[cm]?[jt]sx?$/.test(specifier)) {
      const base = path.resolve(path.dirname(fileURLToPath(context.parentURL)), specifier);
      for (const ext of [".ts", "/index.ts"]) if (existsSync(base + ext)) return nextResolve(pathToFileURL(base + ext).href, context);
    }
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url.endsWith(".json")) return { format: "module", source: `export default ${readFileSync(fileURLToPath(url), "utf8")};`, shortCircuit: true };
    if (url.endsWith("/profile.ts")) {
      return { format: "module-typescript", source: readFileSync(fileURLToPath(url), "utf8").replace("import.meta.env?.BM_PROFILE", JSON.stringify(PROFILE_BASE)), shortCircuit: true };
    }
    return nextLoad(url, context);
  },
});

const oidc = await import("./oidc.ts");
const TOKEN_KEY = "bm.profileSession:" + PROFILE_BASE;

test("safeLocalPath keeps only local paths", () => {
  assert.equal(oidc.safeLocalPath("/deck?slot=1#cards"), "/deck?slot=1#cards");
  assert.equal(oidc.safeLocalPath("//evil.example/path"), "/");
  assert.equal(oidc.safeLocalPath("https://evil.example/path"), "/");
  assert.equal(oidc.safeLocalPath("/\\evil.example"), "/");
  assert.equal(oidc.safeLocalPath("deck"), "/");
  assert.equal(
    oidc.loginUrl("/deck?slot=1"),
    PROFILE_BASE + "/api/auth/login?return_to=%2Fdeck%3Fslot%3D1&app_origin=https%3A%2F%2Fbm.piggy.link",
  );
});

test("loginUrl strips stale session_id parameters and sends the initiating origin", () => {
  href = "https://preview-1234.bandori-monopoly-preview.pages.dev/menu?x=1";
  const url = oidc.loginUrl("/deck?session_id=attacker&slot=1&session%5Fid=again#cards");
  assert.equal(
    url,
    PROFILE_BASE + "/api/auth/login?return_to=%2Fdeck%3Fslot%3D1%23cards&app_origin=https%3A%2F%2Fpreview-1234.bandori-monopoly-preview.pages.dev",
  );
  assert.ok(!url.includes("attacker"));
  href = "https://bm.piggy.link/menu";
});

test("login() does not carry a stale session_id into the login return path", () => {
  href = "https://preview-4321.bandori-monopoly-preview.pages.dev/menu?session_id=attacker&x=1#deck";
  oidc.login();
  const assigned = new URL(href);
  assert.equal(assigned.origin, PROFILE_BASE);
  assert.equal(assigned.pathname, "/api/auth/login");
  assert.equal(assigned.searchParams.get("return_to"), "/menu?x=1#deck");
  assert.equal(
    assigned.searchParams.get("app_origin"),
    "https://preview-4321.bandori-monopoly-preview.pages.dev",
  );
  assert.ok(!href.includes("attacker"));
  href = "https://bm.piggy.link/menu";
});

test("consumeSessionId takes the last token and removes every occurrence", async () => {
  const original = globalThis.fetch;
  globalThis.fetch = async () => new Response(JSON.stringify({ authenticated: true }), { status: 200, headers: { "Content-Type": "application/json" } });
  try {
    storage.clear();
    replaced.length = 0;
    href = "https://preview.example.pages.dev/menu?session_id=attacker&x=1&session%5Fid=server-token#deck";
    await oidc.getSession();
    assert.equal(storage.getItem(TOKEN_KEY), "server-token");
    assert.equal(href, "https://preview.example.pages.dev/menu?x=1#deck");
    assert.deepEqual(replaced, ["/menu?x=1#deck"]);
    // Empty reserved params are still removed and do not erase a stored token.
    replaced.length = 0;
    href = "https://preview.example.pages.dev/menu?session_id=&x=2";
    await oidc.getSession();
    assert.equal(storage.getItem(TOKEN_KEY), "server-token");
    assert.equal(href, "https://preview.example.pages.dev/menu?x=2");
    assert.deepEqual(replaced, ["/menu?x=2"]);
  } finally {
    globalThis.fetch = original;
    href = "https://bm.piggy.link/menu";
  }
});

test("session and cloud operations use the CSRF contract", async () => {
  const original = globalThis.fetch;
  const calls: { url: string; init?: RequestInit }[] = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify({ authenticated: true, ok: true, revision: 2 }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  try {
    storage.clear();
    assert.equal((await oidc.getSession()).authenticated, true);
    await oidc.getCloudProfile();
    await oidc.importCloudProfile({ playerName: "Guest" }, "csrf");
    await oidc.updateCloudProfile({ playerName: "Guest" }, 1, "csrf");
    await oidc.logout("csrf");
    assert.equal(calls[0].init?.credentials, "include");
    assert.equal(calls[1].url, PROFILE_BASE + "/api/profile");
    assert.equal(calls[1].init?.credentials, "include");
    assert.equal(calls[2].url, PROFILE_BASE + "/api/auth/profile/import");
    assert.equal(calls[2].init?.headers?.["X-CSRF-Token"], "csrf");
    assert.equal(calls[2].init?.body, JSON.stringify({ profile: JSON.stringify({ playerName: "Guest" }) }));
    assert.equal(calls[3].url, PROFILE_BASE + "/api/profile");
    assert.equal(calls[3].init?.method, "PUT");
    assert.equal(calls[3].init?.headers?.["X-CSRF-Token"], "csrf");
    assert.equal(calls[3].init?.body, JSON.stringify({ profile: JSON.stringify({ playerName: "Guest" }), baseRevision: 1 }));
    assert.equal(calls[4].url, PROFILE_BASE + "/api/auth/logout");
    assert.equal(calls[4].init?.headers?.["X-CSRF-Token"], "csrf");
  } finally {
    globalThis.fetch = original;
  }
});

test("production key stores the opaque session and consumes session_id before requests", async () => {
  const original = globalThis.fetch;
  const calls: { url: string; init?: RequestInit }[] = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify({ authenticated: true, ok: true }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  try {
    storage.clear();
    replaced.length = 0;
    href = `https://bm.piggy.link/menu?session_id=opaque-session&x=1`;
    await oidc.getSession();
    assert.equal(storage.getItem(TOKEN_KEY), "opaque-session");
    assert.equal(href, "https://bm.piggy.link/menu?x=1");
    assert.deepEqual(replaced, ["/menu?x=1"]);
    assert.ok(calls.every((call) => {
      const auth = new Headers(call.init?.headers).get("authorization");
      return auth === null || auth === "Bearer opaque-session";
    }));
    assert.equal(new Headers(calls[0].init?.headers).get("authorization"), "Bearer opaque-session");
  } finally {
    globalThis.fetch = original;
  }
});

test("cookie-only session response persists the server token", async () => {
  const original = globalThis.fetch;
  globalThis.fetch = async () => new Response(JSON.stringify({ authenticated: true, token: "cookie-session" }), { status: 200, headers: { "Content-Type": "application/json" } });
  try {
    storage.clear();
    await oidc.getSession();
    assert.equal(storage.getItem(TOKEN_KEY), "cookie-session");
  } finally {
    globalThis.fetch = original;
  }
});

test("logout clears the token only after confirmed logout", async () => {
  const original = globalThis.fetch;
  storage.clear();
  storage.setItem(TOKEN_KEY, "old-session");
  globalThis.fetch = async () => new Response("{}", { status: 403 });
  await assert.rejects(() => oidc.logout("csrf"));
  assert.equal(storage.getItem(TOKEN_KEY), "old-session");
  globalThis.fetch = async () => new Response(JSON.stringify({ ok: true }), { status: 200, headers: { "Content-Type": "application/json" } });
  try {
    await oidc.logout("csrf");
    assert.equal(storage.getItem(TOKEN_KEY), null);
  } finally {
    globalThis.fetch = original;
  }
});


test("upload uses the shared opaque Bearer and does not require a cookie", async () => {
  const originalFetch = globalThis.fetch;
  const originalSession = globalThis.sessionStorage;
  const calls: { url: string; init?: RequestInit }[] = [];
  globalThis.sessionStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {}, clear: () => {}, key: () => null, length: 0 } as Storage;
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response(JSON.stringify({ id: "u1", name: "rules.wasm", url: "/uploads/u1/rules.wasm" }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  try {
    storage.clear();
    storage.setItem(TOKEN_KEY, "upload-session");
    const profile = await import("./profile.ts");
    const result = await profile.uploadGameData(new Blob(["bytes"], { type: "application/wasm" }), "ruleset");
    assert.equal(result?.id, "u1");
    assert.equal(calls.length, 1);
    assert.equal(new Headers(calls[0].init?.headers).get("authorization"), "Bearer upload-session");
    assert.equal(calls[0].init?.credentials, "include");
  } finally {
    globalThis.fetch = originalFetch;
    globalThis.sessionStorage = originalSession;
  }
});
