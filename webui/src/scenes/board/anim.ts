// While the queue runs, tokens follow the animation instead of the state; when
// it drains everything reconciles with the state.

import { useEffect, useReducer, useRef, useState } from "react";
import { sfx, sfxDice } from "../../core/audio";
import { namesOf, turnNamesOf } from "../../core/names";
import { D, cardTitle, isCardFaceId } from "../../core/data";
import { fmtMsg, fmtMsgParts, partsText, type LogPart, type Names, type Msg } from "../../i18n/msg";
import type { MatchEvent, MatchView } from "../../core/types";
import { showEffect } from "./Popups";

/** How long a field card's slot stays lit for its 「效果适用」 and a centre
 *  face stays up. One length at every queue depth: a deep backlog no longer
 *  plays the blink faster. */
const PULSE_MS = 1500;

/** How long the dice face rolls before it lands. */
const DICE_ROLL_MS = 10 * 55;
/** How long the effect popup stays up: just longer than the dice roll it
 *  follows, but never under 1.5s -- long enough to read which branch landed. */
const EFFECT_HOLD_MS = Math.max(DICE_ROLL_MS + 300, 1500);
/** The face lives exactly as long as the field slot's blink (`PULSE_MS`): the
 *  halo takes the same 25% delay and 40% length the field card's glow uses, the
 *  rest is restore, then this fade. */
const CARD_FLASH_FADE_MS = 250;
import type { GameSession } from "../../game/session";
import { t as tr } from "../../i18n/t";
import { FlashOnce, flashPlay } from "./presentation.ts";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Only explicit 4x replay fast-forwards; live matches keep the standard pace
 *  at every queue depth. */

/** Per-step pace of every walk -- the main roll and a card's own move alike.
 *  One constant on purpose: the engine cuts a walk into segments at every
 *  tile whose hook logs (a `move` per cut), and a continuation that changed
 *  pace would read as the token suddenly speeding up mid-walk. Matches the
 *  token's CSS step transition (`Ring.module.css`), so each step lands as
 *  the next begins. */
const WALK_STEP_MS = 130;

const EVENT_SFX: Record<string, string> = {
  gain: "coin_gain", pass: "bonus", lose: "coin_pay", draw: "draw", mulligan: "draw", discard: "card_play",
};

/** The flight keeps its 720ms and the fade stretches 40%; the longer hold
 *  keeps the prompt readable. Every one divides by the animator speed. */
const PAY_FLY_MS = 720;
const PAY_HOLD_MS = 1500;
const PAY_FADE_MS = 364;

/** One payment being flown across the board: `from` -> `to` (a seat, or `-1`
 *  for the bank on a raw loss / gain), what the payer loses, what the payee
 *  actually receives (`gain` can be lower: split / redirect effects), how long
 *  the coins take (`ms`, already scaled by playback speed), and whether it is
 *  fading. */
export interface PayFlight {
  id: number; from: number; to: number; amount: number; gain: number; kind: string; out: boolean; ms: number;
}

/** The caption key of a `card` activation's trigger kind. An already-in-play
 *  card's effect (`hook`) is captioned 「<卡名> 的效果」 instead. */
const KIND_KEY: Record<string, string> = {
  play: "board.cardKind.play",
  skill: "board.cardKind.skill",
  event: "board.cardKind.event",
  counter: "board.cardKind.counter",
};

export interface LogLine {
  id: number; text: string; turn: boolean; stage?: boolean;
  /** On a turn heading: the seat the group belongs to (for its colour bar). */
  who?: number;
  /** The line split around its card references, so the log can render them
   *  hoverable. Absent on plain lines. */
  parts?: LogPart[];
  /** A collapsed run of identical 「继续前进」 lines: how many it stands for. */
  repeat?: number;
  /** The line before the ` ×n` suffix (set only on collapsible rows). */
  base?: string;
}

/** A turn-stage change, queued behind the events that led to it. `step` is the
 *  engine's stage number (1..4 = 开始 / 运营 / 移动 / 结束). */
interface StageMark { step: number; newTurn: boolean; label?: string; turn?: number }

type Item = { ev: MatchEvent } | { mark: StageMark } | { view: MatchView };

/** How long the new-turn announcement stays on screen. */
const TURN_MS = 1500;
/** Chain overlay pacing: a link joining, a link settling. */
const CHAIN_LINK_MS = 800;
const CHAIN_RESOLVE_MS = 850;
/** A long chain plays each link faster so the whole of it stays watchable. */
const chainStep = (ms: number, links: number) => Math.max(400, Math.min(ms, 7000 / Math.max(1, links)));

/** The log label key of an engine stage number. */
function stageKey(step: number): string {
  return step >= 4 ? "board.stepEnd" : step === 3 ? "board.stepMove" : step === 2 ? "board.stepOps" : "common.start";
}

/**
 * Token positions with one seat moved, as a **new** array. Copy-on-write on
 * purpose: `Animator.pos` is handed to the memoized ring as a prop, so a step
 * that wrote `pos[i] = x` in place would leave the ring frozen -- `memo` compares
 * the array by identity and the walk would only land on the next unrelated
 * re-render. `route` and `hop` are already reassigned rather than mutated.
 */
function setSeat(pos: number[], seat: number, to: number): number[] {
  return pos.map((x, k) => (k === seat ? to : x));
}

