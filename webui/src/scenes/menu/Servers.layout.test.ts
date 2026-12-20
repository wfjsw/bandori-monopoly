// Run with: node --experimental-transform-types --test src/scenes/menu/Servers.layout.test.ts
// Guards the current-server card against overflow and fixed-height regressions.
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./Servers.module.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const tsx = readFileSync(new URL("./Servers.tsx", import.meta.url), "utf8");
function rule(selector: string): string {
  const marker = "\n" + selector + " {";
  const start = css.indexOf(marker);
  assert.ok(start >= 0, `missing rule ${selector}`);
  const from = start + marker.length;
  return css.slice(from, css.indexOf("}", from));
}

test("current server card sizes to its content instead of clipping a fixed-height row", () => {
  const current = rule(".current");
  assert.match(current, /display:\s*grid/);
  assert.match(current, /grid-template-columns:\s*minmax\(0,\s*1fr\)\s+auto/);
  assert.match(current, /min-height:\s*\d+px/);
  assert.doesNotMatch(current, /(?:^|;)\s*height\s*:/);
});

test("identity text can shrink and the action/status remain distinct grid cells", () => {
  assert.match(rule(".currentIdentity"), /grid-column:\s*1\s*\/\s*-1/);
  assert.match(rule(".currentIdentity"), /min-width:\s*0/);
  assert.match(rule(".currentHost"), /min-width:\s*0/);
  assert.match(rule(".currentHost"), /overflow:\s*hidden/);
  assert.match(rule(".currentHost"), /text-overflow:\s*ellipsis/);
  assert.match(rule(".currentHost"), /white-space:\s*nowrap/);
  assert.match(rule(".currentBuild"), /flex:\s*none/);
  assert.match(rule(".currentStatus"), /min-width:\s*0/);
  assert.match(rule(".currentStatus"), /overflow-wrap:\s*anywhere/);
  assert.match(rule(".currentAction"), /white-space:\s*nowrap/);
});

test("markup separates the identity, health status and test action", () => {
  assert.match(tsx, /<div className=\{s\.currentIdentity\}>/);
  assert.match(tsx, /<div className=\{s\.currentStatus\}[^>]*>/);
  assert.match(tsx, /<Btn className=\{s\.currentAction\}[^>]*>/);
  assert.match(tsx, /<b className=\{s\.currentHost\}>/);
});
