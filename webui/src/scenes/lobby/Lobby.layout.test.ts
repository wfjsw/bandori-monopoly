// Run with: node --experimental-transform-types --test src/scenes/lobby/Lobby.layout.test.ts
// Guards the lobby room list against horizontal overflow regressions.
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./Lobby.module.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const m = css.match(new RegExp(`(?:^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`));
  assert.ok(m, `missing rule ${selector}`);
  return m[1];
}

test("room list is a wrapping flexbox that never scrolls horizontally", () => {
  const grid = rule(".grid");
  assert.match(grid, /display:\s*flex/);
  assert.match(grid, /flex-wrap:\s*wrap/);
  assert.match(grid, /align-content:\s*flex-start/);
  assert.match(grid, /overflow-y:\s*auto/);
  assert.match(grid, /overflow-x:\s*hidden/);
  assert.doesNotMatch(grid, /display:\s*grid|grid-template-columns/);
});

test("room cards have a zero min-width and wrap basis so long hashes cannot widen them", () => {
  const card = rule(".card");
  assert.match(card, /min-width:\s*0/);
  assert.match(card, /flex:\s*1\s+1\s+\d+px/);
  assert.match(rule(".cardHead b"), /min-width:\s*0/);
  assert.match(rule(".build"), /min-width:\s*0/);
  assert.match(rule(".cardFoot"), /min-width:\s*0/);
});

test("compact mode keeps the flex wrap rules instead of a fixed three-column grid", () => {
 const compactGrid = css.match(/:global\(:root\[data-compact\]\) \.grid \{([^}]*)\}/);
 assert.ok(compactGrid);
 assert.doesNotMatch(compactGrid[1], /grid-template-columns/);
 assert.match(compactGrid[1], /gap:\s*10px/);
 const compactCard = css.match(/:global\(:root\[data-compact\]\) \.card \{([^}]*)\}/);
 assert.ok(compactCard);
 assert.match(compactCard[1], /min-width:\s*0/);
 assert.match(compactCard[1], /flex:\s*1\s+1\s+\d+px/);
});
