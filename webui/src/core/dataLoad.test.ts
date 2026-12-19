// Run with: node --test webui/src/core/dataLoad.test.ts
// Focused boot/source-switch checks for ruleset/table request overlap. The
// import hooks replace browser leaves only; data.ts and rulesetLoad.ts run for
// real, including the production fetch/apply ordering.
import { strict as assert } from "node:assert";
import { existsSync } from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import { test, type TestContext } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import type * as DataModule from "./data.ts";

const STUB = new Map<string, string>();
const stub = (name: string, source: string): string => {
  const url = `stub:${name}`;
  STUB.set(url, source);
  return url;
};

registerHooks({
  resolve(specifier, context, nextResolve) {
    const stubs: Record<string, () => string> = {
      "../wasm/glue": () => stub("glue", `
        const state = () => globalThis.__dataLoadTest;
        export default (...args) => state().init(...args);
        export const data_files = () => state().glue.data_files();
        export const roster_json = () => state().glue.roster_json();
        export const load_data = (text) => state().glue.load_data(text);
        export const ruleset_reset = () => state().glue.ruleset_reset();
        export const ruleset_add = (bytes) => state().glue.ruleset_add(bytes);
        export const ruleset_precompiled = (bytes) => state().glue.ruleset_precompiled(bytes);
        export const ruleset_build = () => state().glue.ruleset_build();
      `),
      "../wasm/engine_id.json": () => stub("engine-id", "export default {};"),
      "../generated/display.json": () => stub(
        "display",
        "export default { cards: {}, personas: {}, groups: {}, events: {} };",
      ),
      "../i18n/t": () => stub("i18n", `
        export const t = (key, args) => key + (args ? ":" + JSON.stringify(args) : "");
      `),
      "../ui/Toast": () => stub(
        "toast",
        "export const toast = (text) => globalThis.__dataLoadTest.toasts.push(text);",
      ),
      "../net/server": () => stub("server", `
        const state = () => globalThis.__dataLoadTest.server;
        export const serverBase = () => state().base;
        export const buildId = () => state().build;
        export const buildNameOf = () => state().buildName;
        export const isRemote = () => state().base !== "";
        export const usesBundledRules = () => !state().base && !state().build;
        export const rulesBase = () => !state().base && !state().build
          ? "/assets/rules/"
          : state().base + "/builds/" + encodeURIComponent(state().build || "default") + "/rules/";
        export const dataBase = () => !state().base && !state().build
          ? "/data/"
          : state().base + "/builds/" + encodeURIComponent(state().build || "default") + "/data/";
        export const setServer = (base) => { state().base = base ?? ""; state().build = ""; };
        export const setBuild = (build, name = "") => {
          state().build = build ?? "";
          state().buildName = name;
        };
      `),
      "./customRules.ts": () => stub("custom-rules", `
        const state = () => globalThis.__dataLoadTest;
        export const currentCustomRules = () => state().custom;
        export const customRulesHash = (custom) => custom?.name ?? "";
        export const hydrateCustomRules = async () => {};
        export const forgetCustomRules = async () => { state().custom = null; };
        export const storeCustomRules = async (bytes, name) => {
          state().custom = { bytes, name };
          return true;
        };
      `),
      "./assets": () => stub("assets", `
        export const bandLogo = (name) => name;
        export const bandLogo2x = (name) => name;
        export const charArt = (name) => name;
        export const cardArt = (name) => name;
      `),
      "./cardFace": () => stub("card-face", "export const cardFaceTitle = (id) => id;"),
    };
    if (stubs[specifier]) return { url: stubs[specifier](), shortCircuit: true };
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.[cm]?[jt]sx?$/.test(specifier)) {
      const parent = context.parentURL ? fileURLToPath(context.parentURL) : process.cwd();
      const base = path.resolve(path.dirname(parent), specifier);
      for (const ext of [".ts", ".tsx", ".js", ".mjs", ".jsx"]) {
        const candidate = base + ext;
        if (existsSync(candidate)) return nextResolve(pathToFileURL(candidate).href, context);
      }
    }
    return nextResolve(specifier, context);
  },
  load(url, _context, nextLoad) {
    if (url.startsWith("stub:")) {
      return { format: "module", source: STUB.get(url), shortCircuit: true };
    }
    return nextLoad(url);
  },
});

