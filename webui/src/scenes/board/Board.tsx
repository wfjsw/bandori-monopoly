// The match board (BoardDemoController). Left: players. Center: the ring
// with the cards-in-play row over its top edge, and the collapsed hand
// underneath. Controls sit below the players; the right is a full match log.

import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { navigate } from "../../app/router";
import { useCompactValue, useStageFill } from "../../app/Stage";
import { designBox } from "../../app/stageScale";
import { RightTabs } from "./RightTabs";
import { namesOf } from "../../core/names";
import { t as tr } from "../../i18n/t";
import { cx } from "../../core/cx";
import { useAutoplay, useTick, useWakeLock } from "../../core/hooks";
import { useSecondBoundary } from "../../hooks/timers";
import { endSession, type GameSession } from "../../game/session";
import { autoBids } from "../../game/autoBid";
import { ackDue, setPresenting } from "../../game/presentation";
import { isAuto } from "../../game/autopilot";
import { isModalOpen } from "../../ui/Modal";
import { sfx } from "../../core/audio";
import { AutoBanner } from "../../ui/AutoToggle";
import { CardFace } from "../../ui/Card";
import { TopBar, TitleToggles } from "../../ui/TopBar";
import { useBoardSession, type Animator } from "./anim";
import { act, modeName, model, type Model } from "./model";
import { Log, Players } from "./Players";
import { openDeed, showLeave } from "./Popups";
import { openPrompt, waitingOn } from "./Prompt";
import { showResults } from "./Results";
import { Ring } from "./Ring";
import { PayFlight } from "./PayFlight";
import { Inspection } from "./Inspection";
import { Hand, SettleVote, Side } from "./Side";
import { shouldFinishTurn, movementControl } from "./turnFlow";
import { FieldSheet } from "./FieldSheet";
import { CardStand } from "./CardStand";
import { useStandingPreviewOn } from "../../ui/CardPreview";
import type { RollControl } from "./Ring";
import { freshHold, turnClock } from "./turnClock";
import s from "./Board.module.css";

/**
 * The match driver: opens the prompt / landing-deed popups and the results
 * once the animation queue has caught up, and auto-ends a settled turn. Runs
 * after every render on purpose -- `view`, `anim.presenting` and the modal stack
 * arrive from three different channels and either may land first. While 托管
 * is on the prompt modal is not opened at all (it would block the board) and
 * the landing deed is left alone -- the autopilot answers both. The exception
 * is an auction left to the player (`autoBid` off): the autopilot keeps its
 * hands off it, so its sheet still opens and the seat waits for the player.
 */
