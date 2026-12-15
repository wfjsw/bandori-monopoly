// Run with: node --test webui/src/game/presentation.test.ts
// The anim-done ack gate: it fires on the false edge of `presenting`, once per
// seq, and only where a hold exists (online seat, clock actually paused).

import { strict as assert } from "node:assert";
import { test } from "node:test";

import { ackDue } from "./presentation.ts";

const base = { online: true, spectator: false, presenting: false, viewCurrent: true, clockPaused: true, seq: 7, acked: -1 };

test("an ack is due once the presentation of a held frame ends", () => {
  assert.equal(ackDue(base), true);
  assert.equal(ackDue({ ...base, presenting: true }), false, "nothing while still presenting");
  assert.equal(ackDue({ ...base, viewCurrent: false }), false, "an older view is not yet presented");
  assert.equal(ackDue({ ...base, acked: 7 }), false, "once per seq");
  assert.equal(ackDue({ ...base, acked: 6 }), true, "a newer seq is due again");
});

test("no ack where the server has no hold for this client", () => {
  assert.equal(ackDue({ ...base, online: false }), false, "solo / replay");
  assert.equal(ackDue({ ...base, spectator: true }), false, "a spectator has no seat");
  assert.equal(ackDue({ ...base, clockPaused: false }), false, "the release frame has no hold");
  assert.equal(ackDue({ ...base, seq: -1, acked: -1 }), false, "no frame loaded yet");
});
