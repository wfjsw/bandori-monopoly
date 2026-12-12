// The "getting the match ready" screen: shown while the engine worker opens a
// solo match, the server state of an online match arrives, or the page engine
// boots. One component for every wait on the way into a match, so its content
// changes in one place.

import { t as tr } from "../i18n/t";
import { Boot } from "../scenes/boot/Boot";

export function MatchLoading() {
  return <Boot status={tr("play.opening")} />;
}