function useMatchDriver(opts: {
  sess: GameSession;
  m: Model | null;
  anim: Animator;
  auto: boolean;
  exit: () => void;
}): void {
  const { sess, m, anim, auto, exit } = opts;
  const promptFor = useRef(0);
  const autoEnd = useRef(-1);
  const resultsShown = useRef(false);
  // Once per state version, when the Animator queue has drained: tell the
  // server the acting seat has caught up so its clock can start (or resume).
  // Replay / solo have no server clock hold. Debounced by the presenting flag
  // itself -- we only fire on the false edge plus a fresh seq.
  //
  // `anim.presenting` is the single "still presenting" predicate: it covers
  // the running queue *and* a walk still being published between engine
  // segments. Acking mid-walk would release the hold in the gap and the
  // server would spend clock while the token is still moving (the 10s engine
  // cap still bounds a stalled tab).
  const presenting = anim.presenting;
  // Publish it for surfaces outside the board (the prompt sheet's timer);
  // cleared on unmount so a stale flag never freezes the next match.
  useEffect(() => {
    setPresenting(presenting);
  }, [presenting]);
  useEffect(() => () => setPresenting(false), []);
  const ackedSeq = useRef(-1);
  const ackRetry = useRef(0);
  // A failed ack must not swallow the retry: bump this so the effect below
  // runs again once the backoff elapsed.
  const [ackTry, retryAck] = useState(0);
  // Read as its own value: `sess` is a stable object with `spectator` mutated
  // in place, so without the dep a seat taken over a paused frame would never
  // ack it.
  const spectator = "spectator" in sess && !!sess.spectator;
  // Ack exactly on the false edge of `presenting`, once per seq: a spectator
  // is not in the hold's member list, and only a frame that actually holds the
  // clock needs one (every other seq change -- the release frame included,
  // since releasing bumps `seq` -- would make every session post a no-op).
  const due = ackDue({
    online: sess.kind === "online", spectator, presenting,
    viewCurrent: m?.v === sess.view,
    clockPaused: !!m?.S.clockPaused, seq: m?.S.seq ?? -1, acked: ackedSeq.current,
  });
  useEffect(() => {
    // The session may have advanced after this render but before its effect.
    if (!due || !m || m.v !== sess.view) return;
    const seq = m.S.seq;
    ackedSeq.current = seq;
    clearTimeout(ackRetry.current);
    void sess.animDone(seq).then((ok) => {
      // A dropped POST is retried while this frame is still the held one; a
      // newer seq releases the hold anyway, so a late retry is harmless.
      if (ok || ackedSeq.current !== seq) return;
      ackedSeq.current = -1;
      ackRetry.current = window.setTimeout(() => retryAck((n) => n + 1), ACK_RETRY_MS);
    });
  }, [due, ackTry, m, sess]);
  useEffect(() => () => clearTimeout(ackRetry.current), []);
  useEffect(() => {
    if (!m) return;
    const S = m.S;
    // An extra turn may keep the same round and player. Re-arm when the
    // engine leaves settlement, before waiting for its animation to finish.
    if (S.step !== 4) {
      autoEnd.current = -1;
    }
    if (anim.presenting) return;
    // 托管 answers by itself, except an auction left to the player (`autoBid`
    // off): that sheet still opens and the autopilot keeps to the other
    // surfaces. A read-only replay never opens it.
    const mine = !auto || (isAuto(sess.autoMode) && !autoBids());
    if (mine && waitingOn(S.prompt, m.playerId) && promptFor.current !== S.prompt.id && !isModalOpen("prompt")) {
      promptFor.current = S.prompt.id;
      sfx("prompt");
      openPrompt(sess, S.prompt);
    }
    // Buy / build are the settle Prompt (`ask.buy` / `ask.build`) only; the
    // deed popup stays tile-click inspection (mortgage / redeem). No auto-open.
    const key = S.round * 100 + S.turn;
    if (autoEnd.current !== key && shouldFinishTurn(m, {
      auto, presenting: anim.presenting, readOnly: sess.readOnly,
      connected: sess.connected, modalOpen: isModalOpen(),
    })) {
      autoEnd.current = key;
      void act(sess, { act: "end" }).then((ok) => {
        if (!ok && autoEnd.current === key) autoEnd.current = -1;
      });
    }
    // A replay ends on its last frame with the transport still up (scrub
    // back, or exit); the results popup belongs to a live match only.
    if (S.phase === "ended" && !resultsShown.current && sess.kind !== "replay") {
      resultsShown.current = true;
      showResults(sess, m, exit);
    }
  });
}

/** The empty tile-pick list, so `useMemo` can hand out a stable `[]`. */
const NO_TILES: number[] = [];
/** The bar's empty right slot, stable so `memo(TopBar)` can skip a tick. */
const NO_RIGHT = <></>;
/** Retry spacing for a dropped anim-done ack (the engine's hold caps at 10s). */
const ACK_RETRY_MS = 1000;

