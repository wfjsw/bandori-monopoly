// Main menu (MainMenuController): home character with a dialogue box on the
// left, mode tiles on the right.

import { useMemo, useState } from "react";
import { navigate } from "../../app/router";
import { sceneImg } from "../../core/assets";
import { playVoice } from "../../core/audio";
import { cx } from "../../core/cx";
import { D } from "../../core/data";
import { useProfile } from "../../core/hooks";
import { hasNew, settings } from "../../core/store";
import { SoloSession } from "../../game/session";
import { Icon } from "../../ui/Icon";
import { Live2DStand } from "../../ui/Live2DStand";
import { showRules, TopBar } from "../../ui/TopBar";
import s from "./Menu.module.css";
import { showFire, showHistory, showSettings } from "./MenuPopups";
import { ServerChip } from "./Servers";
import { showSoloSetup } from "./SoloSetup";
import { t as tr } from "../../i18n/t";

/** Story mode is temporarily unavailable; keep its entry for the next pass. */
const SHOW_STORY = false;

function randomLine(cnId: string) {
  const lines = D.voiceLines.find((v) => v.id === cnId)?.lines.filter((l) => l.text && l.voice) ?? [];
  return lines.length ? lines[Math.floor(Math.random() * lines.length)] : undefined;
}

export function Menu() {
  const p = useProfile()!;
  const c = D.persona(p.homePersona) ?? D.personas[0];
  const first = useMemo(() => randomLine(c?.cnId ?? ""), [c?.cnId]);
  const [line, setLine] = useState(first?.text.replace(/\n/g, "") ?? tr("menu.talk"));
  const [bounce, setBounce] = useState(0);
  const badge = (on: boolean) => on && <img className={s.badge} src={sceneImg("badge_new")} alt="NEW" />;

  const talk = () => {
    if (!c) return;
    const l = randomLine(c.cnId);
    if (!l) return;
    setLine(l.text.replace(/\n/g, ""));
    setBounce((b) => b + 1);
    if (settings().voice > 0) playVoice(c.cnId, l.voice);
  };

  if (!c) return null; // roster failed to load

  return (
    <>
      <TopBar section={tr("menu.section")} title={tr("menu.selectMode")} titleRight={<ServerChip />} />
      {/* Stand + dialogue are one column so they share a horizontal axis; the
          dialogue is pulled up over the art's lower half. */}
      <div className={s.left}>
        <Live2DStand key={D.artId(c)} id={D.artId(c)} className={s.stand} pulse={bounce} alt={c.display} onClick={talk} zoom={1.36} focusTop={0.14} headroom={0.025} />
        <div className={s.dialog}>
          <div className={s.tag}>
            <span>{D.homeTag(c)}</span>
            <img src={sceneImg("deco_star_stripes")} alt="" />
          </div>
          <div className={s.box} aria-live="polite" aria-atomic="true">{line}</div>
        </div>
      </div>

      {/* The tile cluster is a flex column of rows: the two grouped pills sit
          left, the fire pill is pushed to the row's end, so the cluster keeps
          its shape at any width instead of drifting apart as the stage grows. */}
      <div className={s.cluster}>
        <div className={s.topRow}>
          <button type="button" className={cx(s.small, s.history)} onClick={showHistory}><Icon name="history" />{tr("menu.history")}{badge(hasNew("history"))}</button>
          <button type="button" className={cx(s.small, s.replay)} onClick={() => navigate({ name: "replay" })}><Icon name="hourglass" />{tr("menu.replay")}</button>
          <button type="button" className={cx(s.small, s.settings)} onClick={showSettings}><Icon name="chevrons" />{tr("menu.settings")}</button>
          <button type="button" className={cx(s.small, s.fire)} onClick={showFire}>
            <div className={s.ribbon}>{tr("menu.fireRibbon", { n: p.chargePerGame })}</div>
            <img src={sceneImg("icon_fire")} alt="" />{tr("topbar.fire")}
          </button>
        </div>
        <div className={s.midRow}>
          <div className={s.midLeft}>
            {SHOW_STORY && (
              <button type="button" className={cx(s.big, s.story)} disabled title={tr("menu.comingSoon")}>
                <img className={s.pic} src={sceneImg("pic_story")} alt="" />
                <div className={s.soon}>{tr("menu.comingSoon")}</div>
                <div className={s.label}>{tr("menu.story")}</div>
              </button>
            )}
            <button type="button" className={cx(s.big, s.solo, !SHOW_STORY && s.soloFull)} onClick={showSoloSetup}>
              <img className={s.pic} src={sceneImg("pic_single")} alt="" />
              {SoloSession.hasSave() && <div className={s.resume}>{tr("menu.resume")}</div>}
              <div className={s.label}>{tr("menu.solo")}</div>
            </button>
          </div>
          <button type="button" className={cx(s.big, s.online)} onClick={() => navigate({ name: "lobby" })}>
            <div className={s.wins}><img src={sceneImg("icon_medal")} alt="" /><span>{tr("menu.rankFirst")}</span><b>{p.rankedWins}</b></div>
            <img className={s.pic} src={sceneImg("pic_group")} alt="" />
            <div className={s.modes}>{tr("menu.onlineModes")}</div>
            <div className={s.label}>{tr("menu.online")}</div>
          </button>
        </div>
        <div className={s.botRow}>
          <button type="button" className={cx(s.foot, s.rules)} onClick={showRules}><img className={s.logo} src={sceneImg("logo_game")} alt="" />{tr("menu.tileRules")}{badge(hasNew("rules"))}</button>
          <button type="button" className={cx(s.foot, s.deck)} onClick={() => navigate({ name: "deck" })}><Icon name="playing_cards" />{tr("menu.tileDeck")}{badge(hasNew("deck"))}</button>
          <button type="button" className={cx(s.foot, s.gallery)} onClick={() => navigate({ name: "gallery" })}><Icon name="kid_star" />{tr("menu.tileGallery")}{badge(hasNew("gallery"))}</button>
        </div>
      </div>
    </>
  );
}
