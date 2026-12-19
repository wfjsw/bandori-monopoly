// Run with: node --experimental-transform-types --test src/scenes/boot/Boot.test.ts
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { installReactLoader } from "../../testReactLoader.ts";

installReactLoader();
const { initSync } = await import("../../wasm/glue.js");
initSync({ module: readFileSync(new URL("../../wasm/glue_bg.wasm", import.meta.url)) });
const { createElement } = await import("react");
const { renderToStaticMarkup } = await import("react-dom/server");
const { Boot, firstLaunchStage, prepareFirstLaunchProfile, resolveFirstLaunch, finishFirstLaunchChoice, createFirstLaunchProfile } = await import("./Boot.tsx");
const { loginAfterProfileFlush } = await import("../menu/Account.tsx");

test("first launch decision distinguishes pending, old, done and legacy profiles", () => {
  assert.equal(firstLaunchStage(false, false, false), "create");
  assert.equal(firstLaunchStage(true, false, false), "ready");
  assert.equal(firstLaunchStage(true, true, false), "welcome");
  assert.equal(firstLaunchStage(true, false, true), "ready");
  assert.equal(firstLaunchStage(true, true, true), "ready");
});

function launchFixture(authenticated = false) {
  const writes: string[] = [];
  const deps = {
    hasProfile: () => true,
    hasPending: () => false,
    authenticated: () => authenticated,
    flush: async () => undefined,
    markDone: () => writes.push("done"),
    markLegacy: () => writes.push("legacy"),
    markLegacyDevice: () => writes.push("device"),
  };
  return { writes, deps };
}

test("old profile with no choice key is marked legacy only after session flush", async () => {
  const { writes, deps } = launchFixture();
  assert.equal(await resolveFirstLaunch(deps), "ready");
  assert.deepEqual(writes, ["legacy", "device"]);
  assert.equal(await resolveFirstLaunch(deps), "ready");
  assert.deepEqual(writes, ["legacy", "device", "legacy", "device"]);
});

test("authenticated profile waits for async session and never flashes welcome", async () => {
  let authenticated = false;
  let release!: () => void;
  const flushed = new Promise<void>((resolve) => { release = resolve; });
  const { writes, deps } = launchFixture();
  deps.authenticated = () => authenticated;
  deps.flush = () => flushed;
  let stage: string | undefined;
  const resolving = resolveFirstLaunch(deps).then((next) => { stage = next; });
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(stage, undefined);
  authenticated = true;
  release();
  await resolving;
  assert.equal(stage, "ready");
  assert.deepEqual(writes, ["done", "device"]);
});

test("session failure does not masquerade as an engine error or misclassify legacy", async () => {
  const { writes, deps } = launchFixture();
  deps.flush = async () => { throw new Error("offline"); };
  assert.equal(await resolveFirstLaunch(deps), "ready");
  assert.deepEqual(writes, ["legacy", "device"]);
});

test("shared create and sync is idempotent across repeat submit/remount", () => {
  const events: string[] = [];
  let exists = false;
  const deps = {
    hasProfile: () => exists,
    createProfile: (name: string) => { exists = true; events.push(`create:${name}`); },
    startProfileSync: () => events.push("sync"),
  };
  prepareFirstLaunchProfile("Player", deps);
  prepareFirstLaunchProfile("Player", deps);
  assert.deepEqual(events, ["create:Player", "sync", "sync"]);
});

test("guest/login continue the same guest lineage and login waits for import flush", async () => {
  const events: string[] = [];
  let exists = false;
  const deps = {
    hasProfile: () => exists,
    createProfile: (name: string) => { exists = true; events.push(`create:${name}`); },
    startProfileSync: () => events.push("sync"),
  };
  prepareFirstLaunchProfile("Player", deps);
  await loginAfterProfileFlush(async () => { events.push("flush"); }, () => { events.push("login"); });
  assert.deepEqual(events, ["create:Player", "sync", "flush", "login"]);
});

test("welcome has two accessible primary buttons and concise save wording", () => {
  const html = renderToStaticMarkup(createElement(Boot, { stage: "welcome", progress: 1 }));
  assert.match(html, /aria-labelledby="welcome-title"/);
  assert.match(html, /登录/);
  assert.match(html, /以游客身份游玩/);
  assert.match(html, /长期未游玩/);
  assert.match(html, /保存到账号/);
  assert.doesNotMatch(html, /本地.*云|保存存档|恢复存档/);
});

test("the choice key is not reset by logout, so the next launch is ready", () => {
  assert.equal(firstLaunchStage(true, false, false), "ready");
  assert.equal(firstLaunchStage(true, false, true), "ready");
});

