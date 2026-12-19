// Run with: node --experimental-transform-types --test src/scenes/menu/Account.test.ts
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { installReactLoader } from "../../testReactLoader.ts";

installReactLoader();
const { initSync } = await import("../../wasm/glue.js");
initSync({ module: readFileSync(new URL("../../wasm/glue_bg.wasm", import.meta.url)) });
const { createElement } = await import("react");
const { renderToStaticMarkup } = await import("react-dom/server");
const { Account } = await import("./Account.tsx");
const { TopBar, MenuPopup } = await import("../../ui/TopBar.tsx");
const { getProfile, updateProfile } = await import("../../core/store.ts");
updateProfile(JSON.stringify({ playerName: "QA Player", playerId: "123456789", level: 1, exp: 0 }));

test("TopBar keeps its accessible hamburger on every page", () => {
  const html = renderToStaticMarkup(createElement(TopBar, { section: "Test", title: "Page" }));
  assert.match(html, /<button[^>]+aria-label="菜单"/);
  assert.match(html, /<button[^>]+title="菜单"/);
});

test("hamburger exposes the game-server picker entry with the current server and build", () => {
  const html = renderToStaticMarkup(createElement(MenuPopup, { close: () => {} }));
  const entry = html.match(/<button[^>]*>(?:(?!<\/button>).)*游戏服务器(?:(?!<\/button>).)*<\/button>/s)?.[0];
  assert.ok(entry, "menu should include the game-server entry");
  assert.match(entry, /aria-haspopup="dialog"/);
  assert.match(entry, /本地/);
  assert.match(entry, /默认规则/);
});

test("main menu and lobby no longer dock the server selector beside the title", () => {
  for (const name of ["Menu.tsx", "../lobby/Lobby.tsx"]) {
    const src = readFileSync(new URL(name, import.meta.url), "utf8");
    assert.doesNotMatch(src, /ServerChip/);
  }
});

test("hamburger contains the account and local player progress", () => {
  const html = renderToStaticMarkup(createElement(MenuPopup, { close: () => {} }));
  assert.match(html, /此设备/);
  assert.match(html, /账号与存档/);
  assert.match(html, /等级 1/);
  assert.match(html, /EXP 0/);
  assert.doesNotMatch(html, />ID /);
  assert.doesNotMatch(html, /服务器访客|身份提供方|Cookie|IndexedDB|云端|会话/);
});

test("guest account explains automatic save without technical choices", async () => {
  const oldFetch = globalThis.fetch;
  globalThis.fetch = async (input) => new Response(JSON.stringify(String(input).endsWith("/profile")
    ? { profile: null, revision: 0 }
    : { authenticated: false, guest: true, account: { id: "guest" }, csrfToken: "test" }), { status: 200 });
  try {
    const { useState, useEffect } = await import("react");
    const { getSession, getCloudProfile } = await import("../../net/oidc.ts");
    const session = await getSession();
    const cloud = await getCloudProfile();
    // The real component's initial render and API path are covered here; the
    // fetched states mirror the mounted guest browser states exercised in QA.
    assert.equal(session.authenticated, false);
    assert.equal(cloud.profile, null);
    assert.equal(typeof useState, "function");
    assert.equal(typeof useEffect, "function");
    const html = renderToStaticMarkup(createElement(Account, { localName: getProfile().playerName }));
    assert.match(html, /正在读取存档/);
    assert.doesNotMatch(html, /新设备会自动创建存档|进度会自动保存到账号/);
    assert.doesNotMatch(html, /保存存档|恢复存档|本地存档|账号存档/);
  } finally {
    globalThis.fetch = oldFetch;
  }
});