interface Harness {
  init(): Promise<void>;
  glue: {
    data_files(): string;
    roster_json(): string;
    load_data(text: string): void;
    ruleset_reset(): void;
    ruleset_add(bytes: Uint8Array): void;
    ruleset_precompiled(bytes: Uint8Array): void;
    ruleset_build(): number;
  };
  server: { base: string; build: string; buildName: string };
  custom: { bytes: Uint8Array; name: string } | null;
  toasts: string[];
  loaded: Record<string, string>[];
  builds: number;
}

type FetchHandler = (url: string) => Response | Promise<Response>;

const globalHarness = globalThis as typeof globalThis & { __dataLoadTest: Harness };
const EMPTY_ROSTER = JSON.stringify({ cards: [], personas: [], groups: [], events: [] });
let importSeq = 0;

function installHarness(t: TestContext, fetchHandler: FetchHandler): Harness {
  const harness: Harness = {
    init: async () => {},
    server: { base: "", build: "", buildName: "" },
    custom: null,
    toasts: [],
    loaded: [],
    builds: 0,
    glue: {
      data_files: () => JSON.stringify(["board.json", "match_rules.json"]),
      roster_json: () => EMPTY_ROSTER,
      load_data(text) {
        harness.loaded.push(JSON.parse(text) as Record<string, string>);
      },
      ruleset_reset() {},
      ruleset_add() {},
      ruleset_precompiled() {},
      ruleset_build() {
        harness.builds++;
        return 0;
      },
    },
  };
  globalHarness.__dataLoadTest = harness;
  const originalFetch = globalThis.fetch;
  globalThis.fetch = (input, _init) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    return Promise.resolve(fetchHandler(url));
  };
  t.after(() => {
    globalThis.fetch = originalFetch;
  });
  return harness;
}

async function freshData(): Promise<DataModule> {
  return import(`./data.ts?test=${++importSeq}`) as Promise<DataModule>;
}

function json(value: unknown): Response {
  return new Response(JSON.stringify(value));
}

function successfulFetch(url: string): Response {
  if (url.endsWith("/index.json")) return json({ modules: [] });
  if (url.endsWith("/deck_book.json") || url.endsWith("/strategy_book.json")) {
    return new Response(null, { status: 404 });
  }
  if (url.endsWith("/board.json")) return json({ tiles: [] });
  if (url.endsWith("/match_rules.json")) return json({});
  if (url.endsWith("/home_lines.json") || url.endsWith("/voice_lines.json")) return json({ personas: [] });
  if (url.endsWith("/rules.txt")) return new Response("rules");
  throw new Error(`unexpected request: ${url}`);
}

function nextTurn(): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  setImmediate(resolve);
  return promise;
}

async function waitFor(condition: () => boolean): Promise<void> {
  for (let i = 0; i < 50 && !condition(); i++) {
    await nextTurn();
  }
  assert.ok(condition(), "condition settles");
}

test("table requests overlap the ruleset and D waits for both", async (t) => {
  const rulesIndex = Promise.withResolvers<Response>();
  const board = Promise.withResolvers<Response>();
  const requests: string[] = [];
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url === "/assets/rules/index.json") return rulesIndex.promise;
    if (url === "/data/board.json") return board.promise;
    return successfulFetch(url);
  });
  const data = await freshData();
  const progress: number[] = [];
  const pending = data.loadGameData((p) => progress.push(p));

  await waitFor(() => requests.includes("/assets/rules/index.json"));
  for (const name of ["board.json", "match_rules.json", "home_lines.json", "voice_lines.json", "rules.txt"]) {
    assert.ok(requests.includes(`/data/${name}`), `${name} starts before the ruleset`);
  }
  assert.ok(requests.indexOf("/data/board.json") < requests.indexOf("/assets/rules/index.json"));
  assert.equal(data.D, undefined);
  assert.equal(data.dataIsReady(), false);

  board.resolve(json({ tiles: [] }));
  assert.equal(data.D, undefined, "completed tables do not publish D before the ruleset");
  rulesIndex.resolve(json({ modules: [] }));
  await waitFor(() => harness.builds === 1);

  await pending;
  await data.dataReady;
  assert.equal(data.D.rulesText, "rules");
  assert.equal(data.dataIsReady(), true);
  assert.equal(progress.at(-1), 1);
  assert.ok(progress.every((p, i) => i === 0 || p >= progress[i - 1]), `progress is monotonic: ${progress}`);
  assert.deepEqual(harness.loaded, [{ "board.json": '{"tiles":[]}', "match_rules.json": "{}" }]);
  assert.equal(data.loadState().busy, false);
});