export class Animator {
  private queue: Item[] = [];
  animating = false;
  /** The stage reached by the animation queue. The engine can roll, walk and
   *  reach 结束 in one update; logging the stage here keeps it after the events
   *  that led to it. Null means the queue has caught up with the state. */
  stage: number | null = null;
  /** The seat whose turn the animation is showing. The state already holds
   *  the next turn while the previous turn's events are still playing; the
   *  board shows this seat as current until the new-turn mark plays. Null
   *  means the queue has caught up with the state. */
  turn: number | null = null;
  /** Token positions while animating (null: use the state). */
  pos: number[] | null = null;
  dice = 0;
  rolling = false;
  banner: { title: string; body: string; id: number } | null = null;
  /** A payment on its way: coins from the payer's seat to the payee's (or the
   *  bank when one side is `-1`). `out` starts the fade once the coins land. */
  pay: PayFlight | null = null;
  /** Only the new-turn announcement appears over the board. */
  turnAnnouncement: { label: string; id: number } | null = null;
  /** The card flash: the face shown prominently over the board for a card
   *  leaving its hand (slide in / slide out) or an activation (in the owner's
   *  colour, with a halo and a short caption). `detail` holds the activation's
   *  effect lines (「<卡名> 的效果：…」) that ride the flash instead of popping
   *  their own modal. */
  flash: {
    card: string; owner: number; caption: string; negated: boolean;
    out: boolean; id: number;
    /** True once this face is (or has become) an activation: only an
     *  activation arms the single halo below. A plain play never does. */
    activation: boolean;
    /** The single halo pulse is running (see `armFlash`). */
    hit: boolean;
    /** Its length in ms: the CSS keyframe is driven by the same clock. */
    hitMs: number;
    detail: string[];
    /** The activation's trigger kind (`card_trigger`); `hook` and kin caption
     *  generically, and their detail lines already name the card. */
    kind: string;
    /** The `"card"` event id this flash is, so body lines can ride it. */
    actId: number;
    /** What sounds when the halo blink starts (see `armFlash`); `prompt` for
     *  a negated activation, `card_play` otherwise. */
    sound: string;
  } | null = null;
  /** A field card's 「效果适用」: instead of the centre face, its slot in the
   *  cards-in-play row slides out and lights up (Master Duel's activated-card
   *  cue). `uid` is the field instance. */
  pulse: { uid: number; id: number; ms: number } | null = null;
  /** The [反击] chain under construction / resolving (Master Duel style): the
   *  card links so far (their `seq` is the engine's link number, 1 = the
   *  initiating card), the link settling now, and the links already settled.
   *  Non-card timings carry no face and never become links, so `shown` turns
   *  on only once two cards are on the chain -- a lone card is just its flash. */
  chain: {
    links: { seq: number; card: string; owner: number; fresh: number }[];
    shown: boolean;
    resolving: boolean;
    active: number;
    done: number[];
  } | null = null;
  /** The big "CHAIN" / "RESOLVE" title (letters stagger in, Master Duel style). */
  chainTitle: { text: string; id: number } | null = null;
  private chainTitleTimer = 0;
  hop: { playerId: number; id: number } | null = null;
  /** The walk under way: the tiles still ahead (the last is the landing).
   *  The board lights them so the destination and path read before and
   *  while the token steps. */
  route: number[] | null = null;
  /**
   * **The one "presentation is still running" predicate.** True while the
   * queue has items, an animation is playing, a card face is still up, or a
   * walk is still being published (route lit, still in 移動, no prompt open --
   * the engine cuts a walk into several publishes and the queue drains between
   * segments).
   *
   * The flash is in here on purpose: its queue item returns as soon as the
   * face is shown (the activation's follow-ups land on the face instead of
   * waiting it out), so the face outlives the queue by its whole hold. The
   * player is still reading it, and that time must not tick the clock.
   *
   * It is the single source for both the clock display hold and the
   * `anim_done` ack gate, so the two can never disagree about whether the
   * player may act yet. Read it on every render; changes are `bump()`ed.
   */
  get presenting(): boolean {
    if (this.animating || this.queue.length) return true;
    if (this.flash) return true;
    const st = this.shownView()?.state;
    // 3 = `stage::MOVE`; a prompt opened mid-walk is already the player's.
    return !!st && !!this.route?.length && st.step === 3 && !st.prompt.id;
  }
  lastDiscard = "";
  log: LogLine[] = [];
  /** Activation event id -> indent depth, for nesting a child activation
   *  (and its children) under the parent that caused it. */
  private actDepth = new Map<number, number>();
  /** Once-per-flash: event ids this view has already played (or sealed from
   *  history). A re-delivered frame never replays a flash. */
  private flashOnce = new FlashOnce();
  /** Event ids that already have log rows: the state window, the history
   *  fetch and a re-delivered stream overlap, and each id logs once. */
  private logged = new Set<number>();
  /** Animation speed scales every sleep and timer. A 4x replay additionally
   *  takes the instant path; live matches still show each movement step. */
  speed = 1;
  private seq = 0;
  private localLogId = 0;
  private bannerTimer = 0;
  private payTimer = 0;
  private turnTimer = 0;
  private flashTimer = 0;
  private hitTimer = 0;
  private pulseTimer = 0;
  /** The pulse's blink cue, awaited at 25% of it like the CSS glow. */
  private pulseSfxTimer = 0;
  private pulseCard = "";
  /** Resolver of the shown pulse, so a click can retract it at once. */
  private pulseResolve: (() => void) | null = null;
  /** Clicks on blank board with nothing in flight: how many queued events to
   *  start in skipped form. A click during an event skips that one instead. */
  private skips = 0;
  /** An event (or new-turn mark) is being played right now. */
  private inEvent = false;
  /** The in-flight event was clicked through: every wait in it is instant. */
  private skipCurrent = false;
  /** Resolvers of the current wave of waits, so a click wakes them. */
  private waits = new Set<() => void>();
  private disposed = false;
  private bump: () => void;
  private view: () => MatchView | null;
  /** The view the board is drawing: the state as of before the events being
   *  played. Walks start from its positions. */
  shownView: () => MatchView | null = () => this.view();
  /** Adopt a view as the one the board draws (a `view` queue item reached). */
  onView: (v: MatchView) => void = () => undefined;
  /** Called when the queue has drained: the board catches up with the state. */
  onDrain: () => void = () => undefined;
  private readonly replay: boolean;

  constructor(bump: () => void, view: () => MatchView | null, replay = false) {
    this.bump = bump;
    this.view = view;
    this.replay = replay;
  }

  /** `sleep` scaled by [`speed`]. A click-skipped event resolves its waits
   *  early and makes every further wait in it instant (`skipCurrent`). */
  private nap(ms: number): Promise<void> {
    const scaled = ms / Math.max(1, this.speed);
    if (this.skipCurrent || scaled <= 0) return Promise.resolve();
    const { promise, resolve } = Promise.withResolvers<void>();
    const done = () => {
      clearTimeout(timer);
      this.waits.delete(done);
      resolve();
    };
    const timer = setTimeout(done, scaled);
    this.waits.add(done);
    return promise;
  }

  /** Above 2x (live speed buttons or the replay transport) card flashes and
   *  effect popups are skipped: the log still records them, but the board
   *  does not stop to show them. At 1x / 2x the shown flash keeps the one
   *  `PULSE_MS` pace either way. */
  private noFlash(): boolean {
    return this.speed > 2;
  }

  /** Only explicit 4x replay fast-forwards: live matches always play events at
   *  the standard pace however deep the queue is, and skip by click instead. */
  private fast(): boolean {
    return this.replay && this.speed >= 4;
  }

  /** (Re)attach -- React StrictMode unmounts and remounts once in development. */
  revive(): void {
    this.disposed = false;
    // A flash on screen when the old instance was disposed lost its timers
    // with it; without a re-arm the face would stay up forever. An
    // already-fading flash only owes its removal.
    if (this.flash) {
      const id = this.flash.id;
      if (this.flash.out) {
        this.flashTimer = setTimeout(() => {
          if (this.flash?.id !== id || !this.flash.out) return;
          this.flash = null;
          this.bump();
        }, CARD_FLASH_FADE_MS);
      } else if (this.flash.activation) {
        this.armFlash(id);
      } else {
        this.holdFlash(id);
      }
    }
    if (this.queue.length) {
      this.animating = false;
      void this.run();
    }
  }

  dispose(): void {
    this.disposed = true;
    clearTimeout(this.bannerTimer);
    clearTimeout(this.payTimer);
    clearTimeout(this.chainTitleTimer);
    clearTimeout(this.turnTimer);
    clearTimeout(this.flashTimer);
    clearTimeout(this.hitTimer);
    clearTimeout(this.pulseTimer);
    clearTimeout(this.pulseSfxTimer);
    // A pending pulse resolves its await even though its timer is gone; the
    // face is left for `revive` to re-arm.
    const pulse = this.pulseResolve;
    this.pulse = null;
    this.pulseResolve = null;
    pulse?.();
    this.skips = 0;
    this.inEvent = false;
    this.skipCurrent = false;
    this.wake();
  }

  /** Resolve every wait of the current wave so the skipped event moves on. */
  private wake(): void {
    for (const done of [...this.waits]) done();
    this.waits.clear();
  }

