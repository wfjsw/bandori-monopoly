// "Rotate your phone" cover for a portrait phone (see RotateHint.module.css).
// Rotation may precede the first-run profile form so it uses the compact
// landscape stage. Install still waits for a profile: one cover at a time.

import { useSyncExternalStore } from "react";
import { t as tr } from "../i18n/t";
import { showRotateHint } from "./installGate";
import { useInstallHint } from "./installHint";
import { clearForced, forceLandscape, isForced, subscribeForced, usePortraitPhone } from "./rotation";
import s from "./RotateHint.module.css";

export function RotateHint({ profileCreated }: { profileCreated: boolean }) {
  const portrait = usePortraitPhone();
  const forced = useSyncExternalStore(subscribeForced, isForced);
  const installCover = useInstallHint(profileCreated);
  const show = showRotateHint({ portrait, forced, installCover });
  return (
    <>
      {show && (
        <div className={s.hint} role="alert">
          <div className={s.phone} />
          <div>
            {tr("rotate.hint")}
            <small>{tr("rotate.why")}</small>
          </div>
          <button type="button" className={s.force} onClick={forceLandscape}>
            {tr("rotate.force")}
          </button>
        </div>
      )}
      {portrait && forced && (
        <button type="button" className={s.return} onClick={clearForced}>
          {tr("rotate.return")}
        </button>
      )}
    </>
  );
}