test("an early table rejection is handled while the ruleset is still pending", async (t) => {
  const rulesIndex = Promise.withResolvers<Response>();
  const board = Promise.withResolvers<Response>();
  const requests: string[] = [];
  const unhandled: unknown[] = [];
  const onUnhandled = (reason: unknown) => unhandled.push(reason);
  process.on("unhandledRejection", onUnhandled);
  t.after(() => process.off("unhandledRejection", onUnhandled));
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url === "/assets/rules/index.json") return rulesIndex.promise;
    if (url === "/data/board.json") return board.promise;
    return successfulFetch(url);
  });
  const data = await freshData();
  const pending = data.loadGameData(() => {});
  await waitFor(() => requests.includes("/assets/rules/index.json"));
  board.reject(new Error("board offline"));
  await nextTurn();
  assert.deepEqual(unhandled, []);
  assert.equal(data.D, undefined);

  rulesIndex.resolve(json({ modules: [] }));
  await assert.rejects(pending, /board offline/);
  await assert.rejects(data.dataReady, /board offline/);
  assert.equal(data.D, undefined);
  assert.equal(harness.loaded.length, 0);
  assert.deepEqual(unhandled, []);
});

test("an unavailable stored build falls back once and resets to the default", async (t) => {
  const requests: string[] = [];
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url === "/builds/retired/rules/index.json") return new Response(null, { status: 404 });
    return successfulFetch(url);
  });
  harness.server.build = "retired";
  harness.server.buildName = "Retired";

  const firstBoot = await freshData();
  await firstBoot.loadGameData(() => {});
  assert.deepEqual(harness.toasts, ["boot.rulesFallback"]);
  assert.equal(harness.server.build, "");
  assert.equal(harness.server.buildName, "");
  assert.deepEqual(firstBoot.currentSources(), { rules: "/assets/rules/", data: "/data/" });

  const secondBoot = await freshData();
  await secondBoot.loadGameData(() => {});
  assert.deepEqual(harness.toasts, ["boot.rulesFallback"], "the second boot uses the bundled path directly");
  assert.equal(requests.filter((url) => url === "/builds/retired/rules/index.json").length, 1);
});

test("a transient rules-index failure preserves the selected build", async (t) => {
  const harness = installHarness(t, (url) => {
    if (url === "/builds/draft/rules/index.json") throw new Error("offline");
    return successfulFetch(url);
  });
  harness.server.build = "draft";
  harness.server.buildName = "Draft";

  const data = await freshData();
  await data.loadGameData(() => {});
  assert.deepEqual(harness.toasts, ["boot.rulesFallback"]);
  assert.equal(harness.server.build, "draft");
  assert.equal(harness.server.buildName, "Draft");
  assert.deepEqual(data.currentSources(), { rules: "/assets/rules/", data: "/data/" });
});

test("an older remote server's default falls back without a repeated startup toast", async (t) => {
  const requests: string[] = [];
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url === "https://game.example/builds/default/rules/index.json") {
      return new Response(null, { status: 404 });
    }
    return successfulFetch(url);
  });
  harness.server.base = "https://game.example";

  const firstBoot = await freshData();
  await firstBoot.loadGameData(() => {});
  const secondBoot = await freshData();
  await secondBoot.loadGameData(() => {});

  assert.deepEqual(harness.toasts, []);
  assert.equal(requests.filter((url) => url === "https://game.example/builds/default/rules/index.json").length, 2);
  // On a split deployment the SPA origin has no /data tables; the fallback
  // must stay on the selected game origin instead of requesting Pages /data.
  assert.deepEqual(secondBoot.currentSources(), { rules: "/assets/rules/", data: "https://game.example/data/" });
  assert.ok(requests.includes("https://game.example/data/board.json"));
  assert.ok(!requests.includes("/data/board.json"));
});