  /** A click on blank board: skip exactly one event. A click during an event
   *  cuts it short and drops its face / pulse; with nothing in flight it
   *  queues a skip for the next event instead of dropping a face a finished
   *  event is still holding. */
  skipOne(): void {
    if (!this.presenting) return;
    const hadFace = !!this.flash || !!this.pulse;
    if (this.flash) {
      clearTimeout(this.flashTimer);
      clearTimeout(this.hitTimer);
      this.flash = null;
    }
    if (this.pulse) {
      clearTimeout(this.pulseTimer);
      clearTimeout(this.pulseSfxTimer);
      const resolve = this.pulseResolve;
      this.pulse = null;
      this.pulseResolve = null;
      resolve?.();
    }
    // Old event furniture (a banner / turn title) does not linger over the
    // event the skip advances to.
    clearTimeout(this.bannerTimer);
    this.banner = null;
    clearTimeout(this.payTimer);
    this.pay = null;
    clearTimeout(this.turnTimer);
    this.turnAnnouncement = null;
    clearTimeout(this.chainTitleTimer);
    this.chainTitle = null;
    if (this.inEvent) {
      // Already skipping this one: a second click owes the next event too.
      if (this.skipCurrent) this.skips++;
      this.skipCurrent = true;
      this.wake();
    } else if (!hadFace && this.queue.length) {
      this.skips++;
    }
    this.bump();
  }

  /** The log rows one event contributes (none when it says nothing). */
  private rowsFor(e: MatchEvent, names: Names): { rows: LogLine[]; line: string; indent: string; parent: number } {
    const parts = fmtMsgParts(e.msg, names);
    const line = partsText(parts) || fmtMsg(e.msg, names);
    // Group under the 「效果适用」 header: children indent one level past
    // their parent; a nested activation (a `"card"` event with a parent) and
    // its children nest one level deeper still. The child events stay in the
    // stream in code order for animations; the indent is presentational.
    const parent = e.parent ?? -1;
    let depth = 0;
    if (parent >= 0) depth = (this.actDepth.get(parent) ?? 0) + 1;
    if (e.type === "card") this.actDepth.set(e.id, depth);
    const indent = "  ".repeat(depth);
    const rows: LogLine[] = [];
    if (line) {
      rows.push({
        id: e.id, text: indent + line, turn: e.type === "turn",
        who: e.type === "turn" ? e.playerId : undefined,
        parts: parts.length ? parts : undefined,
        base: e.msg?.k === "log.move_on" ? indent + line : undefined,
      });
    }
    for (const r of e.results ?? []) {
      const rt = fmtMsg(r, names);
      if (rt) rows.push({ id: e.id, text: `${indent}  ${rt}`, turn: false });
    }
    return { rows, line, indent, parent };
  }

  /**
   * Append `newRows`, folding a walk republish into the row it continues: a
   * walk interrupted at every step republishes 「X 继续前进」 each time, which
   * becomes one row with a count. Returns whether it folded.
   */
  private appendRows(rows: LogLine[], e: MatchEvent, line: string, indent: string, newRows: LogLine[]): boolean {
    const last = rows[rows.length - 1];
    if (e.msg?.k === "log.move_on" && !e.results?.length && last?.base === indent + line) {
      const n = (last.repeat ?? 1) + 1;
      rows[rows.length - 1] = { ...last, repeat: n, text: `${last.base} ×${n}` };
      return true;
    }
    rows.push(...newRows);
    return false;
  }

  /**
   * Append `e`'s log rows. `history` marks the mount-time ingest of events
   * already in the state: those seal their once-per-flash id so a later
   * re-delivery of the same frame never animates (and never duplicates rows).
   *
   * The log keeps **every** row (it is windowed at render, not capped here),
   * and an event id that already has rows is never logged twice -- the state
   * window, the full-history fetch and a re-delivered stream overlap.
   */
  addLog(e: MatchEvent, opts?: { history?: boolean }): void {
    // Once-per-flash: a re-delivered frame of an id this view already played
    // (or sealed from history) contributes no second flash, no re-arm, and
    // no duplicate log rows.
    if (this.flashOnce.has(e.id)) return;
    if (e.id >= 0) {
      if (this.logged.has(e.id)) return;
      this.logged.add(e.id);
    }
    const names = e.type === "turn" ? turnNamesOf(this.view()?.state) : this.names();
    const { rows, line, indent, parent } = this.rowsFor(e, names);
    if (rows.length) {
      // Copied first: a walk republish folds into (rewrites) the last row.
      this.log = [...this.log];
      const folded = this.appendRows(this.log, e, line, indent, rows);
      // A folded line adds no new row, so nothing below it applies.
      if (folded) return;
    }
    // A body line that belongs to the activation currently on the flash rides
    // its face as the outcome summary (first two only). It never restarts the
    // beat: the face keeps the one blink and the one length it was shown with,
    // so no activation can drift into a second, slower-looking pace.
    if (parent >= 0 && e.type !== "card" && this.flash && !this.flash.out
        && this.flash.actId === parent
        && this.flash.detail.length < 2 && line) {
      this.flash = { ...this.flash, detail: [...this.flash.detail, line] };
    }
    // History rows have already been shown (or were never animated): seal
    // their flash identity so a reconnect / seek cannot play them now.
    if (opts?.history && (e.type === "flash" || e.type === "card" || e.type === "play")) this.flashOnce.seal(e.id);
  }

  /**
   * Seed `events` older than anything the log holds -- the state window and
   * the live stream only carry a tail. Rows land in id order ahead of the
   * existing ones (the stream may already have delivered newer events while
   * the fetch ran); ids already logged are skipped and the flashes stay
   * sealed, exactly like [`addLog`]'s history ingest.
   */
  mergeHistory(events: MatchEvent[]): void {
    const rows: LogLine[] = [];
    for (const e of events) {
      if (this.flashOnce.has(e.id)) continue;
      if (e.id >= 0) {
        if (this.logged.has(e.id)) continue;
        this.logged.add(e.id);
      }
      if (e.type === "flash" || e.type === "card" || e.type === "play") this.flashOnce.seal(e.id);
      const names = e.type === "turn" ? turnNamesOf(this.view()?.state) : this.names();
      const r = this.rowsFor(e, names);
      this.appendRows(rows, e, r.line, r.indent, r.rows);
    }
    if (!rows.length) return;
    // Everything new is older than the log's first positively-identified row
    // (negative ids are local stage lines, always newer than history).
    const at = this.firstNewer(rows[0].id);
    this.log = [...this.log.slice(0, at), ...rows, ...this.log.slice(at)];
    this.bump();
  }

  /** The index of the first row whose event id is past `id` (`log.length`
   *  when every event id is older). Local stage lines carry a negative id and
   *  sit between events, so they mark no position: only event ids count. */
  private firstNewer(id: number): number {
    for (let i = 0; i < this.log.length; i++) {
      const lid = this.log[i].id;
      if (lid >= 0 && lid > id) return i;
    }
    return this.log.length;
  }

  /** Names for message arguments (players/tiles/cards of the running match). */
  private names(): Names {
    return namesOf(this.view()?.state);
  }

  /** A new view arrived. Queued behind the events that led to it, the board
   *  adopts it the moment those have played -- not before (state running
   *  ahead of the animation) and not after later turns' events. */
  pushView(v: MatchView): void {
    if (!this.animating && !this.queue.length) return this.onView(v);
    this.queue.push({ view: v });
    void this.run();
  }

  push(e: MatchEvent): void {
    this.queue.push({ ev: e });
    void this.run();
  }

