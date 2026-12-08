// The payment flight: coins arc from the payer's seat to the payee's (or to /
// from the bank when a raw loss / gain has no counterparty), with a −amount
// badge left on the payer and a +amount badge left on the payee. Fixed to the
// viewport because the seats live in a different board column than the FX
// layer; the anchors are measured once per payment from the seat panels.

import { memo, useLayoutEffect, useRef, useState } from "react";
import { sceneImg } from "../../core/assets";
import { cx } from "../../core/cx";
import { n0 } from "../../core/format";
import { t as tr } from "../../i18n/t";
import type { PayFlight as PayFlightState } from "./anim";
import s from "./PayFlight.module.css";

interface Point { x: number; y: number }
interface Geometry { from: Point; to: Point; bank: Point; h: number }

/** How long one coin takes to cross; the badges stay a little longer. */
const FLY_MS = 720;

/** A seat's outgoing / incoming edge in the layer's layout space. Layout px
 *  ignore the stage's `zoom` / `rotate`, so they stay right on a rotated
 *  phone canvas where screen rects would swap axes. */
function seatPoint(seat: number, edge: "from" | "to", layer: HTMLElement): Point | null {
  if (seat < 0) return null;
  const el = document.querySelector<HTMLElement>(`[data-pay-seat="${seat}"]`);
  if (!el) return null;
  let root: HTMLElement | null = layer.parentElement;
  while (root && !root.contains(el)) root = root.parentElement;
  if (!root) return null;
  const p = layoutPoint(el, root);
  const l = layoutPoint(layer, root);
  if (!p || !l) return null;
  return {
    x: p.x - l.x + (edge === "from" ? el.offsetWidth + 6 : -6),
    y: p.y - l.y + el.offsetHeight / 2,
  };
}

/** `offsetLeft` / `offsetTop` summed up to `root`, minus the scroll of every
 *  ancestor on the way (the seat list scrolls; the layer does not). */
function layoutPoint(el: HTMLElement, root: HTMLElement): Point | null {
  let x = 0;
  let y = 0;
  let n: HTMLElement | null = el;
  while (n && n !== root) {
    x += n.offsetLeft;
    y += n.offsetTop;
    const p = n.offsetParent as HTMLElement | null;
    if (!p) return null;
    x -= p.scrollLeft;
    y -= p.scrollTop;
    n = p;
  }
  return n === root ? { x, y } : null;
}

export const PayFlight = memo(function PayFlight({ pay, nameOf }: {
  pay: PayFlightState | null;
  nameOf: (seat: number) => string;
}) {
  const layer = useRef<HTMLDivElement>(null);
  const [g, setG] = useState<Geometry | null>(null);
  const id = pay?.id;

  useLayoutEffect(() => {
    if (!pay) return;
    const el = layer.current;
    if (!el) return;
    const bank = { x: el.offsetWidth / 2, y: el.offsetHeight / 2 };
    setG({
      from: seatPoint(pay.from, "from", el) ?? bank,
      to: seatPoint(pay.to, "to", el) ?? bank,
      bank,
      h: el.offsetHeight,
    });
    // A new payment id re-measures; a resize mid-flight does not need to.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  if (!pay) return null;
  const show = g && (() => {
    const coins = Math.max(3, Math.min(8, Math.round(pay.amount / 400) + 3));
    const dx = g.to.x - g.from.x;
    const dy = g.to.y - g.from.y;
    const dist = Math.hypot(dx, dy) || 1;
    const fromBank = pay.from < 0;
    const toBank = pay.to < 0;
    const payer = fromBank ? tr("anim.bank") : nameOf(pay.from);
    const payee = toBank ? tr("anim.bank") : nameOf(pay.to);
    // A seat at the very top / bottom would push its badge off the viewport:
    // flip the payer's badge below and the payee's above when that happens.
    const fromChip = g.from.y < 64 ? { ...g.from, y: g.from.y + 12 } : g.from;
    const fromDown = !fromBank && g.from.y < 64;
    const toChip = g.to.y > g.h - 64 ? { ...g.to, y: g.to.y - 12 } : g.to;
    const toUp = !toBank && g.to.y > g.h - 64;

    return (
      <>
        <span className={cx(s.halo, s.haloPay)} style={{ left: g.from.x, top: g.from.y }} />
        <span className={cx(s.halo, s.haloGet)} style={{ left: g.to.x, top: g.to.y }} />
        <span
          className={cx(s.chip, s.chipPay, fromBank ? s.bank : fromDown ? s.chipFromDown : s.chipFrom)}
          style={{ left: fromChip.x, top: fromChip.y }}
        >
          <b>{payer}</b><em>−{n0(pay.amount)}</em>
        </span>
        <span
          className={cx(s.chip, s.chipGet, toBank ? s.bank : toUp ? s.chipToUp : s.chipTo)}
          style={{ left: toChip.x, top: toChip.y }}
        >
          <b>{payee}</b><em>+{n0(pay.gain)}</em>
        </span>
        {Array.from({ length: coins }, (_, k) => {
          // Quadratic arc away from the straight line, one sway per coin.
          const arc = -(Math.min(150, dist * 0.3) + ((k * 13) % 23) - 11);
          const mx = dx / 2 + (-dy / dist) * arc;
          const my = dy / 2 + (dx / dist) * arc;
          return (
            <img
              key={`${id}-${k}`}
              src={sceneImg("icon_coin")}
              alt=""
              className={s.coin}
              style={{
                left: g.from.x + ((k * 7) % 19) - 9,
                top: g.from.y + ((k * 11) % 17) - 8,
                animationDelay: `${k * 34}ms`,
                ["--mx" as string]: `${mx}px`,
                ["--my" as string]: `${my}px`,
                ["--dx" as string]: `${dx}px`,
                ["--dy" as string]: `${dy}px`,
                animationDuration: `${FLY_MS}ms`,
              }}
            />
          );
        })}
      </>
    );
  })();

  return (
    <div ref={layer} className={cx(s.layer, pay.out && s.out)} aria-hidden>
      {show}
    </div>
  );
});
