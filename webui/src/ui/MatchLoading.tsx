// The "getting the match ready" screen: shown while the engine worker opens a
// solo match, the server state of an online match arrives, or the page engine
// boots. One component for every wait on the way into a match, so its content
// changes in one place.

import { t as tr } from "../i18n/t";
import s from "./MatchLoading.module.css";

export function MatchLoading() {
  return (
    <div className={s.loading} role="status">
      <div className={s.spinner} />
      <div>{tr("play.opening")}</div>
    </div>
  );
}