  /** The state moved from stage `from` to `mark.step`. The view arrives after
   *  the events that produced it (solo `pump` and the SSE frames both send
   *  events first), so queueing the change here plays it after them; until it
   *  plays, the log holds the stage the animation started in. */
  stageTo(from: number, mark: StageMark, fromTurn?: number): void {
    if (this.stage == null) this.stage = from;
    if (this.turn == null && mark.newTurn && fromTurn !== undefined) this.turn = fromTurn;
    this.queue.push({ mark });
    void this.run();
  }

  private async enterStage(m: StageMark, fast: boolean): Promise<void> {
    if (!m.newTurn) return this.toStage(m.step);
    // A new turn starts from no roll -- don't leave the previous player's face
    // sitting on the dice.
    this.dice = 0;
    if (m.turn !== undefined) this.turn = m.turn;
    // Announce whose turn it is once. The engine's 开始 → 运营 transition
    // stays in the log and does not add another popup or animation delay.
    this.toStage(1, true);
    if (m.label) {
      this.showTurn(m.label);
      if (!fast) await this.nap(TURN_MS);
    }
    if (m.step > 1) this.toStage(m.step, true);
  }

  /** Record each stage once: the roll opens 移动 itself, so a state that stops
   *  mid-walk (a [反击] window) must not log 移动 a second time. */
  private toStage(step: number, force = false): void {
    const cur = this.stage ?? this.view()?.state.step;
    this.stage = step;
    if (force || cur !== step) {
      this.log = [...this.log, {
        id: --this.localLogId, text: tr("board.logStage", { stage: tr(stageKey(step)) }), turn: false, stage: true,
      }];
      this.bump();
    }
  }

  private showChainTitle(text: string): void {
    this.chainTitle = { text, id: ++this.seq };
    clearTimeout(this.chainTitleTimer);
    this.chainTitleTimer = setTimeout(() => {
      this.chainTitle = null;
      this.bump();
    }, 1100 / Math.max(1, this.speed));
    this.bump();
  }

  private showBanner(title: string, body = ""): void {
    this.banner = { title, body, id: ++this.seq };
    clearTimeout(this.bannerTimer);
    this.bannerTimer = setTimeout(() => {
      this.banner = null;
      this.bump();
    }, 2200 / Math.max(1, this.speed));
    this.bump();
  }

  /** Fly the money: coins from the payer's seat to the payee's (or the bank),
   *  with a `−amount` badge on the payer and `+amount` on the payee, held for
   *  the event's beat and then faded. A skip drops it with the banner. */
  private showPay(from: number, to: number, amount: number, gain: number, kind: string): void {
    clearTimeout(this.payTimer);
    const id = ++this.seq;
    const scale = Math.max(1, this.speed);
    this.pay = { id, from, to, amount, gain, kind, out: false, ms: PAY_FLY_MS / scale };
    this.bump();
    this.payTimer = setTimeout(() => {
      if (this.pay?.id !== id) return;
      this.pay = { ...this.pay, out: true };
      this.bump();
      this.payTimer = setTimeout(() => {
        if (this.pay?.id !== id) return;
        this.pay = null;
        this.bump();
      }, PAY_FADE_MS / scale);
    }, (this.skipCurrent ? 0 : PAY_HOLD_MS) / scale);
  }

  /** A card left its hand (a `play` event): its face slides in and out with
   *  no halo -- a play whose effect never activates only passes by. A `card`
   *  activation of the same card while it is still up reuses this face and
   *  arms the single halo (`cardFlash`), so a play plus its activation is one
   *  continuous face. */
  private async playFlash(e: MatchEvent, fast: boolean): Promise<void> {
    if (!this.flashOnce.claim(e.id)) return;
    // A different card's face must not be overwritten unseen. The same card's
    // bare face is only held on: an immune play logs a second `play` for the
    // same card and must not replay the slide-in or its cue.
    while (this.flash && !this.disposed) {
      const shown = this.flash;
      if (shown.card === e.card && !shown.out && !shown.activation) {
        this.holdFlash(shown.id);
        if (!fast) sfx("card_play");
        return;
      }
      await sleep(30 / Math.max(1, this.speed));
    }
    if (this.disposed) return;
    const caption = tr("board.cardKind.play", {
      who: e.playerId >= 0 ? this.player(e.playerId) : tr("board.cardNeutral"),
    });
    this.showFlash(e.card, e.playerId, caption, false, "play", [], e.id, false);
    if (!fast) sfx("card_play");
  }

  /** The card activation flash: the face up for ~1.2s, barred in the owner's
   *  colour with a short caption, and marked 无效 when a counteraction negated
   *  it. The queue plays simultaneous activations one after another, so none
   *  is lost -- a new face waits for the previous one to fade. The hold is a
   *  timer, not a queue pause: the activation's own follow-ups (its roll, its
   *  effect lines) land on the face instead of waiting it out. */
  private async cardFlash(e: MatchEvent, fast: boolean): Promise<void> {
    // Ruling 1 + pulse reconciliation + once-per-flash: see [`flashPlay`].
    const p = flashPlay(this.flashOnce, e);
    if (p === "none") return;
    // An in-play card's 「效果适用」 lights its slot in the field row instead
    // of bringing the face to the centre. Slot and face share one length.
    if (p === "pulse") {
      const uid = this.fieldUid(e.uid ?? -1);
      if (uid !== null) {
        while (this.pulse && !this.disposed) await sleep(30 / Math.max(1, this.speed));
        if (this.disposed) return;
        this.pulseCard = e.card;
        // The queue waits out the whole pulse: two same-name cards light one
        // after the other, never together.
        await this.showPulse(uid, fast, !e.negated);
        return;
      }
    }
    // A genuine activation (play / [反击] / skill / event) names who did it.
    // An already-in-play card's 「效果适用」 line carries the why; the flash
    // shows that short why (plus a one-line outcome summary when there is
    // one) so the player sees why the card flashed. A proactive `"flash"` cue
    // carries its own "look here" line as the caption.
    const kind = e.kind ?? "";
    let caption: string;
    if (e.type === "flash") {
      caption = fmtMsg(e.msg, this.names()) || tr("board.cardEffect", { card: cardTitle(e.card) });
    } else if (KIND_KEY[kind]) {
      caption = tr(KIND_KEY[kind], { who: e.playerId >= 0 ? this.player(e.playerId) : tr("board.cardNeutral") });
    } else if (e.msg?.k === "log.effect_applied") {
      const reason = e.msg.a?.reason as { msg?: Msg } | undefined;
      const reasonText = reason && typeof reason === "object" && "msg" in reason ? fmtMsg(reason.msg, this.names()) : "";
      caption = reasonText || tr("board.cardEffect", { card: cardTitle(e.card) });
    } else {
      caption = tr("board.cardEffect", { card: cardTitle(e.card) });
    }
    // A negated activation's `results` name what negated it; a live one's
    // outcome lines ride the face as they arrive (`addLog`).
    const detail = (e.results ?? []).map((r) => fmtMsg(r, this.names())).filter(Boolean);
    // The hand play's face is already sliding by (`playFlash`): its activation
    // rides the same face and arms the one halo instead of stacking a second
    // appearance.
    const shown = this.flash;
    if (kind === "play" && shown && !shown.activation
        && shown.card === e.card && shown.owner === e.playerId) {
      this.flash = {
        ...shown, activation: true, out: false, hit: false, kind, actId: e.id,
        negated: shown.negated || !!e.negated, caption,
        detail: [...shown.detail, ...detail].slice(0, 2),
        sound: e.negated ? "prompt" : "",
      };
      this.armFlash(shown.id);
      this.bump();
      return;
    }
    while (this.flash && !this.disposed) await sleep(30 / Math.max(1, this.speed));
    if (this.disposed) return;
    this.showFlash(e.card, e.playerId, caption, !!e.negated, kind, detail, e.id);
  }