test("archived builds fall back to the selected server's UI tables", async (t) => {
  const requests: string[] = [];
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url.startsWith("/builds/archive/data/") && ["home_lines.json", "voice_lines.json", "rules.txt"].some((n) => url.endsWith(`/${n}`))) {
      return new Response(null, { status: 404 });
    }
    return successfulFetch(url);
  });
  const data = await freshData();
  await data.loadGameData(() => {});
  await data.switchSource({ build: "archive", buildName: "Archive" });

  assert.deepEqual(data.currentSources(), { rules: "/builds/archive/rules/", data: "/builds/archive/data/" });
  assert.equal(harness.server.build, "archive");
  assert.equal(data.D.rulesText, "rules");
  assert.equal(harness.toasts.length, 0, "the switch succeeds without a revert toast");
  for (const n of ["home_lines.json", "voice_lines.json", "rules.txt"]) {
    assert.ok(requests.includes(`/builds/archive/data/${n}`), `${n} tries the archive first`);
    assert.ok(requests.includes(`/data/${n}`), `${n} falls back to server data`);
  }
});

test("a fatal switch observes a late table rejection and rolls back", async (t) => {
  const requests: string[] = [];
  const badBoard = Promise.withResolvers<Response>();
  const lateMatchRules = Promise.withResolvers<Response>();
  const harness = installHarness(t, (url) => {
    requests.push(url);
    if (url === "/builds/bad/rules/index.json") return json({ modules: [{ file: "broken.wasm" }] });
    if (url === "/builds/bad/rules/broken.wasm") return new Response("missing", { status: 500 });
    if (url === "/builds/bad/data/board.json") return badBoard.promise;
    if (url === "/builds/bad/data/match_rules.json") return lateMatchRules.promise;
    return successfulFetch(url);
  });
  const data = await freshData();
  await data.loadGameData(() => {});
  const beforeSources = data.currentSources();
  const beforeEngineFiles = structuredClone(harness.loaded);
  const unhandled: unknown[] = [];
  const onUnhandled = (reason: unknown) => unhandled.push(reason);
  process.on("unhandledRejection", onUnhandled);
  t.after(() => process.off("unhandledRejection", onUnhandled));

  const switching = data.switchSource({ build: "bad" });
  const rejected = assert.rejects(switching, /broken\.wasm: HTTP 500/);
  await waitFor(() => requests.includes("/builds/bad/rules/broken.wasm"));
  await rejected;
  assert.deepEqual(data.currentSources(), beforeSources);
  assert.deepEqual(harness.loaded, [...beforeEngineFiles, ...beforeEngineFiles]);
  assert.equal(data.D.rulesText, "rules");
  assert.equal(data.loadState().busy, false);

  badBoard.reject(new Error("late table failure"));
  lateMatchRules.resolve(json({}));
  await nextTurn();
  await nextTurn();
  assert.deepEqual(unhandled, []);
  assert.equal(data.loadState().busy, false);
});

test("custom rules are unavailable when a build or explicit remote server wins", async (t) => {
  const harness = installHarness(t, successfulFetch);
  // Explicit remote override: custom cannot apply, so the switch refuses it.
  harness.server.base = "https://game.example";
  const remote = await freshData();
  assert.equal(remote.customRulesAvailable(), false);
  assert.equal(remote.customRulesActive(), false);
  await remote.loadGameData(() => {});
  await assert.rejects(
    remote.switchSource({ custom: { bytes: new Uint8Array([1]), name: "mine.wasm" } }),
    /solo\.buildCustomUnavailable/,
  );
  assert.equal(harness.custom, null, "a refused custom upload is never stored");

  // A selected server build also wins over custom rules.
  harness.server.base = "";
  harness.server.build = "some-build";
  const built = await freshData();
  assert.equal(built.customRulesAvailable(), false);
  assert.equal(built.customRulesActive(), false);
  await assert.rejects(
    built.switchSource({ custom: { bytes: new Uint8Array([1]), name: "mine.wasm" } }),
    /solo\.buildCustomUnavailable/,
  );

  // The bundled/default path still offers and applies custom rules.
  harness.server.base = "";
  harness.server.build = "";
  const local = await freshData();
  assert.equal(local.customRulesAvailable(), true);
  assert.equal(local.customRulesActive(), true);
  await local.loadGameData(() => {});
  await local.switchSource({ custom: { bytes: new Uint8Array([1]), name: "mine.wasm" } });
  assert.equal(harness.custom?.name, "mine.wasm");
});