test("failed initial save stays pending and guest retry commits choice once", async () => {
  const events: string[] = [];
  let phase = "error";
  const deps = {
    phase: () => phase,
    refresh: async () => { events.push("refresh"); phase = "saved"; },
    flush: async () => { events.push("flush"); },
    markDone: () => events.push("done"),
    markLegacyDevice: () => events.push("legacy"),
  };
  await assert.rejects(finishFirstLaunchChoice({
    ...deps,
    refresh: async () => { events.push("refresh"); },
    flush: async () => { events.push("flush"); throw new Error("offline"); },
  }), /offline/);
  assert.equal(events.includes("done"), false);
  await finishFirstLaunchChoice(deps);
  await finishFirstLaunchChoice(deps);
  assert.deepEqual(events.filter((event) => event === "done"), ["done", "done"]);
});

test("welcome failure rendering stays on welcome rather than engine error", () => {
  const html = renderToStaticMarkup(createElement(Boot, { stage: "welcome", progress: 1, busy: false }));
  assert.match(html, /welcome-title/);
  assert.doesNotMatch(html, /class="error"/);
});

function deferred(): { promise: Promise<void>; resolve: () => void; reject: (error: Error) => void } {
  let resolve!: () => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<void>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

test("strict double create before engine ready creates and finishes exactly once", async () => {
  const engine = deferred();
  const flush = deferred();
  const events: string[] = [];
  const submitting = { current: false };
  const deps = {
    hasProfile: () => false,
    createProfile: (name: string) => { events.push(`create:${name}`); },
    startProfileSync: () => events.push("sync"),
    ready: () => engine.promise,
    flush: () => flush.promise,
    authenticated: () => true,
    markDone: () => events.push("done"),
    markLegacyDevice: () => events.push("legacy"),
  };
  const first = createFirstLaunchProfile("Player", deps, submitting);
  const duplicate = createFirstLaunchProfile("Player", deps, submitting);
  assert.equal(submitting.current, true);
  engine.resolve();
  await new Promise((resolve) => setImmediate(resolve));
  flush.resolve();
  const [firstStage, duplicateStage] = await Promise.all([first, duplicate]);
  assert.equal(firstStage, "ready");
  assert.equal(duplicateStage, "welcome");
  assert.deepEqual(events, ["create:Player", "sync", "done", "legacy"]);
});

test("create hands the submit lock to the welcome choices", async () => {
  const submitting = { current: false };
  const deps = {
    hasProfile: () => false,
    createProfile: () => undefined,
    startProfileSync: () => undefined,
    ready: async () => undefined,
    flush: async () => undefined,
    authenticated: () => false,
    markDone: () => undefined,
    markLegacyDevice: () => undefined,
  };
  assert.equal(await createFirstLaunchProfile("Player", deps, submitting), "welcome");
  // BootController releases create's lock before exposing the next action.
  submitting.current = false;
  assert.equal(await createFirstLaunchProfile("Player", deps, submitting), "welcome");
});

test("strict double authenticated create calls finish/onReady once", async () => {
  const engine = deferred();
  let ready = 0;
  const submitting = { current: false };
  const deps = {
    hasProfile: () => false,
    createProfile: () => undefined,
    startProfileSync: () => undefined,
    ready: () => engine.promise,
    flush: async () => undefined,
    authenticated: () => true,
    markDone: () => undefined,
    markLegacyDevice: () => undefined,
  };
  const first = createFirstLaunchProfile("Player", deps, submitting).then((stage) => {
    if (stage === "ready") ready++;
  });
  const second = createFirstLaunchProfile("Player", deps, submitting).then((stage) => {
    if (stage === "ready") ready++;
  });
  engine.resolve();
  await Promise.all([first, second]);
  assert.equal(ready, 1);
});

test("create failure rolls back the synchronous lock for retry", async () => {
  const engine = deferred();
  const submitting = { current: false };
  let creates = 0;
  const deps = {
    hasProfile: () => creates > 0,
    createProfile: () => { creates++; },
    startProfileSync: () => undefined,
    ready: () => engine.promise,
    flush: async () => undefined,
    authenticated: () => false,
    markDone: () => undefined,
    markLegacyDevice: () => undefined,
  };
  const attempt = createFirstLaunchProfile("Player", deps, submitting);
  engine.reject(new Error("engine failed"));
  await assert.rejects(attempt, /engine failed/);
  assert.equal(submitting.current, false);
  deps.ready = async () => undefined;
  assert.equal(await createFirstLaunchProfile("Player", deps, submitting), "welcome");
  assert.equal(creates, 1);
});