  /** `uid` when that field instance is still face-up to the viewer (the event
   *  recorded it was in play), else null -- the centre flash then plays. A
   *  face-down card that is your own still shows its face: it lights its
   *  slot. */
  private fieldUid(uid: number): number | null {
    if (uid < 0) return null;
    const v = this.view();
    for (const p of v?.state.players ?? []) {
      // `skill:` rules are not drawn in the field row (FieldSheet), so a skill's
      // hook has no slot to light: it keeps the centre flash.
      for (const c of p.field ?? []) {
        if (c.uid !== uid || c.card.startsWith("skill:")) continue;
        if (!c.faceDown || c.owner === v?.playerId) return uid;
      }
    }
    return null;
  }

  /** Slide the field slot out and light it; resolves when it has retracted.
   *  `fast` only mutes the sound: the blink itself keeps `PULSE_MS` at any
   *  speed setting. */
  private showPulse(uid: number, fast: boolean, sound: boolean): Promise<void> {
    const id = ++this.seq;
    const ms = PULSE_MS;
    this.pulse = { uid, id, ms };
    clearTimeout(this.pulseTimer);
    clearTimeout(this.pulseSfxTimer);
    // The cue rides the halo, not the slot's slide-out: the glow starts at
    // the 25% mark (`pulse-glow`'s delay), and a retracted slot drops it.
    if (!fast && sound) {
      this.pulseSfxTimer = setTimeout(() => {
        if (this.pulse?.id === id) sfx("card_play");
      }, ms * 0.25);
    }
    this.bump();
    const { promise, resolve } = Promise.withResolvers<void>();
    const done = () => {
      clearTimeout(this.pulseSfxTimer);
      if (this.pulse?.id === id) {
        this.pulse = null;
        this.bump();
      }
      if (this.pulseResolve === done) this.pulseResolve = null;
      resolve();
    };
    this.pulseResolve = done;
    this.pulseTimer = setTimeout(done, ms);
    return promise;
  }

  /** Put a card face up. An activation arms its halo (`armFlash`); a plain
   *  play only owes the slide-out (`holdFlash`). Both live exactly `PULSE_MS`. */
  private showFlash(card: string, owner: number, caption: string, negated: boolean, kind: string, detail: string[], actId = -1, activation = true): void {
    const id = ++this.seq;
    this.flash = {
      card, owner, caption, negated, out: false, id, activation,
      hit: false, hitMs: 0, detail, kind, actId,
      sound: activation ? (negated ? "prompt" : "card_play") : "",
    };
    if (activation) this.armFlash(id);
    else this.holdFlash(id);
    this.bump();
  }

  /** The slide-out charge of a face with no halo (a plain hand play): the
   *  same total length as an activation's beat, minus the blink. */
  private holdFlash(id: number): void {
    clearTimeout(this.flashTimer);
    clearTimeout(this.hitTimer);
    const out = () => {
      if (this.flash?.id !== id) return;
      this.flash = { ...this.flash, out: true, hit: false };
      this.bump();
      this.flashTimer = setTimeout(() => {
        if (this.flash?.id !== id || !this.flash.out) return;
        this.flash = null;
        this.bump();
      }, CARD_FLASH_FADE_MS);
    };
    const started = Date.now();
    const beat = () => {
      if (this.flash?.id !== id) return;
      // A prompt can hold the play's activation decision (a counteraction
      // window): keep the face while the board waits for the answer, but
      // never let an unrelated prompt pin the face -- and the queue behind
      // it -- past a few beats.
      if (this.view()?.state.prompt.id && Date.now() - started < PULSE_MS * 4) {
        this.flashTimer = setTimeout(beat, 250);
        return;
      }
      out();
    };
    this.flashTimer = setTimeout(beat, PULSE_MS - CARD_FLASH_FADE_MS);
  }

  /** Start the flash's beat, on the field slot's clock: the face stays up for
   *  the one `PULSE_MS`, its halo starting at the field glow's 25% and lasting
   *  its 40%. The blink is the same at every speed setting -- the speed toggle
   *  scales the queue, not the flicker. Body lines arriving later attach to
   *  the face without re-arming this beat, so every face blinks exactly once
   *  and lives the same length. Only a remount (`revive`) re-arms. */
  private armFlash(id: number): void {
    // The field slot's own blink, which the face copies end to end.
    const hold = PULSE_MS;
    const wait = hold * 0.25;
    const hit = hold * 0.4;
    const fade = CARD_FLASH_FADE_MS;
    clearTimeout(this.flashTimer);
    clearTimeout(this.hitTimer);
    // Re-arming restarts the beat: the class is dropped now and put back for
    // the next hit, which also restarts the CSS animation.
    if (this.flash) {
      this.flash = { ...this.flash, hit: false, hitMs: hit };
      this.bump();
    }
    this.hitTimer = setTimeout(() => {
      if (this.flash?.id !== id) return;
      // The cue rides the halo, not the face's appearance: the blink starts
      // (and restarts on a revive) exactly here.
      if (this.flash.sound) sfx(this.flash.sound);
      this.flash = { ...this.flash, hit: true, hitMs: hit };
      this.bump();
      this.hitTimer = setTimeout(() => {
        if (this.flash?.id !== id) return;
        this.flash = { ...this.flash, hit: false };
        this.bump();
      }, hit);
    }, wait);
    this.flashTimer = setTimeout(() => {
      if (this.flash?.id !== id) return;
      clearTimeout(this.hitTimer);
      this.flash = { ...this.flash, out: true, hit: false };
      this.bump();
      this.flashTimer = setTimeout(() => {
        if (this.flash?.id !== id || !this.flash.out) return;
        this.flash = null;
        this.bump();
      }, fade);
    }, hold - fade);
  }

  /** An `effect` line whose source is a card: it rides that card's flash (the
   *  same 「<卡名> 的效果：…」 wording the log keeps) instead of popping the
   *  effect modal -- 正论暴击 and every other `ctx::effect` land here. With no
   *  flash up the card's face comes back, line attached. */
  private async rideEffect(card: string, owner: number, text: string): Promise<void> {
    // The card is lit in the field row: its effect lines stay in the log.
    if (this.pulse && !this.flash && this.pulseCard === card) return;
    const f = this.flash;
    if (f && f.card === card && !f.out) {
      // A hook's generic 「<卡名> 的效果」 caption repeats what the line says;
      // drop it and let the line speak. A named trigger keeps its caption.
      // The beat is left alone -- the face blinks once and keeps its length.
      const caption = KIND_KEY[f.kind] ? f.caption : "";
      this.flash = { ...f, caption, detail: [...f.detail, text] };
      this.bump();
      return;
    }
    while (this.flash && !this.disposed) await sleep(30 / Math.max(1, this.speed));
    if (this.disposed) return;
    this.showFlash(card, owner, "", false, "", [text]);
  }

