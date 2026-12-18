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
const { Boot, firstLaunchStage, prepareFirstLaunchProfile } = await import("./Boot.tsx");
const { loginAfterProfileFlush } = await import("../menu/Account.tsx");

test("first launch decision covers new, legacy, chosen and authenticated profiles", () => {
  assert.equal(firstLaunchStage(false, false, false), "create");
  assert.equal(firstLaunchStage(false, false, true), "create");
  assert.equal(firstLaunchStage(true, true, false), "ready");
  assert.equal(firstLaunchStage(true, true, true), "ready");
  assert.equal(firstLaunchStage(true, false, true), "ready");
  // Legacy profiles are marked by Boot once their engine load completes.
  assert.equal(firstLaunchStage(true, true, false), "ready");
  assert.equal(firstLaunchStage(true, false, false), "welcome");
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
  assert.equal(firstLaunchStage(true, true, false), "ready");
  assert.equal(firstLaunchStage(true, true, true), "ready");
});
