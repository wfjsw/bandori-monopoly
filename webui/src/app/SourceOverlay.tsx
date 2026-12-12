// Blocks the page while a live server / build / custom-ruleset switch loads
// its rules and tables. The swap itself happens under here; the scenes remount
// on the new data when it clears.

import { useEffect, useRef } from "react";
import { useLoadState } from "../core/hooks";
import { t as tr } from "../i18n/t";
import { Boot } from "../scenes/boot/Boot";
import s from "./SourceOverlay.module.css";

export function SourceOverlay() {
  const state = useLoadState();
  // The rest of the page is `inert` while this is up (App); take focus so a
  // keyboard user inside it is not left on a dead control.
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (state.busy) ref.current?.focus();
  }, [state.busy]);
  if (!state.busy) return null;
  const stage = state.stage === "data" ? tr("boot.switchData") : tr("boot.switchRules");
  const detail = state.total ? `${stage} ${state.done}/${state.total}` : stage;
  return (
    <div className={s.scrim}>
      <div className={s.content} ref={ref} tabIndex={-1}>
        <Boot
          progress={state.total ? state.done / state.total : undefined}
          status={<><b>{tr("boot.switchTitle")}</b><br />{detail}</>}
        />
      </div>
    </div>
  );
}