  private showTurn(label: string): void {
    this.turnAnnouncement = { label, id: ++this.seq };
    clearTimeout(this.turnTimer);
    this.turnTimer = setTimeout(() => {
      this.turnAnnouncement = null;
      this.bump();
    }, TURN_MS / Math.max(1, this.speed));
    this.bump();
  }

  private async run(): Promise<void> {
    if (this.animating) return;
    this.animating = true;
    this.pos = this.shownView()?.state.players.map((x) => x.pos) ?? null;
    this.bump();
    while (this.queue.length && !this.disposed) {
      const it = this.queue.shift()!;
      // `view` frames are instant and never spend a queued click skip.
      this.inEvent = !("view" in it);
      this.skipCurrent = this.inEvent && this.skips > 0;
      if (this.skipCurrent) this.skips--;
      try {
        if ("view" in it) { this.onView(it.view); this.bump(); continue; }
        if ("mark" in it) await this.enterStage(it.mark, this.fast());
        else await this.play(it.ev, this.fast());
      } catch (err) {
        console.error(err);
      } finally {
        this.inEvent = false;
        this.skipCurrent = false;
      }
    }
    if (this.disposed) return;
    this.animating = false;
    this.pos = null;
    // A walk halted mid-route (CiRCLE's reward prompt, or any hook still
    // settling in the move stage) keeps its remaining route lit: the queue is
    // empty only until the engine publishes the next segment.
    const st = this.shownView()?.state;
    const midWalk = !!st && (st.prompt.id > 0 || st.step === 3);
    if (!(midWalk && this.route && this.route.length > 0)) this.route = null;
    // Caught up: the last stage played is the state's own.
    this.stage = null;
    this.turn = null;
    this.onDrain();
    this.bump();
  }

  private player(playerId: number): string {
    return this.names().playerId(playerId);
  }

  private async diceAnim(value: number): Promise<void> {
    this.rolling = true;
    sfxDice("roll");
    for (let k = 0; k < DICE_ROLL_MS / 55; k++) {
      this.dice = 1 + Math.floor(Math.random() * 20);
      this.bump();
      await this.nap(55);
    }
    this.dice = value;
    this.rolling = false;
    this.bump();
    sfxDice("result");
  }

  /** The fast path skips the rolling face, not the sound: the roll, then the
   *  landing after the beat `diceAnim` would have taken. */
  private diceSkip(value: number): void {
    sfxDice("roll");
    this.dice = value;
    setTimeout(() => sfxDice("result"), 300);
  }

  /**
   * The tiles the same walk goes on to cover in the segments queued behind
   * the one ending at `end`. The engine publishes a new `move` each time a
   * per-step hook logs (薰's 火罐 every step), so one walk arrives in many
   * pieces with card / fire events between; reading ahead lets the route stay
   * lit for the whole walk, as it does for a walk published in one piece.
   */
  private routeAhead(playerId: number, end: number): number[] {
    const n = D.tiles.length;
    const out: number[] = [];
    let at = end;
    for (const it of this.queue) {
      if ("mark" in it) break;
      if ("view" in it) continue;
      const q = it.ev;
      if (q.type === "move" && q.playerId === playerId && q.from === at && q.value) {
        const dir = q.value > 0 ? 1 : -1;
        for (let k = 0; k < Math.abs(q.value); k++) {
          at = (((at + dir) % n) + n) % n;
          out.push(at);
        }
      } else if (["move", "diceRollBefore", "teleport", "turn"].includes(q.type) && (q.playerId === playerId || q.type === "turn")) {
        break;
      }
    }
    return out;
  }

  /** The per-step pace of a walk segment; 0 means the step is instant
   *  (explicit 4x replay only -- live matches always show each movement
   *  frame, at the one walk pace). */
  private walkHop(): number {
    return this.replay && this.speed >= 4 ? 0 : WALK_STEP_MS;
  }

  private async walk(playerId: number, from: number, steps: number, hop: number, stepsLeft = 0): Promise<void> {
    if (!this.pos) return;
    const n = D.tiles.length;
    const dir = steps >= 0 ? 1 : -1;
    let p = from;
    this.pos = setSeat(this.pos, playerId, from);
    const ahead: number[] = [];
    for (let k = 1, q = from; k <= Math.abs(steps); k++) {
      q = (((q + dir) % n) + n) % n;
      ahead.push(q);
    }
    // The engine says how many steps follow this segment (a walk is cut at every
    // CiRCLE, and the next segment only exists after the reward settles); the
    // queue read-ahead covers cuts by per-step hooks.
    const end = ahead.length ? ahead[ahead.length - 1] : from;
    let more = hop > 0 ? this.routeAhead(playerId, end) : [];
    if (hop > 0 && stepsLeft > more.length) {
      more = [];
      for (let k = 1, q = end; k <= stepsLeft; k++) {
        q = (((q + dir) % n) + n) % n;
        more.push(q);
      }
    }
    // A continuation of a walk whose route is already lit: keep it as is.
    const carried = hop > 0 && !!this.route && this.route.length > 0 && this.route[0] === ahead[0];
    if (hop > 0 && !carried) this.route = ahead.concat(more);
    this.bump();
    try {
      // A beat to read the lit route before the token sets off.
      if (hop > 0 && !carried && ahead.length > 0) await this.nap(300);
      for (let k = 0; k < Math.abs(steps); k++) {
        p = (((p + dir) % n) + n) % n;
        this.pos = setSeat(this.pos, playerId, p);
        if (this.route) this.route = this.route.slice(1);
        if (hop > 0) {
          this.hop = { playerId, id: ++this.seq };
          sfx("step");
          this.bump();
          await this.nap(hop);
        }
      }
    } finally {
      this.hop = null;
      // Between segments (CiRCLE settles here) the rest of the route stays lit.
      if (!more.length) this.route = null;
      this.bump();
    }
  }

  /** Wait for the card face on the flash to leave (its hold is a timer). */
  private async flashGone(): Promise<void> {
    while (this.flash && !this.disposed) await sleep(30 / Math.max(1, this.speed));
  }

  /** A card joins the chain: it flashes (the initiating card first) and is
   *  appended to the chain stack. The Chain banner and the stack itself wait
   *  for the second card -- a lone card, and every non-card timing, is only
   *  the flash. */
  private async chainLink(e: MatchEvent, fast: boolean): Promise<void> {
    const seq = e.value;
    const quiet = this.noFlash();
    if (seq <= 1 || !this.chain) {
      this.chain = { links: [], shown: false, resolving: false, active: 0, done: [] };
    }
    // A timing with no card of its own (a roll, a payment, a landing, a
    // status / tile rule ...) has no face to show on the chain overlay.
    if (!isCardFaceId(e.card)) return;
    const link = { seq, card: e.card, owner: e.playerId, fresh: ++this.seq };
    if (!quiet) {
      await this.cardFlash({ ...e, kind: "counter", msg: e.msg, results: [], negated: false }, false);
      await this.flashGone();
      if (this.disposed) return;
    }
    this.chain.links = [...this.chain.links, link];
    // Two cards make a chain; the first one only flashed.
    if (this.chain.links.length >= 2 && !quiet) {
      // The chain appears only while a card attaches, then goes.
      const ch = this.chain;
      const opening = ch.links.length === 2;
      ch.shown = true;
      sfx("place");
      if (opening) {
        if (!fast) sfx("prompt");
        this.showChainTitle(tr("anim.chain"));
      }
      this.bump();
      await this.nap(opening ? 1100 : chainStep(CHAIN_LINK_MS, ch.links.length));
      ch.shown = false;
      this.bump();
    }
  }