export const Board = memo(function Board({ sess }: { sess: GameSession }) {
  const { view, at, anim } = useBoardSession(sess);
  // The turn clock repaints with Board's 500ms tick and is passed to the die;
  // the exact-second boundary keeps its printed value aligned with the server.
  useTick(500);
  const auto = useAutoplay(sess); // 托管 -- one shared input-lock
  // The match screen is the one scene that fills the window: no top / bottom
  // letterbox, so the columns stretch and the ring centres in the middle one.
  useStageFill();
  const compact = useCompactValue();
  // Screen stays on during a live match only -- not in a replay (which also
  // renders this Board) and not once the match has ended.
  useWakeLock(sess.kind !== "replay" && view?.state.phase !== "ended");
  // The standing card panel replaces the floating hover popups on this screen.
  useStandingPreviewOn();

  const exit = () => {
    if (sess.kind === "replay") navigate({ name: "replay" });
    else if (sess.kind === "solo") {
      endSession();
      navigate({ name: "menu" });
    } else if ("spectator" in sess && sess.spectator) {
      // A spectator has no seat to return to: leave the room outright. Going
      // via the room screen would pull them straight back into the match.
      endSession();
      navigate({ name: "lobby" });
    } else navigate({ name: "room", id: sess.id });
  };

  // Stable per snapshot, so the memoized panels below skip the 500 ms timer
  // and animation-only re-renders.
  const m = useMemo(() => (view ? model(view) : null), [view]);
  // The state already holds the next turn while the last one's events still
  // play; panels that show whose turn it is follow the animation instead.
  const shown = useMemo(() => (m && anim.turn != null && anim.turn !== m.S.turn ? { ...m, S: { ...m.S, turn: anim.turn } } : m), [m, anim.turn]);
  const clockHold = useRef(freshHold());
  useSecondBoundary(m?.v.clock ? m.v.clock.baseDeadlineMs : null);
  const clock = m ? turnClock({
    state: (shown ?? m).S,
    clock: m.v.clock,
    asking: m.asking,
    solo: sess.kind !== "online",
    elapsed: (performance.now() - at) / 1000,
    held: anim.presenting,
    frozen: sess.view?.state ?? null,
    hold: clockHold.current,
  }) : null;
  useMatchDriver({ sess, m, anim, auto, exit });
  // A stable tile-click, so the memoized ring tiles are not re-rendered by a
  // fresh closure each time; it reads the latest handler below.
  const tileClick = useRef<(i: number) => void>(() => undefined);
  const onTile = useCallback((i: number) => tileClick.current(i), []);
  // Tile-pick clicks answer a `tile` prompt; while 托管 is on they must not
  // (the deed-inspect click stays -- that is read-only). Memoized so the
  // board's 500ms tick hands Ring the same array.
  const tilePick = useMemo(() => {
    if (!m) return NO_TILES;
    const S = m.S;
    if (auto || anim.presenting || !waitingOn(S.prompt, m.playerId) || S.prompt.kind !== "tile") return NO_TILES;
    return S.prompt.items.map(Number);
  }, [m, auto, anim.presenting]);
  // A stable roll control, so `memo(Center)` skips the 500ms tick and the
  // animation-only re-renders. Everything it shows is derived inside; the
  // click reads the latest `control` through `rollClick` below.
  const rollClick = useRef<() => void>(() => undefined);
  const onRoll = useCallback(() => rollClick.current(), []);
  const roll: RollControl | null = useMemo(() => {
    if (!m || sess.readOnly) return null;
    const S = m.S;
    const control = movementControl(m, { auto, presenting: anim.presenting, readOnly: sess.readOnly, connected: sess.connected });
    const advance = control === "end";
    const names = namesOf(S);
    const cur = S.players[S.turn];
    // Why the button is (or is not) live, shown under it.
    let hint: string;
    if (S.phase !== "play") hint = "";
    else if (m.out) hint = m.playerId < 0 ? tr("board.watching") : m.me.bankrupt ? tr("board.spectating") : tr("board.youLeft");
    else if (S.turn < 0) hint = m.asking ? tr("board.redrawAsk") : tr("board.startingSoon");
    else if (S.busy || anim.presenting) hint = tr("board.settling");
    else if (S.roller === m.playerId && !m.myTurn && S.step === 2) hint = tr("board.rolledFor", { who: names.playerId(S.turn) });
    else if (m.myTurn && S.step === 2 && S.skipMove) hint = tr("board.stayHint");
    else if (advance) hint = tr("board.moved");
    else if (m.myTurn && S.step === 2 && S.roller !== m.playerId && S.roller >= 0) hint = tr("board.waitRoller", { who: names.playerId(S.roller) });
    else if (m.myTurn) hint = S.step === 2 ? tr("board.clickRoll") : S.step >= 3 ? tr("board.moved") : tr("board.turnStart");
    else hint = tr("board.waiting", { who: names.playerId(S.turn), bot: cur?.bot ? tr("board.botSuffix") : "" });
    return {
      enabled: control !== null,
      rolling: anim.rolling,
      dice: anim.dice,
      round: S.round,
      caption: advance ? tr(S.skipMove ? "board.skipMovement" : "board.continueTurn") : tr("board.dice"),
      hint,
      onClick: onRoll,
    };
  }, [m, auto, anim.presenting, anim.rolling, anim.dice, sess.readOnly, sess.connected, onRoll]);

  // The FX layer's size, and the log node the right column draws. Both are
  // hooks, so they sit above the `!m` return: a session that mounts before its
  // first frame renders once with `m === null`, and a hook added below the
  // return would fire on the next render ("more hooks than during the previous
  // render") and blank the board.
  const fxRef = useRef<HTMLDivElement>(null);
  const [fxH, setFxH] = useState(FX_REF_H);
  useLayoutEffect(() => {
    const el = fxRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setFxH(designBox(el).height || FX_REF_H));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  // One log element, reused across the board's own ticks: `memo(Log)` (and
  // `memo(RightTabs)`) then actually skip, instead of re-rendering on a fresh
  // element identity every 500ms.
  const settle = useMemo(() => (m ? <SettleVote m={m} sess={sess} /> : null), [m, sess]);
  // Ctrl-F opens the log's own find. The listener is on the bubble phase so an
  // open console (capture, stops immediate propagation) outranks it.
  const [findRequest, setFindRequest] = useState(0);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.key.toLowerCase() !== "f") return;
      e.preventDefault();
      setFindRequest((n) => n + 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const logNode = useMemo(
    () => (m ? <Log lines={anim.log} colorOf={m.colorOf} titled={false} findRequest={findRequest}>{settle}</Log> : null),
    [anim.log, m, settle, findRequest],
  );
  // The title bar's props, memoized so its own `memo` can skip a board tick.
  const titleRight = useMemo(() => <TitleToggles sess={sess} auto={!compact} />, [sess, compact]);
  // A stable back handler (the `onBack` prop); it reads the latest `leave`.
  const leaveRef = useRef<() => void>(() => undefined);
  const onBack = useCallback(() => leaveRef.current(), []);

  if (!m) return null;
  const S = m.S;
  tileClick.current = (i: number) => {
    const k = tilePick.indexOf(i);
    if (k >= 0) return void act(sess, { act: "answer", prompt: S.prompt.id, value: k });
    openDeed(sess, i);
  };
  const leave = () => (sess.kind === "replay" || S.phase === "ended" || m.out ? exit() : showLeave(sess, exit));
  leaveRef.current = leave;
  // The die lives in the board's roll zone (Ring); replays hide it entirely.
  const control = movementControl(m, { auto, presenting: anim.presenting, readOnly: sess.readOnly, connected: sess.connected });
  rollClick.current = () => {
    if (control) void act(sess, { act: control });
  };
  // A click on blank board skips one presented event (Master Duel's tap to
  // advance). Interactive surfaces keep their own click; the map's own
  // click-capture already swallows the click that ends a pan.
  const skipBlank = (e: ReactMouseEvent) => {
    const t = e.target as Element | null;
    if (t?.closest?.("button, a, input, textarea, select, label, [role='button'], [data-pick]")) return;
    anim.skipOne();
  };
  const nLinks = anim.chain?.links.length ?? 0;
  // A flash has no links to count: it takes the chain's two-link size, so the
  // activation face and a just-opened chain show the card at one scale. On a
  // phone the flash face doubles; the chain keeps its own compact sizing.
  const CHAIN_CARD_W = 150;
  const cardW0 = nLinks <= 2 ? CHAIN_CARD_W : nLinks <= 4 ? 125 : nLinks <= 6 ? 105 : nLinks <= 8 ? 90 : 78;
  // The chain is sized as a fraction of the FX layer (the centre column), so it
  // fills the same share of it on a desktop and on a phone's shorter compact canvas.
  const chainK = fxH / FX_REF_H;
  const cardW = Math.round(cardW0 * chainK);
  const flashW = Math.round(CHAIN_CARD_W * chainK) * (compact ? 2 : 1);
  return (
    <>
      <TopBar
        compact
        help={false}
        section={tr("board.mode", { mode: modeName(S.mode), n: S.players.length })}
        title=""
        onBack={onBack}
        titleRight={titleRight}
        right={NO_RIGHT}
      />
      <AutoBanner sess={sess} />
      <div className={s.body} onClick={skipBlank}>
        <div className={s.left}>
          <Players m={shown ?? m} />
          <Side sess={sess} />
        </div>
        <div className={s.middle}>
          {/* The cards in play, as a top-docked card row over this column's
              upper edge (under the FX layer). The board's roll-zone die takes
              the roll action from the old side-column button. */}
          <FieldSheet m={m} pulse={anim.pulse} sess={sess} />
          {/* The viewer's own open deck look, over the upper edge. */}
          <Inspection m={m} />
          <div className={s.mapSlot}>
            <Ring
              m={shown ?? m}
              animPos={anim.pos}
              animRoute={anim.route}
              hop={anim.hop}
              pickable={tilePick}
              walk={tilePick.length > 0 && S.prompt.walk}
              onTile={onTile}
              roll={roll}
              clock={clock}
            />
          </div>
          <Hand m={m} sess={sess} busy={anim.presenting} pulse={anim.pulse} />
          {/* Match-screen FX layer: the stage banner (new-turn announcement),
              the action banner and the card activation flash are detached from
              the map -- sized and placed by this column, never clipped or
              scaled by the ring's window or zoom. */}
          <div className={s.fx} ref={fxRef} style={{ ["--k" as string]: chainK }}>
            <PayFlight pay={anim.pay} nameOf={m.nameOf} />
            {anim.banner && (
              <div key={anim.banner.id} className={s.banner}>
                <b>{anim.banner.title}</b>
                {anim.banner.body && <span>{anim.banner.body}</span>}
              </div>
            )}
            {anim.turnAnnouncement && (
              <div key={anim.turnAnnouncement.id} className={s.phaseFlash}>
                <i className={s.link} /><i className={s.link} /><i className={s.link} /><i className={s.link} />
                <span>{anim.turnAnnouncement.label}</span>
              </div>
            )}
            {anim.chain?.shown && (
              <div className={cx(s.chain, anim.chain.resolving && s.chainResolving)} style={{ width: cardW * 3.2 }}>
                {anim.chain.links
                  .filter((l) => !anim.chain!.done.includes(l.seq) || l.seq === anim.chain!.active)
                  .map((l, i) => {
                  const ch = anim.chain!;
                  const done = ch.done.includes(l.seq);
                  return (
                    <div
                      key={l.seq}
                      className={cx(
                        s.chainLink,
                        l.owner >= 0 && l.owner === m.playerId ? s.chainMine : s.chainTheirs,
                        !ch.resolving && l.seq === ch.links.length && s.chainIn,
                        ch.active === l.seq && !done && s.chainActive,
                        done && s.chainDone,
                      )}
                      style={{ ["--owner" as string]: l.owner >= 0 ? m.colorOf(l.owner) : "var(--pink)", marginTop: i > 0 ? -cardW * 0.55 : 0 }}
                    >
                      <CardFace id={l.card} size="big" width={cardW} className={s.chainFace} />
                      <span className={s.chainNo}>{l.seq}</span>
                    </div>
                  );
                })}
              </div>
            )}
            {anim.chainTitle && (
              <div key={anim.chainTitle.id} className={s.chainTitle}>
                {[...anim.chainTitle.text].map((ch, k) => (
                  <span key={k} style={{ animationDelay: `${k * 70}ms` }}>{ch}</span>
                ))}
              </div>
            )}
            {anim.flash && (
              <div key={anim.flash.id} className={cx(s.flash, anim.flash.out && s.flashOut)}>
                <div
                  className={s.flashFace}
                  style={{
                    ["--owner" as string]: anim.flash.owner >= 0 ? m.colorOf(anim.flash.owner) : "var(--pink)",
                    ["--hit-ms" as string]: `${anim.flash.hitMs}ms`,
                    ["--card-w" as string]: `${flashW}px`,
                  }}
                >
                  <CardFace id={anim.flash.card} size="big" className={cx(s.flashCard, anim.flash.hit && s.flashHit)} />
                  {(anim.flash.caption || anim.flash.detail.length > 0) && (
                    <div className={s.flashCaption}>
                      {anim.flash.caption && <div>{anim.flash.caption}</div>}
                      {anim.flash.detail.map((d, k) => <div key={k} className={s.flashDetail}>{d}</div>)}
                    </div>
                  )}
                  {anim.flash.negated && <div className={s.flashNegated}><span>{tr("board.cardNegated")}</span></div>}
                </div>
              </div>
            )}
          </div>
        </div>
        <div className={s.right}>
          {/* Half the sidebar: the standing card detail (hover / click / flash).
              The log keeps the other half. */}
          {compact ? (
            <RightTabs
              flash={anim.flash?.card}
              log={logNode}
              findRequest={findRequest}
            />
          ) : (
            <>
              <div className={s.standSlot}>
                <CardStand flash={anim.flash?.card} />
              </div>
              <div className={s.logSlot}>
                <Log lines={anim.log} colorOf={m.colorOf} findRequest={findRequest}>{settle}</Log>
              </div>
            </>
          )}
        </div>
      </div>
    </>
  );
});

/** The FX layer height (design px) the chain's desktop sizes were drawn for: 900 stage - 110 top bar. */
const FX_REF_H = 790;
