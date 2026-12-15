// The 60-tile ring, tokens, and the center: cards in play, the event deck, banner.

import { useCardTileFocus, useHoverSeat, useSeatFocus } from "./hoverSeat";
import { charArt, sceneImg } from "../../core/assets";
import { cx } from "../../core/cx";
import { memo, useCallback, useEffect, useRef, useState } from "react";
import { useLayoutSize } from "../../hooks/measure";
import { useBoardViewport, type ViewportApi } from "./viewport";
import { D, cardTitle } from "../../core/data";
import { isLight, n0, plain, prefersDarkInk } from "../../core/format";
import type { TileData, TileQuote } from "../../core/types";
import type { Model } from "./model";
import { showEventPile } from "./Popups";
import s from "./Ring.module.css";
import { t as tr } from "../../i18n/t";
import { fmtMsg, type Msg } from "../../i18n/msg";
import { namesOf } from "../../core/names";
import { localRect } from "../../app/rotation";
import { holdPeek } from "../../hooks/hold";
import { clockText, type TurnClock } from "./turnClock";

/** The TTS board (mod 3506424344, object 53c41e / Lua `pathXY`): 60 tiles on a
 *  12 x 10 grid of cells, `boardIndex 0` = CiRCLE at the bottom right,
 *  counter-clockwise. Each side's middle steps inward one cell and runs back
 *  out -- that extra rung is what lets one side carry 15 tiles instead of 12 on
 *  the same box. The board fills its own rect (the slot held to 1..1.6,
 *  `viewport.ts` `boardRect`): cells stretch to `board / 12` by `board / 10`,
 *  so the ring uses the whole rectangle while the path -- and the pockets it
 *  encloses -- keep their grid shape. The window around it is the whole map
 *  slot, so the visible range is 100% of the slot even though the map is not. */
const COLS = 12;
const ROWS = 10;
const FOLD: readonly (readonly [number, number])[] = [
  [11, 9], [10, 9], [9, 9], [8, 9], [7, 9], [7, 8], [7, 7], [6, 7], [5, 7], [4, 7],
  [4, 8], [4, 9], [3, 9], [2, 9], [1, 9], [0, 9], [0, 8], [0, 7], [0, 6], [1, 6],
  [2, 6], [3, 6], [3, 5], [3, 4], [3, 3], [2, 3], [1, 3], [0, 3], [0, 2], [0, 1],
  [0, 0], [1, 0], [2, 0], [3, 0], [4, 0], [4, 1], [4, 2], [5, 2], [6, 2], [7, 2],
  [7, 1], [7, 0], [8, 0], [9, 0], [10, 0], [11, 0], [11, 1], [11, 2], [11, 3], [10, 3],
  [9, 3], [8, 3], [8, 4], [8, 5], [8, 6], [9, 6], [10, 6], [11, 6], [11, 7], [11, 8],
];

/** Grid cell of tile `i` as 0-based [col, row]. */
function cell(i: number): readonly [number, number] {
  return FOLD[i % FOLD.length];
}

/** Pixel centre of a 0-based column / row on a `w` x `h` board rect (the ring
 *  inside the window -- not the window itself). */
const cellX = (col: number, w: number) => (col + 0.5) * (w / COLS);
const cellY = (row: number, h: number) => (row + 0.5) * (h / ROWS);

export interface RingProps {
  m: Model;
  /** Token positions while animating (the animator's `pos`); null: the state. */
  animPos: number[] | null;
  /** The walk under way (the animator's `route`): the tiles still ahead. */
  animRoute: number[] | null;
  /** The hop animation under way, if any (the animator's `hop`). */
  hop: { playerId: number; id: number } | null;
  /** Tiles a "tile" prompt lets you pick by clicking. */
  pickable: number[];
  /** The pending tile prompt is walked to: light the path to the hovered tile. */
  walk?: boolean;
  onTile: (i: number) => void;
  /** The die in the board's roll zone (hidden in replays). */
  roll?: RollControl | null;
  /** The acting seat's clock, displayed beside the die. */
  clock?: TurnClock | null;
}

/** The roll-zone button: rolls, or skips movement / continues the turn. */
export interface RollControl {
  enabled: boolean;
  rolling: boolean;
  dice: number;
  /** The current round, shown above the die. */
  round: number;
  /** Caption under the die; "skip movement" / "continue" when the same button advances instead of rolling. */
  caption: string;
  hint: string;
  onClick: () => void;
}