  /** The closed chain settles newest-first: a Resolve title, then each card
   *  link is shown for a beat as it comes off the chain. The chain is gone
   *  before the link's effect events play, so each effect lands right after
   *  its card. A chain of one card never showed the overlay and settles
   *  without it; a non-card link has no face and settles silently. */
  private async chainResolve(e: MatchEvent): Promise<void> {
    const quiet = this.noFlash();
    const ch = this.chain;
    if (!ch) return;
    // `multi` = the overlay exists (two cards or more).
    const multi = ch.links.length >= 2;
    if (e.value === 0) {
      ch.resolving = true;
      if (!quiet && multi) {
        sfx("prompt");
        this.showChainTitle(tr("anim.resolve"));
        await this.nap(900);
      }
      return;
    }
    const onChain = ch.links.some((l) => l.seq === e.value);
    ch.active = e.value;
    if (!quiet && multi && onChain) {
      ch.shown = true;
      sfx("card_play");
      this.bump();
      await this.nap(chainStep(CHAIN_RESOLVE_MS, ch.links.length));
    }
    // The card fades off the chain, then the board is clear for its effect.
    ch.done = [...ch.done, e.value];
    if (!quiet && multi && onChain) {
      this.bump();
      await this.nap(250);
    }
    ch.shown = false;
    // Link 1 settles last: the chain is over.
    if (e.value === 1 && this.chain === ch) this.chain = null;
    this.bump();
  }

  private async play(e: MatchEvent, fast: boolean): Promise<void> {
    const body = fmtMsg(e.msg, this.names());
    this.addLog(e);
    this.bump();
    const v = this.view();
    const playerId = e.playerId;
    const ok = playerId >= 0 && !!v && playerId < v.state.players.length;
    const wait = (ms: number) => (fast ? Promise.resolve() : this.nap(ms));
    // A route left lit between walk segments is dropped by a turn change or a teleport.
    if (e.type === "turn" || e.type === "teleport") this.route = null;
    switch (e.type) {
      case "turn":
        // The queued new-turn marker announces whose turn it is once.
        if (!ok) break;
        if (!fast) sfx(playerId === v!.playerId ? "my_turn" : "turn");
        await wait(300);
        break;
      case "diceRollBefore": {
        if (!ok) break;
        // The main move roll is where 移动 begins. The engine usually passes
        // through MOVE inside one call, so no state shows it -- the roll does.
        this.toStage(3);
        const d = Math.abs(e.dice || e.value);
        if (!fast) await this.diceAnim(d);
        else this.diceSkip(d);
        this.showBanner(tr("board.roll", { n: d }), body);
        await wait(450);
        // A burst of reward/card events may fast-forward the log, but must
        // still show the path. Only explicit 4x replay skips movement frames.
        await this.walk(playerId, e.from, e.value, this.walkHop(), e.ahead ?? 0);
        break;
      }
      case "dice": {
        // A card's own roll (`ctx::roll`): same dice visual and pacing as the
        // main move roll, so a card's 「roll 1d10」 reads as a roll and settles
        // before the effect it decides is applied.
        if (!ok) break;
        const d = Math.abs(e.dice || e.value);
        if (!fast) await this.diceAnim(d);
        else this.diceSkip(d);
        this.showBanner(tr("board.roll", { n: d }), body);
        await wait(450);
        break;
      }
      case "effect": {
        // Which effect a card just applied. Additive to the log line the same
        // message already produced. An effect with a source card rides that
        // card's flash (正论暴击 and kin: no modal of their own); only an
        // unattributed one keeps the popup window.
        if (this.noFlash()) break;
        if (isCardFaceId(e.card)) {
          await this.rideEffect(e.card, playerId, body);
          await wait(fast ? 0 : 250);
          break;
        }
        if (!fast) sfx("place");
        showEffect(body, EFFECT_HOLD_MS);
        await wait(EFFECT_HOLD_MS);
        break;
      }
      case "move":
        if (!ok) break;
        this.showBanner(this.player(playerId), body);
        // One pace for every walk: a cut continuation (the engine publishes a
        // `move` per tile whose hook logged) carries on exactly as the roll
        // it continues.
        await this.walk(playerId, e.from, e.value, this.walkHop(), e.ahead ?? 0);
        break;
      case "teleport":
        if (!ok || !this.pos) break;
        if (!fast) sfx("teleport");
        this.pos = setSeat(this.pos, playerId, e.to);
        this.bump();
        await wait(350);
        break;
      case "rent": case "pay": {
        const rent = e.type === "rent";
        const to = e.other >= 0 ? e.other : -1;
        const amount = Math.abs(e.value || 0);
        // A split / redirect pays the payee less than the payer loses; the
        // engine states that extra figure on a `log.with_received` wrapper.
        const split = e.msg && typeof e.msg === "object" && e.msg.k === "log.with_received" ? e.msg.a?.gain : undefined;
        const gain = split && "n" in split ? Math.abs(split.n) : amount;
        this.showBanner(rent ? tr("anim.payRent") : tr("anim.pay"), body);
        if (!fast) {
          sfx("coin_pay");
          if (amount > 0) this.showPay(playerId, to, amount, gain, e.type);
        }
        await wait(amount > 0 ? (rent ? 1260 : 980) : 250);
        break;
      }
      case "buy": this.showBanner(tr("anim.buyOk"), body); if (!fast) sfx("buy"); await wait(600); break;
      case "build": this.showBanner(tr("anim.build"), body); if (!fast) sfx("build"); await wait(600); break;
      case "mortgage": case "redeem":
        this.showBanner(e.type === "mortgage" ? tr("board.mortgageDeeds") : tr("board.redeemDeeds"), body);
        if (!fast) sfx("mortgage");
        await wait(500);
        break;
      case "forcebuy": this.showBanner(tr("anim.forceBuy"), body); if (!fast) sfx("buy"); await wait(800); break;
      case "bankrupt": case "left":
        if (!ok) break;
        this.showBanner(e.type === "bankrupt" ? (playerId === v!.playerId ? tr("anim.youBankrupt") : tr("anim.bankruptOf", { who: this.player(playerId) })) : tr("anim.leftOf", { who: this.player(playerId) }), body);
        if (!fast) sfx(e.type === "bankrupt" ? "bankrupt" : "place");
        await wait(1400);
        break;
      case "vote": this.showBanner(tr("board.voteTitle"), body); if (!fast) sfx("prompt"); break;
      case "inspection":
        // A look opened (`inspection` event, one per begin). The turned cards
        // ride the view (`MatchView.inspection` / the seat's `reveal`); the
        // event is only the banner cue.
        this.showBanner(tr("anim.inspection"), body);
        if (!fast) sfx("draw");
        await wait(300);
        break;
      case "reveal":
        // `ctx::reveal_pile` / `ctx::reveal_card` published ids to the table
        // (`reveal` event); the overlay rides the seat's `reveal`. A one-card
        // reveal carries the id, a pile reveal only the count.
        if (e.card) this.lastDiscard = e.card;
        else this.showBanner(tr("anim.reveal"), body);
        if (!fast) sfx("draw");
        await wait(e.card ? 300 : 400);
        break;
      case "draw": case "mulligan": case "discard": case "ai":
        this.showBanner(({ draw: tr("anim.draw"), discard: tr("anim.discard"), mulligan: tr("anim.redraw"), ai: tr("anim.aiTakeover") } as Record<string, string>)[e.type], body);
        if (e.type === "discard" && e.card) this.lastDiscard = e.card;
        if (!fast && EVENT_SFX[e.type]) sfx(EVENT_SFX[e.type]);
        await wait(450);
        break;
      case "play":
        // The card leaves the hand and its face slides in. A following
        // `card` activation reuses that face and adds its one halo; without
        // one, the face only slides out again.
        if (!e.card) break;
        this.lastDiscard = e.card;
        // Above 2x the face is skipped, but a live match still keeps its cue.
        if (this.noFlash()) {
          if (!fast) sfx("card_play");
          break;
        }
        await this.playFlash(e, fast);
        break;
      case "card":
        // A card's effect activated -- or a counteraction negated it. This is
        // the one card flash: hand plays, skill presses, event draws, [反击]
        // bodies and field-card hooks all land here. The event's own `flash`
        // (set at commit) is the final decision -- `cardFlash` / `flashPlay`
        // honour it, and a negated activation (无效) always shows. A board-rule
        // host (status / tile / mark) has no face -- flashing an empty card
        // would put a non-card on screen, so it stays log-only.
        if (!isCardFaceId(e.card)) break;
        this.lastDiscard = e.card;
        if (this.noFlash()) break;
        await this.cardFlash(e, fast);
        break;
      case "chain": await this.chainLink(e, fast); break;
      // "settles" since the rename; "resolve" is the archived-record spelling.
      case "settles":
      case "resolve": await this.chainResolve(e); break;
      case "flash":
        // Proactive "look here" cue (`ctx::flash_card` / `flash_tile`): the
        // named card's face, or a tile banner when there is no card. Parent-
        // linked under the activation; once-per-flash by event id.
        if (this.noFlash()) break;
        if (isCardFaceId(e.card)) {
          this.lastDiscard = e.card;
          await this.cardFlash(e, fast);
          break;
        }
        if (flashPlay(this.flashOnce, e) === "none") break;
        this.showBanner(body);
        await wait(fast ? 0 : 700);
        break;
      case "event": if (!fast) sfx("event_card"); this.showBanner(tr("anim.event"), body); await wait(900); break;
      case "eventend": this.showBanner(tr("anim.eventEnd"), body); await wait(500); break;
      case "status": this.showBanner(ok ? this.player(playerId) : tr("anim.status"), body); await wait(500); break;
      case "skill": this.showBanner(ok ? tr("anim.skillOf", { who: this.player(playerId) }) : tr("anim.skill"), body); if (!fast) sfx("place"); await wait(500); break;
      case "place": case "unplace": this.showBanner(e.type === "place" ? tr("anim.place") : tr("anim.unplace"), body); if (!fast) sfx("place"); await wait(450); break;
      case "pass": {
        // The start-square reward prints money to the seat (`Pay` with
        // `typ = pass`, `value` = amount): fly it out of the bank like any
        // other bank payout, so both bank directions read.
        const amount = Math.abs(e.value || 0);
        if (!fast) {
          sfx(EVENT_SFX[e.type]);
          if (amount > 0) this.showPay(-1, playerId, amount, amount, e.type);
        }
        await wait(amount > 0 ? 840 : 250);
        break;
      }
      case "gain": case "lose": {
        const raw = e.value || 0;
        const amount = Math.abs(raw);
        // The type alone does not name the direction: a negative `gain_fixed`
        // is a bare loss, and a `lose` carrying `other` is a seat-to-seat
        // purchase (the buyer is `playerId`).
        const loss = e.type === "lose" || raw < 0;
        const from = loss ? playerId : -1;
        const to = loss ? (e.other >= 0 ? e.other : -1) : playerId;
        const split = e.msg && typeof e.msg === "object" && e.msg.k === "log.with_received" ? e.msg.a?.gain : undefined;
        const gain = split && "n" in split ? Math.abs(split.n) : amount;
        if (!fast) {
          sfx(EVENT_SFX[e.type]);
          if (amount > 0) this.showPay(from, to, amount, gain, e.type);
        }
        await wait(amount > 0 ? 840 : 150);
        break;
      }
      default: await wait(120);
    }
  }
}

