// Run with: node --experimental-transform-types --test webui/src/game/onlineClock.test.ts
// Counts the real OnlineSession clock requests across the initial SSE open and
// a reconnect. Browser leaves are stubbed; clockSync.ts runs for real.
import { strict as assert } from "node:assert";
import { existsSync } from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import type { StreamHandlers } from "../net/api.ts";
import type { RoomInfo } from "../core/types.ts";
import { BURST, BURST_GAP_MS } from "./clockSync.ts";

const STUB = new Map<string, string>();
const stub = (name: string, source: string): string => {
  const url = `stub:${name}`;
  STUB.set(url, source);
  return url;
};

registerHooks({
  resolve(specifier, context, nextResolve) {
    const stubs: Record<string, () => string> = {
      "../core/data": () => stub("data", `
        export const D = {};
        export const rules = {};
        export const currentSources = () => ({ rules: "/assets/rules/", data: "/data/" });
        export const customRules = () => null;
        export const customRulesActive = () => false;
        export const customRulesBytes = () => null;
        export const engineReady = Promise.resolve();
        export const sourcesReady = Promise.resolve();
        export const subscribeData = () => () => {};
        export const switchSource = async () => {};
      `),
      "../net/api": () => stub("api", `
        const state = () => globalThis.__onlineClockTest;
        export const api = {
          clock: async (t1) => {
            state().clockCalls.push(t1);
            return { ok: true, data: { t1, t2: t1, t3: t1 } };
          },
          leave: async () => ({ ok: true }),
        };
        export const ensureSession = async () => true;
        export const openStream = (_room, handlers) => {
          state().handlers = handlers;
          return () => { state().closed = true; };
        };
      `),
      "../net/server": () => stub("server", `
        export const absolute = (url) => url;
        export const buildId = () => "";
      `),
      "./autopilot": () => stub("autopilot", `
        export const isAuto = (mode) => mode !== "off";
        export const plan = () => null;
      `),
      "./botBudget": () => stub("bot-budget", "export const SOLO_CAP_MS = 2000;"),
      "./botDrive": () => stub("bot-drive", `
        export const answerFor = () => null;
        export const autopilotAnswers = () => [];
        export const botSeats = () => [];
        export const decisionAt = () => null;
        export const decisionOf = () => null;
        export const driveSeat = () => {};
        export const needsAnswer = () => false;
        export const ponderUpcoming = () => {};
        export const recordAnswer = () => {};
      `),
      "./viewExtras": () => stub("view-extras", `
        export class OnlineExtras {}
        export const emitOnlineView = () => {};
      `),
      "./record": () => stub("record", `
        export const putReplay = async () => {};
        export const recordFilename = () => "record.bdrec";
      `),
      "./soloEngine": () => stub("solo-engine", "export class SoloEngine {}"),
      "./autoBid": () => stub("auto-bid", "export const autoBids = () => [];"),
      "./soloSave.ts": () => stub("solo-save", `
        export const clearSoloSave = async () => {};
        export const hasSoloSave = () => false;
        export const loadSoloSave = async () => null;
        export const saveSoloSave = async () => {};
      `),
      "./soloWarm.ts": () => stub("solo-warm", "export const scheduleSoloWarm = () => {};"),
      "../core/kv.ts": () => stub("kv", `
        export const kv = () => ({ get: () => "", set: () => {}, remove: () => {} });
      `),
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
  clockCalls: number[];
  handlers: StreamHandlers | null;
  closed: boolean;
}

const globalHarness = globalThis as typeof globalThis & {
  __onlineClockTest: Harness;
  window?: Window & typeof globalThis;
};

function flushMicrotasks(): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  setImmediate(resolve);
  return promise;
}

test("the initial SSE open does not repeat the connect burst, but reconnect resyncs", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"], now: 0 });
  const harness: Harness = { clockCalls: [], handlers: null, closed: false };
  globalHarness.__onlineClockTest = harness;
  const originalWindow = globalHarness.window;
  globalHarness.window = globalThis as unknown as Window & typeof globalThis;
  t.after(() => {
    if (originalWindow) globalHarness.window = originalWindow;
    else delete globalHarness.window;
  });

  // Dynamic import is intentional: registerHooks must be active before
  // session.ts and its browser-dependent leaves are loaded.
  const { OnlineSession } = await import("./session.ts?online-clock-test");
  const room = { id: "room", members: [{ id: 1 }] } as RoomInfo;
  const session = new OnlineSession(room, 1);
  t.after(() => session.leave());

  harness.handlers!.status(true);
  await flushMicrotasks();
  for (let i = 0; i < BURST; i++) {
    t.mock.timers.tick(BURST_GAP_MS);
    await flushMicrotasks();
  }
  assert.equal(harness.clockCalls.length, BURST, "first open adds no second burst");

  harness.handlers!.status(false);
  harness.handlers!.status(true);
  await flushMicrotasks();
  for (let i = 0; i < 3; i++) {
    t.mock.timers.tick(BURST_GAP_MS);
    await flushMicrotasks();
  }
  assert.equal(harness.clockCalls.length, BURST + 3, "reconnect keeps its three-sample resync");
  assert.equal(harness.closed, false);
});

test("commands are stamped only when a clock sample exists", async () => {
  // Reuse the module instance loaded with the browser stubs above.
  const { commandForSend } = await import("./session.ts?online-clock-test");
  const cmd = { act: "roll" };
  const clock = { hasSample: false, toServer: (local: number) => local + 1000 };
  assert.equal(commandForSend(cmd, 40, clock), cmd, "no sample: preserve the original command");
  clock.hasSample = true;
  assert.deepEqual(commandForSend(cmd, 40, clock), { act: "roll", clientSentAt: 1040 });
  assert.deepEqual(cmd, { act: "roll" }, "the queued intent is not mutated");
});