/** What a hovered tile marker says, and where (the wrap's own pixel space).
 *  `key` is the source pill's id: the tip is dropped when that pill goes away. */
interface MarkTip { key: string; x: number; y: number; title: string; lines: string[] }

/** Wide (fullwidth / CJK) glyph? Shared by the name metrics and the [指定]
 *  short-label cut. */
function isWideCh(ch: string): boolean {
  const c = ch.codePointAt(0) ?? 0;
  return (
    (c >= 0x1100 && c <= 0x115f) || (c >= 0x2e80 && c <= 0xa4cf) ||
    (c >= 0xac00 && c <= 0xd7a3) || (c >= 0xf900 && c <= 0xfaff) ||
    (c >= 0xfe30 && c <= 0xfe6f) || (c >= 0xff00 && c <= 0xff60) ||
    (c >= 0xffe0 && c <= 0xffe6)
  );
}

/** Rough advance width in half-CJK units: fullwidth glyphs count 2, others 1.
 *  Used to pick a name size tier and to balance the two name lines -- Latin
 *  `DUB MUSIC EXPERIMENT` and CJK 「瑟罗希亚国际学校」 both need the small end
 *  even though `.length` differs. */
function textUnits(s: string): number {
  let n = 0;
  for (const ch of s) n += isWideCh(ch) ? 2 : 1;
  return n;
}

/** Trailing noun kept whole on line 2 (full match: 「…/大学」, 「…/女子学院」). */
const NAME_SUFFIX = /^(?:女子)?(?:学院|大学|中学|学园|高中|学校|公园|公司|咖啡厅|餐厅|车站|乐器店|事务所|面包房|拉面馆|精肉店|澡堂|画室|大厦|豪宅|住宅区|小巷|山丘|商店|中心|公寓)$/;

/** Advance width of `s` at `font` px. CJK ≈ 1em; Latin in this UI face runs
 *  about 0.64em (measured on 「EXPERIMENT」 / 「CHUCHU的公寓」) -- 0.55em
 *  under-estimates and the line then clips. */
function estWidth(s: string, font: number): number {
  let w = 0;
  for (const ch of s) {
    w += isWideCh(ch) ? font : ch === " " ? font * 0.3 : font * 0.64;
  }
  return w;
}

/** Compact on-tile label for a [指定] pill: the designating card's short name.
 *  Latin-led names keep the first word (dotted initials like 「R. I. O. T.」
 *  keep up to four pieces); CJK-led names keep the first 2–4 characters. The
 *  pill's CSS ellipsis is the backstop for a long Latin word. */