/** The board's view of the session plus the event animator. */
export function useBoardSession(sess: GameSession): { view: MatchView | null; at: number; anim: Animator } {
  const [, bump] = useReducer((x: number) => x + 1, 0);
  const [state, set] = useState<{ view: MatchView | null; at: number }>(() => ({ view: sess.view, at: performance.now() }));
  // `viewRef` is the newest view from the session; `state.view` is what the
  // board draws. A view that arrives while events are still playing is held
  // (the events precede their view), so every panel -- player bars, tile
  // owners, field cards, money -- changes only once the animation has caught
  // up, instead of running ahead of it. The drain below releases it.
  const viewRef = useRef(state.view);
  const shownRef = useRef(state.view);
  shownRef.current = state.view;
  const animRef = useRef<Animator | null>(null);
  if (!animRef.current) {
    const a = new Animator(bump, () => viewRef.current, sess.kind === "replay");
    a.shownView = () => shownRef.current;
    a.onView = (v) => {
      shownRef.current = v;
      set({ view: v, at: performance.now() });
    };
    a.onDrain = () => {
      if (viewRef.current !== shownRef.current) set({ view: viewRef.current, at: performance.now() });
    };
    for (const e of sess.view?.state.events ?? []) a.addLog(e, { history: true });
    animRef.current = a;
  }
  // The state frame carries only a tail. Ask the session for everything it
  // still has and slot the older rows in behind the ones just seeded, after a
  // beat: a replay scrub remounts the board per seek, and only the mount that
  // settles should pay for a whole-history fetch.
  useEffect(() => {
    const a = animRef.current!;
    const t = setTimeout(() => {
      void sess.historyEvents().then((evs) => a.mergeHistory(evs)).catch(() => undefined);
    }, 150);
    return () => clearTimeout(t);
  }, [sess]);
  useEffect(() => {
    const a = animRef.current!;
    // Both the hand's live controls and replay transport drive local speed.
    const syncSpeed = () => {
      a.speed = sess.animSpeed;
    };
    syncSpeed();
    const off = sess.subscribe(
      (v) => {
        const prev = viewRef.current?.state;
        viewRef.current = v;
        a.pushView(v);
        // Queue stage changes for the match log after their events. Only a
        // new turn gets an announcement over the board.
        const now = v.state;
        if (prev && now.phase === "play" && (prev.turn !== now.turn || prev.step !== now.step)) {
          const newTurn = prev.turn !== now.turn;
          const who = namesOf(now).playerId(now.turn);
          const label = newTurn ? (now.turn === v.playerId ? tr("anim.yourTurn") : tr("anim.turnOf", { who })) : undefined;
          a.stageTo(prev.step, { step: now.step, newTurn, label, turn: now.turn }, prev.turn);
        }
      },
      (e) => a.push(e),
      syncSpeed,
    );
    return () => {
      off();
    };
  }, [sess]);
  useEffect(() => {
    animRef.current!.revive();
    return () => animRef.current?.dispose();
  }, []);
  return { ...state, anim: animRef.current };
}
