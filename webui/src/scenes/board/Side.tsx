// Compact turn controls at the bottom left; the Hand is docked below the map.

import { memo, useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { handLimit } from "../../core/hand";
import { sceneImg } from "../../core/assets";
import { cx } from "../../core/cx";
import { D, cardTitle, cardText, cardArtUrl } from "../../core/data";
import { useLatestRef } from "../../hooks/latest";
import { useAutoplay } from "../../core/hooks";
import { useEventListener, useHotkeys } from "../../hooks/dom";
import { useDockRaise } from "../../hooks/dock";
import { holdPeek } from "../../hooks/hold";
import { PICK_ATTR, usePickDeselect } from "../../hooks/pick";
import { useResetScroll } from "../../hooks/measure";
import type { GameSession } from "../../game/session";
import { AutoToggle, ThinkingPill } from "../../ui/AutoToggle";
import { Btn } from "../../ui/Button";
import { CardFace, type CardAction, showCard, TagChip } from "../../ui/Card";
import { bandColor } from "../../ui/Character";
import { usePromptSheet } from "../../ui/Modal";
import { useStandingMode, stickCard } from "../../ui/CardPreview";
import { SkillBody } from "../../ui/SkillBody";
import { act, type Model } from "./model";
import { byTitle, cardKeys, showDeck, showDeedList } from "./Popups";
import { downCardsOf, downStackWidth, FaceDownStack } from "./FaceDownStack";
import { fieldMarkers, type Marker } from "./markers";
import { MarkerChip } from "./MarkerChip";
import { useCompactValue } from "../../app/Stage";
import { designBox } from "../../app/stageScale";
import { BOARD_MID, COMPACT_MID, SKILL_CARD_W, SKILL_FAN_GAP, SKILL_STEP } from "../../styles/layout";
import s from "./Side.module.css";
import { t as tr } from "../../i18n/t";
import { fmtMsg } from "../../i18n/msg";
import { stateLabel } from "../../i18n/stateLabel";
import { namesOf } from "../../core/names";

export const Side = memo(function Side({ sess }: { sess: GameSession }) {
  const auto = useAutoplay(sess);
  const deeds = useCallback(() => showDeedList(sess), [sess]);
  // A replay is read-only: every action control (skill, roll / continue,
  // mortgage, redeem) is hidden, not disabled, and the grid collapses away --
  // the left column is just the players. Inspection (tiles, cards, log) stays.
  if (sess.readOnly) return null;
  return (
    <div className={s.actions}>
      <Btn icon="account_balance" className={s.act} disabled={auto} onClick={deeds}>{tr("board.deeds")}</Btn>
    </div>
  );
});

/** Only appears when somebody has already requested an online settlement. */
export const SettleVote = memo(function SettleVote({ m, sess }: { m: Model; sess: GameSession }) {
  const auto = useAutoplay(sess);
  const vote = m.S.vote;
  const k = vote.players.indexOf(m.playerId);
  if (!vote.id) return null;
  return (
    <div className={s.vote}>
      <span>{tr("board.voteStatus", { n: vote.answers.filter((a) => a === 1).length, total: vote.players.length })}</span>
      {/* Replay keeps the tally as read-out and drops the buttons. */}
      {!sess.readOnly && k >= 0 && vote.answers[k] < 0 && <div className={s.voteActions}>
        <Btn kind="pink" size="small" disabled={auto} onClick={() => void act(sess, { act: "vote", value: 1 })}>{tr("board.voteFor")}</Btn>
        <Btn size="small" disabled={auto} onClick={() => void act(sess, { act: "vote", value: 0 })}>{tr("board.voteAgainst")}</Btn>
      </div>}
    </div>
  );
});

/**
 * One pressable skill on the stack. `id` / `enabled` / `reason` come from the
 * engine's `MatchView.skills` (gated through the same `cant_act` the
 * `act: "skill"` request takes). Name / body resolve from the rule id.
 */
type SkillSlot = {
  id: string;
  enabled: boolean;
  /** Already-formatted reason, or empty when the card is usable. */
  reason: string;
  /** Already-formatted skill body (the hover preview's text). */
  text: string;
  /** Tooltip: body when usable, the refusal when not. */
  tip: string;
};

/**
 * The live markers a skill card carries, for its top-right corner: the field
 * instance's own markers (`markers.ts` -- crystals, CP, a countdown, named
 * counters) plus the player's counter units bound to that instance (fire pots
 * and the like when a skill keeps them as its own counter). Zero counts are
 * dropped. A name with no display phrase is dropped too -- never printed as
 * its wire key.
 */
export function skillMarks(p: Model["S"]["players"][number] | undefined, id: string): { key: string; mk?: Marker; label?: string; title: string }[] {
  const fc = p?.field?.find((c) => c.card === id);
  if (!p || !fc) return [];
  // The instance's own markers, from the shared chip table (`markers.ts`) --
  // here rendered as the skill card's own corner chips.
  const out: { key: string; mk?: Marker; label?: string; title: string }[] =
    fieldMarkers(fc).map((mk) => ({ key: mk.key, mk, title: mk.note }));
  for (const tok of p.tokens ?? []) {
    if (tok.instance !== fc.uid || tok.value <= 0) continue;
    const label = stateLabel(tok.name);
    if (label) out.push({ key: `t:${tok.name}`, label: `${label}×${tok.value}`, title: `${label} ×${tok.value}` });
  }
  return out;
}

/** The viewer's pressable skills, straight from the engine's list. */
export function skillSlots(m: Model): SkillSlot[] {
  const names = namesOf(m.S);
  return (m.v.skills ?? []).map((a) => {
    const text = cardText(a.id) || fmtMsg(a.text, names);
    const reason = a.enabled ? "" : fmtMsg(a.reason, names) || tr("skills.unavailable");
    return { id: a.id, enabled: a.enabled, reason, text, tip: a.enabled ? text : reason };
  });
}

/**
 * One skill face on the stack: its own memo boundary, so a pick flip, a
 * neighbour's marker change or the dock's hover state leaves the other faces
 * (and their `<img>`s) alone. Handlers are ref-indirected to keep that memo
 * honest -- a fresh closure per render is what defeats it.
 */
const SkillFace = memo(function SkillFace({ id, enabled, reason, text, on, usable, isUsing, fire, onPick, peek, unpeek }: {
  id: string;
  enabled: boolean;
  reason: string;
  text: string;
  on: boolean;
  usable: boolean;
  isUsing: () => boolean;
  fire: (id: string) => void;
  onPick: (id: string | null) => void;
  peek: (id: string, note: string, text?: string) => void;
  unpeek: () => void;
}) {
  const latest = useLatestRef({ id, enabled, reason, text, on, usable, isUsing, fire, onPick, peek, unpeek });
  const onClick = useCallback(() => {
    const v = latest.current;
    if (v.isUsing()) return;
    if (!v.on) return void v.onPick(v.id);
    v.onPick(null);
    // The detail popup is the confirmation: its button fires the skill.
    const acts: CardAction[] = v.usable ? [{ label: tr("board.useSkill"), enabled: true, run: () => v.fire(v.id) }] : [];
    showCard(v.id, acts, v.enabled ? v.text : v.reason);
  }, [latest]);
  const onHover = useCallback(() => {
    const v = latest.current;
    v.peek(v.id, v.enabled ? "" : v.reason, v.text);
  }, [latest]);
  return (
    <CardFace
      id={id}
      size="mini"
      width={SKILL_CARD_W}
      className={s.skillCard}
      on={on}
      playable={usable}
      onClick={onClick}
      onMouseEnter={onHover}
      onMouseLeave={unpeek}
      onFocus={onHover}
      onBlur={unpeek}
    />
  );
});

/**
 * The player's pressable skills as a dense horizontal stack on the left of the
 * hand fan, inside the dock so it rises and retracts with the hand. Straight
 * row -- no arc, no rotation -- overlapping tighter than the fan so 1-4 skills
 * (character + band + any granted) read as one short strip. Hover lifts a card
 * to the top of the stack and feeds the same standing preview the hand uses.
 * Click is the hand's two-step: first click highlights the card, clicking it
 * again opens the detail popup, whose button is the confirmation that fires
 * the skill (inspect-only when disabled, 托管, replay, a prompt sheet up, or a
 * use already in flight). The pick is a lens, not a mode: a pointer-down
 * anywhere outside that card drops it again.
 * The list is the engine's (`MatchView.skills`): only rules with an
 * activatable `On::Play` appear, each already gated. Passive / hook rules
 * never land here -- they have no activation and are read from the
 * character's skill text instead.
 */
const SkillStack = memo(function SkillStack({ m, sess, peek, unpeek }: {
  m: Model;
  sess: GameSession;
  peek: (id: string, note: string, text?: string) => void;
  unpeek: () => void;
}) {
  const auto = useAutoplay(sess);
  const sheet = usePromptSheet();
  const slots = skillSlots(m);
  const me = m.me;
  // One use in flight: a second click before the engine answers is dropped.
  // A ref, not state -- it is a click latch with no visual, so it must not
  // repaint the stack (and defeat every face's memo) to do its job.
  const using = useRef(false);
  const isUsing = useCallback(() => using.current, []);
  // First click selects (highlighted border); clicking the selected card opens
  // the detail popup -- same two-step as the hand and the field row. Clicking
  // anywhere else drops the pick again -- it is a lens, not a mode.
  const [picked, setPicked] = useState<string | null>(null);
  const unpick = useCallback(() => setPicked(null), []);
  usePickDeselect(picked, unpick);
  // Always keep the row mounted, even through a transient empty (`skills`
  // briefly absent online before the extras land): tearing the container and
  // its CardFace <img>s down is what flashes the skill art. An empty row
  // collapses to zero size and leaves no gap.
  const fire = useCallback(async (id: string) => {
    if (using.current) return;
    using.current = true;
    try {
      await act(sess, { act: "skill", card: id });
    } finally {
      using.current = false;
    }
  }, [sess]);
  return (
    <div className={s.skillStack}>
      <div className={s.skillRow}>
        {slots.map((a) => {
          const usable = a.enabled && !auto && !sess.readOnly && !sheet.open;
          const marks = skillMarks(me, a.id);
          return (
            <div
              key={a.id}
              {...{ [PICK_ATTR]: a.id }}
              className={s.skillSlot}
              title={a.tip}
            >
              <SkillFace
                id={a.id}
                enabled={a.enabled}
                reason={a.reason}
                text={a.text}
                on={picked === a.id}
                usable={usable}
                isUsing={isUsing}
                fire={fire}
                onPick={setPicked}
                peek={peek}
                unpeek={unpeek}
              />
              {marks.length > 0 && (
                <div className={s.skillMarks}>
                  {marks.map((x) => x.mk
                    ? <MarkerChip key={x.key} def={x.mk.def} n={x.mk.n} name={x.mk.name} className={s.skillMark} title={x.title} />
                    : <span key={x.key} className={s.skillMark} title={x.title}>{x.label}</span>)}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
});

/**
 * One card's place in the hand's circular-sector fan: a tilt around a pivot
 * below the hand, a gentle vertical arc (outer cards lower, centre highest),
 * and a spread that tightens as the hand grows so 1-10 cards all fit the
 * centre column. `spread` is the budget for the gaps between card centres --
 * the caller shrinks it to the dock's measured width minus whatever the skill
 * stack leaves free. Returns the CSS custom properties `.fanCard` reads.
 */
export function fanArc(n: number, k: number, spread = 660): Record<string, string> {
  const step = n > 1 ? Math.min(8, 52 / (n - 1)) : 0; // degrees per card, total ≤ 52°
  const a = (k - (n - 1) / 2) * step;
  const aMax = ((n - 1) / 2) * step;
  // The arc drop: R(1 - cos a) against a 420px pivot radius, normalised so the
  // outer cards sit on the baseline and the centre one rides highest.
  const drop = (deg: number) => 420 * (1 - Math.cos((deg * Math.PI) / 180));
  const rise = drop(aMax) - drop(a);
  const slot = n > 1 ? Math.min(112, spread / (n - 1)) : 0; // px between card centres
  return {
    "--fan-a": `${a.toFixed(2)}deg`,
    "--fan-y": `${(-rise).toFixed(1)}px`,
    "--fan-slot": `${slot.toFixed(1)}px`,
  };
}

/** How high the centre card rides above the outer ones -- the retracted peek
 *  measures from there, so the fan shows 30px of its tallest point. */
export function fanRise(n: number, spread = 660): string {
  return `${Math.abs(parseFloat(fanArc(n, (n - 1) / 2, spread)["--fan-y"]))}px`;
}

/**
 * One hand card in the fan: its own memo boundary, so a pick flip, the dock
 * raising or a neighbour's glow leaves the other faces (and their `<img>`s)
 * alone. Handlers are ref-indirected to keep that memo honest.
 */
const HandFace = memo(function HandFace({ id, k, on, playable, title, onPick, onPeek, onUnpeek }: {
  id: string;
  k: number;
  on: boolean;
  playable: boolean;
  title: string;
  onPick: (id: string, k: number) => void;
  onPeek: (k: number, id: string) => void;
  onUnpeek: () => void;
}) {
  const latest = useLatestRef({ id, k, onPick, onPeek, onUnpeek });
  const onClick = useCallback(() => {
    const v = latest.current;
    v.onPick(v.id, v.k);
  }, [latest]);
  const onEnter = useCallback(() => {
    const v = latest.current;
    v.onPeek(v.k, v.id);
  }, [latest]);
  return (
    <CardFace
      id={id}
      size="mini"
      title={title}
      on={on}
      playable={playable}
      onClick={onClick}
      onMouseEnter={onEnter}
      onMouseLeave={onUnpeek}
      onFocus={onEnter}
      onBlur={onUnpeek}
    />
  );
});

/**
 * The match hand, docked at the bottom of the middle column like Master Duel's:
 * a fanned row of full card faces, retracted so only the top strip of each card
 * peeks above the bottom edge. Hovering the dock (or focusing a card) raises
 * the hand; leaving retracts it after a short delay. Hovering one card lifts it
 * clear of its neighbours and floats the full text. The slim bar under the fan
 * (hand count, hint, draw pile, 托管) stays visible either way.
 *
 * A prompt sheet owns the bottom edge while it is up: the fan stays retracted
 * behind it (no hover-raise over the sheet), and the hand is inspect-only --
 * looking at cards is fine, play / discard are not. Once the sheet retracts the
 * hand raises again for looking; once the question is answered it is normal.
 */
export const Hand = memo(function Hand({ m, sess, busy, pulse }: { m: Model; sess: GameSession; busy: boolean; pulse?: { uid: number; id: number; ms: number } | null }) {
  // One hover target for both the hand fan and the skill stack: the dock's own
  // floating preview and the standing card panel read this.
  const [hover, setHover] = useState<{ id: string; note: string; text?: string } | null>(null);
  const [peek, setPeek] = useState(false);
  const auto = useAutoplay(sess); // 托管: play / discard are locked (inspect stays)
  const sheet = usePromptSheet();
  const stand = useStandingMode();
  // Raise on hover / focus; retract only after a short delay, so moving between
  // cards (or to the bar and back) does not drop the hand out from under you.
  // A raised sheet owns the band above the bar -- the fan stays down behind it.
  const dock = useDockRaise({ blocked: sheet.raised });
  const S = m.S;
  const limit = handLimit(m.me);
  const canPlay = m.myTurn && S.step === 2 && !S.busy && !m.asking && !busy && !auto;
  // Hovering a card lifts it and feeds the standing card panel. Stable: only
  // `setHover` / `stickCard`, so the memoized skill faces are not re-rendered
  // by a fresh closure each time Hand repaints for its own hover/peek state.
  const peekCard = useCallback((id: string, note: string, text?: string) => {
    setHover({ id, note, text });
    stickCard(id, note);
  }, []);
  const unpeek = useCallback(() => setHover(null), []);
  // Playable right now -- the play action's own gate. Glows blue on the face;
  // everything else stays an ordinary card (no dimming). While the overflow
  // blocks the turn end the action is discard, not play, so nothing glows; an
  // allowed overflow (「可超过上限」) keeps both. Absent `playable` (solo
  // before merge / failed online extras) keeps the card eligible.
  const cardPlayable = (k: number) =>
    canPlay && !sess.readOnly && !sheet.open && !m.overHand && m.v.playable?.[k] !== false;
  // First click selects (highlighted border); clicking the selected card (or
  // Enter) plays it directly; a card the play gate refuses while the hand is
  // over the limit instead opens the detail popup, whose button discards
  // (discarding needs that confirmation). Clicking
  // anywhere else drops the pick again -- it is a lens, not a mode.
  const [picked, setPicked] = useState<string | null>(null);
  const unpick = useCallback(() => setPicked(null), []);
  usePickDeselect(picked, unpick);
  // A touch pick has no hover to keep the card out for its confirming tap.
  const handRaised = !sheet.raised && (dock.raised || picked !== null);
  // Fresh handlers behind stable identities, so `memo(HandFace)` holds across
  // Hand's own re-renders (dock raise, skill hover, the 500ms parent tick).
  const handPick = useRef<(id: string, k: number) => void>(() => undefined);
  const onPick = useCallback((id: string, k: number) => handPick.current(id, k), []);
  const handPeek = useRef<(k: number, id: string) => void>(() => undefined);
  const onPeek = useCallback((k: number, id: string) => handPeek.current(k, id), []);
  handPeek.current = (k: number, id: string) => peekCard(id, fmtMsg(m.v.handNotes[k], namesOf(S)));
  handPick.current = (id: string, k: number) => {
    const key = `${id}:${k}`;
    if (picked !== key) {
      dock.raise();
      return void setPicked(key);
    }
    setPicked(null);
    setHover(null);
    if (sess.readOnly || sheet.open || auto) return void showCard(id, [], fmtMsg(m.v.handNotes[k], namesOf(S)));
    // Play first: a 「可超过上限」 hand is `overAny` but not `overHand`, so the
    // cards stay playable and the second click must play them, not offer only
    // the discard. A blocking overflow falls through to the popup (play is
    // refused there), and so does an unplayable card while over either form.
    if (cardPlayable(k)) return void act(sess, { act: "play", card: id });
    if (m.overAny) {
      const note = fmtMsg(m.v.handNotes[k], namesOf(m.S));
      return void showCard(id, [{ label: tr("board.discardThis"), enabled: true, kind: "white", run: () => act(sess, { act: "discard", card: id }) }], note);
    }
    return void showCard(id, [], fmtMsg(m.v.handNotes[k], namesOf(S)));
  };
  const pickedK = picked ? Number(picked.split(":").pop()) : -1;
  const pickedId = pickedK >= 0 ? m.v.hand[pickedK] : undefined;
  const handHint = pickedId
    ? cardPlayable(pickedK)
      ? tr("board.handPlay", { card: cardTitle(pickedId) })
      : !sess.readOnly && !sheet.open && !auto && m.overAny
        ? tr("board.handDiscard", { card: cardTitle(pickedId) })
        : tr("board.handInspect", { card: cardTitle(pickedId) })
    : tr("board.handHint");
  const hc = hover ? D.card(hover.id) : undefined;
  const deck = byTitle(m.v.draw ?? []);
  const deckKeys = cardKeys(deck);
  // Identity keys for the fan: position would change on every play / discard,
  // remounting each survivor's face and reloading its art. `k` still drives
  // the arc and the pick id, so the face receives it as a prop.
  const handKeys = cardKeys(m.v.hand);
  // Left skill stack: the fan stays centred on the column regardless; its
  // spread reserves the stack's width on *both* sides, so a wide hand tightens
  // symmetrically and never runs under the stack. The budget is the dock's own
  // width -- the centre column at the stage size actually on screen -- not the
  // narrowest compact canvas: a phone wider than that floor would otherwise
  // clump its hand in the middle of an empty bottom bar (FieldSheet's row
  // spread follows the same measured width).
  const compact = useCompactValue();
  const skillN = skillSlots(m).length;
  const skillStep = skillN > 1 ? Math.min(SKILL_STEP, (240 - SKILL_CARD_W) / (skillN - 1)) : SKILL_STEP;
  const skillW = skillN ? SKILL_CARD_W + (skillN - 1) * skillStep + SKILL_FAN_GAP : 0;
  const dockRef = useRef<HTMLDivElement>(null);
  // First paint falls back to the layout constants (desktop's column, or the
  // compact floor) so the fan never starts wider than the narrowest case.
  const [midW, setMidW] = useState(compact ? COMPACT_MID : BOARD_MID);
  useEffect(() => {
    const el = dockRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => setMidW(designBox(el).width));
    ro.observe(el);
    setMidW(designBox(el).width);
    return () => ro.disconnect();
  }, []);
  // The face-down stack holds the same right-hand space as the skill stack does
  // on the left, so the fan's budget counts it out on both sides too -- with
  // the same cards the stack actually draws (`downCardsOf`).
  const downN = downCardsOf(S, m.playerId).length;
  const downW = downStackWidth(downN);
  const fanSpread = Math.min(660, Math.max(0, midW - 2 * (skillW + downW) - 120));
  // The preview is `pointer-events: none` (it sits above the hand, not under
  // the cursor), so a long card text is scrolled from the hovered card:
  // the wheel over the dock (fan or skill stack), or PgUp/PgDn/↑/↓ while a
  // card is hovered.
  const textRef = useRef<HTMLDivElement>(null);
  useResetScroll(textRef, hover?.id);
  const scrollableText = () => {
    const el = textRef.current;
    return el && el.scrollHeight > el.clientHeight ? el : null;
  };
  useEventListener(dockRef, "wheel", (e) => {
    const el = scrollableText();
    if (!el) return;
    e.preventDefault();
    const ev = e as WheelEvent;
    el.scrollTop += ev.deltaMode === 1 ? ev.deltaY * 21 : ev.deltaMode === 2 ? ev.deltaY * el.clientHeight : ev.deltaY;
  }, { passive: false });
  const line = 21; // `.pText` line-height: 13px × 1.6
  const scrollText = (deltaOf: (el: HTMLElement) => number) => (e: KeyboardEvent) => {
    const el = scrollableText();
    if (!el) return;
    e.preventDefault();
    el.scrollTop += deltaOf(el);
  };
  useHotkeys([
    { key: "ArrowDown", run: scrollText(() => line) },
    { key: "ArrowUp", run: scrollText(() => -line) },
    { key: "PageDown", run: scrollText((el) => Math.max(line, el.clientHeight - line)) },
    { key: "PageUp", run: scrollText((el) => -Math.max(line, el.clientHeight - line)) },
  ]);
  return (
    <>
      <div
        // A retracted prompt sheet's title strip sits on the bottom edge: lift the
        // whole hand above it so the cards stay easy to reach.
        // `data-down` marks parked face-down cards at the bar's right end, where
        // the thinking pill floats: it moves up clear of them (`.thinkingSlot`).
        className={s.dock}
        data-state={handRaised ? "raised" : "retracted"}
        data-sheet={sheet.open && !sheet.raised ? "down" : "up"}
        data-down={downN ? "" : undefined}
        style={{ ["--skill-step" as string]: `${skillStep}px` }}
        ref={dockRef}
        {...dock.hover}
      >
        {/* Fan + skill stack share one box above the bar, so the skill cards
            sit at the same height as the hand's when the dock raises. */}
        <div className={s.cards}>
          <div className={s.fan} style={{ ["--fan-rise" as string]: fanRise(m.v.hand.length, fanSpread) }}>
            {m.v.hand.map((id, k) => (
              // Playable cards glow blue (`cardPlayable`); the rest keep a
              // plain face. Inspect / pick still work either way.
              <div
                key={handKeys[k]}
                {...{ [PICK_ATTR]: `${id}:${k}` }}
                className={s.fanCard}
                style={fanArc(m.v.hand.length, k, fanSpread) as CSSProperties}
              >
                <HandFace
                  id={id}
                  k={k}
                  title={cardTitle(id)}
                  on={picked === `${id}:${k}`}
                  playable={cardPlayable(k)}
                  onPick={onPick}
                  onPeek={onPeek}
                  onUnpeek={unpeek}
                />
              </div>
            ))}
          </div>
          {/* Pressable skills as a dense stack on the left of the fan. */}
          <SkillStack m={m} sess={sess} peek={peekCard} unpeek={unpeek} />
          {/* Cards a skill has parked face down, as the matching stack on the
              right: they are still hand cards, so they stay with the hand. */}
          <FaceDownStack m={m} pulse={pulse} />
        </div>
        <div className={s.bar}>
          <button
            type="button"
            className={s.handToggle}
            aria-expanded={handRaised}
            // Keep the dock's focus-raise from immediately undoing this click.
            onFocus={(e) => e.stopPropagation()}
            onClick={() => {
              if (handRaised) {
                setPicked(null);
                dock.retract();
              } else {
                dock.raise();
              }
            }}
          >{tr("board.hand", { n: m.v.hand.length, max: limit ?? "∞" })}</button>
          <span className={cx(s.handHint, pickedId && s.handHintReady)} aria-live="polite">{handHint}</span>
          {/* Your draw pile, at the head of the hand it feeds (it used to sit in
              the board centre). Hover (or touch-hold) lists what is left; only a
              short tap opens the cards -- releasing a hold is not a tap.
              Beside it, on the compact canvas only: the 托管 toggle, which the
              TopBar title has no room for there (`skin="host"` wears this
              bar's chip chrome). */}
          <div className={s.handTools}>
            <button type="button" className={s.deck} title={tr("board.drawPile")} onFocus={() => setPeek(true)} onBlur={() => setPeek(false)} onClick={() => { setPeek(false); showDeck(m); }} {...holdPeek(() => setPeek(true), () => setPeek(false))}>
              <img src={sceneImg("card_back")} alt="" /><b>{m.me.draw}</b>
            </button>
            {compact && <AutoToggle sess={sess} skin="host" className={s.autoChip} />}
            <div className={s.thinkingSlot}><ThinkingPill sess={sess} /></div>
          </div>
        </div>
        {/* Hovering or focusing a card reveals the full card above the raised
            hand -- unless the match screen's standing panel is showing it. */}
        <div className={cx(s.preview, hover && !stand && s.previewOn)}>
          {hover && !stand && (
            <>
              <div className={s.pArt} style={{ borderColor: hc ? bandColor(hc.group) : "#ED4E76" }}><img src={cardArtUrl(hover.id)} alt="" /></div>
              <div className={s.pTitle}>{cardTitle(hover.id)}</div>
              {!!hc?.tags.length && <div className={s.pTags}>{hc.tags.map((t) => <TagChip key={t} tag={t} />)}</div>}
              <div className={s.pText} ref={textRef}><SkillBody blocks={hover.text ? undefined : hc?.body} text={hover.text ?? hc?.text ?? ""} /></div>
              {hover.note && <div className={s.pNote}>{hover.note}</div>}
            </>
          )}
        </div>
      </div>
      {/* The draw pile, alphabetical -- never in the order it will be drawn. */}
      <div className={cx(s.peek, peek && s.peekOn)}>
        <div className={s.peekHead}>{tr("board.drawPile")}<b>×{m.me.draw}</b></div>
        {deck.length
          ? deck.map((id, k) => <div key={deckKeys[k]} className={s.peekRow}><img src={cardArtUrl(id)} alt="" /><span>{cardTitle(id)}</span></div>)
          : <div className={s.peekEmpty}>{tr("board.drawPileEmpty")}</div>}
      </div>
    </>
  );
});