function shortMarkName(title: string): string {
  const t = plain(title).trim();
  if (!t) return "";
  const chars = [...t];
  if (isWideCh(chars[0]!)) return chars.slice(0, 6).join("");
  const words = t.split(/\s+/);
  // Dotted initials: every piece is one letter plus punctuation.
  if (words.length > 1 && words.every((w) => /^[A-Za-z0-9][.'’-]?$/.test(w))) {
    return words.slice(0, 4).join(" ");
  }
  // Latin-led, including a mixed tail (「Sumimi不会解散哦」 → 「Sumimi」).
  const word = words[0]!;
  return /^[A-Za-z0-9@#][A-Za-z0-9@#.'’+-]*/.exec(word)?.[0] ?? chars.slice(0, 4).join("");
}

/**
 * Split a tile name into at most two lines. CSS `text-wrap: balance` alone
 * breaks CJK per character (「庆鹏女/子大学」), so the split is chosen here:
 * never inside a Latin word, only when one line cannot fit, balanced by
 * {@link textUnits}, and biased toward a short trailing noun on line 2.
 */
function splitNameLines(name: string, font: number, avail: number): string[] {
  if (estWidth(name, font) <= avail) return [name];
  const chars = [...name];
  if (chars.length < 2) return [name];
  let best = -1;
  let bestScore = Infinity;
  for (let i = 1; i < chars.length; i++) {
    const prev = chars[i - 1]!;
    const next = chars[i]!;
    // Never split inside a Latin/number run.
    if (/[A-Za-z0-9]/.test(prev) && /[A-Za-z0-9]/.test(next)) continue;
    const a = chars.slice(0, i).join("").trim();
    const b = chars.slice(i).join("").trim();
    if (!a || !b) continue;
    const ua = textUnits(a);
    const ub = textUnits(b);
    let score = Math.abs(ua - ub);
    // Prefer a 2+ char trailing noun on line 2 (「…/大学」, 「…/女子学院」).
    if (NAME_SUFFIX.test(b) && ub >= 4) score -= 5;
    // Prefer a script boundary (「CHUCHU/的公寓」, 「Bandori/车站」).
    if (/[A-Za-z]/.test(prev) !== /[A-Za-z]/.test(next)) score -= 2;
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
  }
  if (best < 0) return [name];
  return [chars.slice(0, best).join("").trim(), chars.slice(best).join("").trim()];
}

/** Name size tier from the width metric (see {@link textUnits}). */
function nameTier(text: string): string {
  const u = textUnits(text);
  return u <= 8 ? s.nameL : u <= 14 ? s.nameM : u <= 20 ? s.nameS : s.nameXS;
}

/** Name-size multiplier for a tier class (mirrors `.nameL`..`.nameXS`). */
const NAME_TIERS: readonly (readonly [string, number])[] = [
  [s.nameL, 1.1],
  [s.nameM, 1],
  [s.nameS, 0.92],
  [s.nameXS, 0.8],
];

/**
 * Pick the largest name tier whose (up to two) lines fit `avail`. Starts from
 * the width-metric tier so short names stay big, then steps down if a line
 * like 「EXPERIMENT」 would clip. Corners / agents only get the size boost
 * when the name is short (「CiRCLE」); a long one (「Live House」) stays on the
 * shared scale so it can fit one line on the wide board.
 */
function fitName(name: string, u: number, avail: number, special: boolean): { tier: string; lines: string[]; boost: boolean } {
  const start = NAME_TIERS.findIndex(([cls]) => cls === nameTier(name));
  const boost = special && textUnits(name) <= 8;
  const kindK = boost ? 1.12 : 1;
  for (let i = Math.max(0, start); i < NAME_TIERS.length; i++) {
    const [cls, k] = NAME_TIERS[i]!;
    const font = u * k * kindK;
    const lines = splitNameLines(name, font, avail);
    const ok = lines.every((l) => estWidth(l, font) <= avail * 0.98);
    if (ok || i === NAME_TIERS.length - 1) return { tier: cls, lines, boost };
  }
  return { tier: s.nameXS, lines: [name], boost };
}

/** Caption text for a quote: `−` / `+` as a redundant flow cue, `min–max` for
 *  a RiNG dice range. Colour (`.flowMustPay` / …) is the primary channel.
 *  `n0` keeps the digits identical to the tooltip and the deed popup. */
function quoteCaption(q: TileQuote): string {
  const n = q.max != null ? `${n0(q.value)}–${n0(q.max)}` : n0(q.value);
  if (q.flow === "mustPay") return q.max != null ? n : `−${n}`;
  if (q.flow === "receive") return q.max != null ? n : `+${n}`;
  return n;
}

/** Tooltip line for a quote, spelled out in words (i18n). */
function quoteTip(q: TileQuote): string {
  const label = tr(`tileQuote.${q.kind}`);
  const n =
    q.max != null
      ? tr("tileQuote.range", { min: n0(q.value), max: n0(q.max) })
      : n0(q.value);
  return tr("tileQuote.line", { label, n });
}

/** A tile's face, drawn from the same data the deeds and engine use -- no board
 *  texture. The `#index` chip is the colour band (top), the name sits in the
 *  middle (≤ 2 pre-split lines), and the caption (the standing quote / dealer
 *  / draw / corner event) is centred on a common bottom baseline. The quote
 *  reads from the viewer's seat (`purchase::tile_quotes`): the viewing
 *  player's own tiles show the next stage's build cost on their turn and the
 *  income they generate otherwise; every other owned tile the rent it costs
 *  (`-`). CiRCLE carries its pass / stop notes in
 *  place of the caption. Sizes are fractions of the measured cell
 *  (`--cell-h` / `--cell-w` on `.ring`), so the scale holds from the narrow
 *  1366 cells up to the wide 2560 ones. */
const TileFace = memo(function TileFace({
  tile,
  quote,
  cellW,
  cellH,
}: {
  tile: TileData;
  quote?: TileQuote | null;
  cellW: number;
  cellH: number;
}) {
  const name = plain(tile.name);
  const corner = ["circle", "cafe", "edogawa", "ryuseido"].includes(tile.kind);
  const special = corner || tile.kind === "agent";
  // A live quote wins; otherwise the old static price / kind caption (corners,
  // dealer, and frames from an engine bundle that predates `tileQuotes`).
  const caption = quote
    ? quoteCaption(quote)
    : tile.price > 0
      ? String(tile.price)
      : tile.kind === "agent"
        ? tr("deed.dealer")
        : tile.kind === "edogawa"
          ? tr("deed.draw")
          : tile.kind === "cafe" || tile.kind === "ryuseido"
            ? tr("board.cornerEvent")
            : "";
  const u = Math.min(cellH * 0.18, cellW * 0.17);
  // Matches `.tileName` / `.tileBody` horizontal padding.
  const avail = cellW - u * 0.12 * 2 - u * 0.08 * 2 - 2;
  const { tier, lines, boost } = fitName(name, u, avail, special);
  const flowCls =
    quote?.flow === "mustPay"
      ? s.flowMustPay
      : quote?.flow === "receive"
        ? s.flowReceive
        : quote
          ? s.flowMayPay
          : undefined;
  return (
    <>
      <span
        className={s.tileNumber}
        style={{ background: tile.color, color: isLight(tile.color) ? "#17221e" : "#fff" }}
        aria-hidden="true"
      >#{tile.index}</span>
      <span className={s.tileBody} aria-hidden="true">
        <span className={cx(s.tileName, false && special && s.specialName, false && boost && s.nameBoost, tier)}>
          <span className={s.nameText}>
            {lines.map((l, i) => <span key={i} className={s.nameLine}>{l}</span>)}
          </span>
        </span>
        {tile.kind === "circle" ? (
          <span className={s.tileNote}>
            <span>{tr("board.circlePassing")}</span>
            <span>{tr("board.circleStopping")}</span>
          </span>
        ) : (
          <span
            className={cx(s.tileCaption, flowCls, caption.length > 5 && s.captionLong)}
          >
            {caption}
          </span>
        )}
      </span>
    </>
  );
});

/** One marker pill on a tile. The tip is mouseenter/mouseleave or touch-hold
 *  driven, but React never fires mouseleave on unmount -- a mark that leaves the tile
 *  mid-hover (spent, moved, or just pushed out of the slice shown) would leave
 *  the tip stuck on screen with nothing left to hover -- so the pill drops its
 *  own tip on the way out. */
const MarkPill = memo(function MarkPill({ tipKey, className, style, label, title, lines, showTip, hideTip, dropTip }: {
  tipKey: string;
  className?: string;
  style?: React.CSSProperties;
  label: string;
  title: string;
  lines: string[];
  showTip: (el: HTMLElement, key: string, title: string, lines: string[]) => void;
  hideTip: () => void;
  dropTip: (key: string) => void;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => () => dropTip(tipKey), [tipKey, dropTip]);
  const show = () => {
    if (ref.current) showTip(ref.current, tipKey, title, lines);
  };
  return (
    <span
      ref={ref}
      className={className}
      style={style}
      title={title}
      {...holdPeek(show, hideTip)}
    >{label}</span>
  );
});

/** One tile: its own memo boundary, so a marker hover, a zoom-less re-render
 *  or the turn timer leaves the 60 tiles alone. Everything it draws derives
 *  from the (per-snapshot) model, so the props are all stable values. */
const Tile = memo(function Tile({ i, m, cellW, cellH, picked, trail, dest, onHover, showTip, hideTip, dropTip, onTile }: {
  i: number;
  m: Model;
  cellW: number;
  cellH: number;
  picked: boolean;
  trail: boolean;
  dest: boolean;
  onHover: (i: number | null) => void;
  showTip: (el: HTMLElement, key: string, title: string, lines: string[]) => void;
  hideTip: () => void;
  dropTip: (key: string) => void;
  onTile: (i: number) => void;
}) {
  const S = m.S;
  // The slot draws the tile standing there (`MatchState.tileAt`); identity
  // with no swap. `i` stays the slot, `ti` is the tile.
  const ti = S.tileAt?.[i] ?? i;
  const t = D.tiles[ti];
  const [col, row] = cell(i);
  const owner = S.owners[ti] ?? -1;
  // The hover set holds tile ids; `i` is the slot.
  const cardFocus = useCardTileFocus(ti);
  const seatFocus = useSeatFocus(owner);
  const focus = cardFocus || seatFocus;
  const cls = cx(s.tile, owner >= 0 && s.owned, focus && s[focus], S.mortgaged[ti] && s.mortgaged, S.phase === "play" && S.landed === i && s.landed, picked && s.pickable, trail && s.trail, dest && s.dest);
  const style = { gridRow: row + 1, gridColumn: col + 1, ["--owner" as string]: owner >= 0 ? m.colorOf(owner) : "transparent" };
  const tileMarks = S.marks ?? [];
  const designations = tileMarks.filter((x) => x.tile === ti && x.category === "designate");
  const marks = tileMarks.filter((x) => x.tile === ti && x.category !== "designate").slice(0, 3);
  const embers = S.embers?.[ti] ?? 0;
  const quote = m.v.tileQuotes?.[ti] ?? null;
  const quoteTipLine = quote ? quoteTip(quote) : t.price > 0 ? `${tr("deed.price")} ${t.price}` : "";
  const markTip = (x: { category: string; owner: number; card: string; note?: Msg | null; count: number; kind: string }) => {
    const cp = x.category === "cp";
    const des = x.category === "designate";
    const kindLabel = fmtMsg({ k: x.kind }, namesOf(S)) || x.kind;
    const title = cp
      ? (x.count > 1 ? `${tr("board.markCp")} ×${x.count}` : tr("board.markCp"))
      : des
        ? (x.count > 1 ? `${cardTitle(x.card)} ×${x.count}` : cardTitle(x.card))
        : (x.count > 1 ? `${kindLabel} ×${x.count}` : kindLabel);
    const lines = [
      des
        ? x.owner >= 0 ? tr("board.markDesignate", { who: m.nameOf(x.owner) }) : ""
        : !cp && x.owner >= 0 ? tr("board.markOwner", { who: m.nameOf(x.owner) }) : "",
      x.card && !des ? tr("board.markFrom", { card: cardTitle(x.card) }) : "",
      x.note ? fmtMsg(x.note, namesOf(S)) : "",
    ];
    return { title, lines };
  };
  const extras = (
    <>
      <div className={s.houses}>{Array.from({ length: Math.min(S.houses[ti] ?? 0, 4) }, (_, k) => <img key={k} src={sceneImg("house")} alt="" />)}</div>
      {designations.length > 0 && (
        <div className={s.desig}>
          {designations.slice(0, 1).map((x) => {
            const { title, lines } = markTip(x);
            const ink = x.owner >= 0 && prefersDarkInk(m.colorOf(x.owner)) ? s.lightInk : undefined;
            return (
              <MarkPill
                key={x.uid}
                tipKey={String(x.uid)}
                className={cx(s.markDesignate, ink)}
                style={{ background: x.owner >= 0 ? m.colorOf(x.owner) : "var(--note)" }}
                label={shortMarkName(cardTitle(x.card))}
                title={title}
                lines={lines}
                showTip={showTip}
                hideTip={hideTip}
                dropTip={dropTip}
              />
            );
          })}
          {designations.length > 1 && (
            <span className={s.desigMore}>+{designations.length - 1}</span>
          )}
        </div>
      )}
      {(marks.length > 0 || embers > 0) && (
        <div className={cx(s.marks, designations.length > 0 && s.marksAside)}>
          {marks.map((x) => {
            // [CP点] is its own tile-mark category: neutral (no seat owns
            // one), labelled 「CP点」, and its popup has no 「放置者」.
            const cp = x.category === "cp";
            const { title, lines } = markTip(x);
            const kindLabel = fmtMsg({ k: x.kind }, namesOf(S)) || x.kind;
            return (
              <MarkPill
                key={x.uid}
                tipKey={String(x.uid)}
                className={cx(s.mark, cp && s.cp)}
                style={cp ? undefined : { background: x.owner >= 0 ? m.colorOf(x.owner) : "var(--note)" }}
                label={cp ? "CP" : (kindLabel.trim()[0] ?? "•")}
                title={title}
                lines={lines}
                showTip={showTip}
                hideTip={hideTip}
                dropTip={dropTip}
              />
            );
          })}
          {embers > 0 && (
            <MarkPill
              tipKey={`embers:${ti}`}
              className={cx(s.mark, s.ember)}
              label={String(embers)}
              title={tr("board.embers", { n: embers })}
              lines={[]}
              showTip={showTip}
              hideTip={hideTip}
              dropTip={dropTip}
            />
          )}
        </div>
      )}
    </>
  );
  return (
    <button
      key={i}
      type="button"
      className={cls}
      style={style}
      aria-label={`${t.index}. ${plain(t.name)}`}
      title={`${t.index}. ${plain(t.name)}${quoteTipLine ? ` · ${quoteTipLine}` : ""}${owner >= 0 ? ` · ${m.nameOf(owner)}` : ""}`}
      onClick={() => onTile(ti)}
      onMouseEnter={picked ? () => onHover(i) : undefined}
      onMouseLeave={picked ? () => onHover(null) : undefined}
    >
      <TileFace tile={t} quote={quote} cellW={cellW} cellH={cellH} />
      {owner >= 0 && <span className={s.ownerStrip} />}
      {extras}
    </button>
  );
});

/**
 * The 60-tile ring. Its own memo boundary: the board's 500ms tick and the
 * animation-only re-renders leave the 60 tiles alone, because every anim
 * value it reads arrives as a prop (the `Animator` instance itself is a
 * mutable class with a stable identity -- passing it would freeze the ring).
 */
export const Ring = memo(function Ring({ m, animPos, animRoute, hop, pickable, walk, onTile, roll, clock }: RingProps) {
  const S = m.S;
  const [hovered, setHovered] = useState<number | null>(null);
  // Prompt picks are tiles; the board highlights slots.
  const slotOf = new Map<number, number>();
  (S.tileAt ?? []).forEach((tile, slot) => slotOf.set(tile, slot));
  const pick = new Set(pickable.map((tile) => slotOf.get(tile) ?? tile));
  // The tiles stepped over on the shorter way round to the hovered pick.
  const trail = new Set<number>();
  const route = animRoute ?? [];
  const dest = route.length > 0 ? route[route.length - 1] : -1;
  for (const q of route.slice(0, -1)) trail.add(q);
  if (walk && hovered !== null && pick.has(hovered)) {
    const n = D.tiles.length;
    const from = m.me.pos;
    const fwd = (((hovered - from) % n) + n) % n;
    const dir = fwd <= n - fwd ? 1 : -1;
    for (let k = 1, len = Math.min(fwd, n - fwd); k < len; k++) trail.add((((from + dir * k) % n) + n) % n);
  }
  const pos = animPos ?? S.players.map((x) => x.pos);
  const vp = useBoardViewport();
  const hoverSeat = useHoverSeat();
  const wrapRef = vp.wrapRef;
  const [tip, setTip] = useState<MarkTip | null>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  // Markers sit inside a tile (which clips), so their popup is drawn on the
  // untransformed overlay above the zoom layer. The wrap is not zoomed: its
  // bounding box carries only the stage scale, and converting the marker's
  // screen box against it lands in the wrap's own pixel space (the window) at
  // any zoom.
  const showTip = useCallback((el: HTMLElement, key: string, title: string, lines: string[]) => {
    const wrap = wrapRef.current;
    if (!wrap) return;
    const b = localRect(wrap, el);
    setTip({ key, x: b.left + b.width / 2, y: b.top, title, lines: lines.filter(Boolean) });
  }, [wrapRef]);
  const hideTip = useCallback(() => setTip(null), []);
  // The pill that owns an open tip clears it when it unmounts (see MarkPill);
  // mouseleave alone cannot, because React does not fire it on unmount.
  const dropTip = useCallback((key: string) => {
    setTip((t) => (t && t.key === key ? null : t));
  }, []);
  // The tip is content-sized (`width: max-content`, max 220px) and the wrap
  // clips the panned board, so keep it inside the *window*: clamp x by its
  // measured width against the window's width and flip it below the marker
  // near the top edge.
  const tipBox = useLayoutSize(tipRef, tip);
  const half = Math.min(tipBox.width || 220, 220) / 2;
  const tipX = tip ? Math.min(Math.max(tip.x, half + 8), vp.box.width - half - 8) : 0;
  const tipUp = tip ? tip.y - (tipBox.height || 90) - 12 >= 0 : true;
  return (
    <div
      className={s.wrap}
      data-vp-bg
      ref={wrapRef}
      tabIndex={0}
      onKeyDown={vp.onKeyDown}
      onPointerDown={(e) => { hideTip(); vp.onPointerDown(e); }}
      onPointerMove={vp.onPointerMove}
      onPointerUp={vp.onPointerUp}
      onPointerCancel={vp.onPointerUp}
      onClickCapture={vp.onClickCapture}
      onDoubleClick={vp.onDoubleClick}
      aria-label={tr("board.zoomLabel")}
    >
      {/* Window pixels are the wrap's own pixels; the zoom layer is the board
          rect (ring + interior) placed by the user's pan/zoom. It does not
          fill the window -- on a wide slot the board keeps its aspect and sits
          centred at fit, and the wrap shows the rest of the slot. */}
      <div className={s.viewport} style={{ ...vp.style, width: vp.board.width, height: vp.board.height }}>
        <div
          className={s.ring}
          data-vp-bg
          style={{
            // Measured cell, so tile type scales with the stretched grid.
            ["--cell-w" as string]: `${vp.board.width / COLS}px`,
            ["--cell-h" as string]: `${vp.board.height / ROWS}px`,
          }}
        >
          <Center m={m} roll={roll} clock={clock} />
          {D.tiles.map((_, i) => (
            <Tile key={i} i={i} m={m} cellW={vp.board.width / COLS} cellH={vp.board.height / ROWS} picked={pick.has(i)} trail={trail.has(i)} dest={i === dest} onHover={setHovered} showTip={showTip} hideTip={hideTip} dropTip={dropTip} onTile={onTile} />
          ))}
          <div className={s.tokens}>
            {S.players.map((x, i) => {
              if (x.bankrupt || x.left) return null;
              const p = pos[i] ?? x.pos;
              const [col, row] = cell(p);
              const same = S.players.map((_, k) => k).filter((k) => !S.players[k].bankrupt && !S.players[k].left && (pos[k] ?? S.players[k].pos) === p);
              const k = Math.max(0, same.indexOf(i));
              const n = same.length;
              const dx = n > 1 ? (k - (n - 1) / 2) * Math.min(14, 40 / (n - 1)) : 0;
              const ch = m.charOf(i);
              const hopId = hop?.playerId === i ? hop.id : 0;
              // Anchor near the cell's lower third so the SD art sits over the
              // caption / gutter, not over the name.
              const top = cellY(row, vp.board.height) + (vp.board.height / ROWS) * 0.22;
              return (
                <div key={i} className={cx(s.token, i === S.turn && s.current, hoverSeat >= 0 && s[i === hoverSeat ? "hot" : "dim"])} style={{ left: cellX(col, vp.board.width) + dx, top, zIndex: Math.round(top) }} title={namesOf(S).playerId(i)}>
                  {i === (hoverSeat >= 0 ? hoverSeat : S.turn) && <span className={s.arrow} />}
                  <img className={s.shadow} src={sceneImg("piece_shadow")} alt="" />
                  {ch
                    ? <img key={hopId} className={cx(s.sd, hopId > 0 && s.hop)} src={charArt(D.artId(ch), "sdThumb")} alt="" />
                    : <div className={s.dot} style={{ background: m.colorOf(i) }}>{namesOf(S).playerId(i).slice(0, 1)}</div>}
                </div>
              );
            })}
          </div>
        </div>
      </div>
      {/* Fixed overlays: the marker tip stays out of the zoom layer so it
          keeps its size and screen position at any zoom. The turn / action
          banners and the card flash are match-screen chrome (Board's FX
          layer) -- not map-sized, not map-clipped. Field cards now read from
          the board's top sheet (FieldSheet), with the shared hover preview. */}
      <div className={s.overlay}>
        {tip && (
          <div ref={tipRef} className={s.markTip} style={{ left: tipX, top: tip.y, transform: tipUp ? undefined : "translate(-50%, 6px)" }}>
            <b>{tip.title}</b>
            {tip.lines.map((l, k) => <span key={k}>{l}</span>)}
          </div>
        )}
      </div>
      <ZoomControls vp={vp} />
    </div>
  );
});

/** + / − / fit controls, on the board's top-right corner. Outside the zoom
 *  layer: they stay put and stay the same size at any zoom. */
const ZoomControls = memo(function ZoomControls({ vp }: { vp: ViewportApi }) {
  return (
    <div className={s.zoomCtl} data-vp-ctl role="group">
      <button type="button" onClick={vp.zoomOut} title={tr("board.zoomOut")} aria-label={tr("board.zoomOut")}>−</button>
      <button type="button" onClick={vp.reset} title={tr("board.zoomReset")} aria-label={tr("board.zoomReset")}>1:1</button>
      <button type="button" onClick={vp.zoomIn} title={tr("board.zoomIn")} aria-label={tr("board.zoomIn")}>+</button>
    </div>
  );
});

const Center = memo(function Center({ m, roll, clock }: { m: Model; roll?: RollControl | null; clock?: TurnClock | null }) {
  const S = m.S;
  return (
    <div className={s.inner} data-vp-bg>
      {/* Board colour and zone labels on the path's 12 x 10 grid (1-based grid
          lines). Teal fills only the ring's five enclosed pockets -- top-left,
          top-right, centre, bottom-left, bottom-right. The four side notches
          of the TTS board (its marker / dice-storage pockets) are outside the
          ring, so they carry no background and their labels move inside: the
          markers to the top-left pocket, the dice storage to the roll zone's
          flanks. */}
      <div className={s.zones} aria-hidden="true">
        <span className={s.pocket} style={{ gridColumn: "2 / 5", gridRow: "2 / 4" }} />
        <span className={s.pocket} style={{ gridColumn: "9 / 12", gridRow: "2 / 4" }} />
        <span className={s.pocket} style={{ gridColumn: "5 / 9", gridRow: "4 / 8" }} />
        <span className={s.pocket} style={{ gridColumn: "2 / 5", gridRow: "8 / 10" }} />
        <span className={s.pocket} style={{ gridColumn: "9 / 12", gridRow: "8 / 10" }} />
        {/* <span style={{ gridColumn: "2 / 5", gridRow: "2 / 4" }}>{tr("board.markerZone")}</span> */}
        {/* <span style={{ gridColumn: "9 / 12", gridRow: "2 / 4" }}>{tr("board.specialMarkerZone")}</span> */}
        {/* <span className={s.zoneNarrow} style={{ gridColumn: "5 / 6", gridRow: "4 / 8" }}>{tr("board.diceZone")}</span> */}
        {/* <span style={{ gridColumn: "6 / 8", gridRow: "4 / 8" }}>{tr("board.rollZone")}</span> */}
        {/* <span className={s.zoneNarrow} style={{ gridColumn: "8 / 9", gridRow: "4 / 8" }}>{tr("board.diceZone")}</span> */}
      </div>
      {/* The die in the board's roll zone (掷骰区): the one roll control, on
          the spot the board names for it. Hidden in replays (`roll` null). */}
      {roll && (
        <div className={s.rollDock}>
          <div className={s.roundTag}>{tr("board.round", { n: Math.max(1, roll.round) })}</div>
          <div className={s.rollButtonWrap}>
            {clock && (
              <span className={s.clock} style={{ ["--bonus-frac" as string]: clock.bonusFrac, ["--base-frac" as string]: clock.baseFrac }} title={tr(clock.captionKey)} />
            )}
            <button
              type="button"
              className={cx(s.roll, roll.enabled && s.can, roll.rolling && s.rolling)}
              title={roll.hint}
              disabled={!roll.enabled}
              onClick={roll.onClick}
            >
              {clock && <span className={cx(s.clockTime, s[clock.tone])}>{clockText(clock)}</span>}
              <img className={s.diceImg} src={sceneImg("dice_d20")} alt="" />
              <div className={s.diceNum}>{roll.dice || ""}</div>
              <div className={s.diceCap}>{roll.caption}</div>
            </button>
          </div>
          <div className={s.rollHint}>{roll.hint}</div>
        </div>
      )}
      {/* The shared event deck sits in the bottom-left pocket of the fold; your
          own draw pile is at the head of your hand (Side.tsx). Cards in play
          sit on the board's top sheet (FieldSheet), not in the interior. */}
      <div className={s.piles}>
        <button type="button" className={s.pile} onClick={() => showEventPile(S, m.playerId)}>
          <div className={s.stack}>
            <img src={sceneImg("card_back")} alt="" />
            <div className={s.pileLabel}>{tr("board.eventDeck")}<b>×{S.eventDeck}</b></div>
          </div>
        </button>
      </div>
      <div className={s.hint}>{tr("board.ringHint")}</div>
    </div>
  );
});
