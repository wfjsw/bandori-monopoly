// A solo match left running (or saved before a refresh) can be continued.

import { useEffect, useMemo, useState, type ChangeEvent } from "react";
import { navigate } from "../../app/router";
import { cx } from "../../core/cx";
import { D, customRules, customRulesAvailable, rules, switchSource } from "../../core/data";
import { useDataVersion, useLoadState } from "../../core/hooks";
import { getProfile } from "../../core/store";
import type { BotMentality, PersonaData, ScoreWeights } from "../../core/types";
import { SoloSession, botSoloCapMs, discardSolo, invalidateSoloEngine, resumeSolo, setBotSoloCapMs, startSolo, warmSoloEngine } from "../../game/session";
import { api, type BuildView } from "../../net/api";
import { uploadGameData } from "../../net/profile";
import { isRemote, useServer } from "../../net/server";
import { Btn, RoundBtn } from "../../ui/Button";
import { Avatar, CharCard, inTab, tabLabels } from "../../ui/Character";
import { Chips } from "../../ui/Chips";
import { Icon } from "../../ui/Icon";
import { openModal } from "../../ui/Modal";
import { DEFAULT_WEIGHTS, showScoreWeights } from "../../ui/ScoreWeights";
import s from "./SoloSetup.module.css";
import { t as tr } from "../../i18n/t";
import { kv } from "../../core/kv.ts";

const prefs = kv("prefs");
const BOTS_KEY = "soloBots";
const MENT_KEY = "soloMentality";
/** Your last explicit character pick (absent = start on 随机). */
const CHAR_KEY = "soloChar";

function botNames(player: string, n: number): string[] {
  const out: string[] = [];
  for (let i = 0; i < n; i++) out.push(rules.bot_name(JSON.stringify([player, ...out])));
  return out;
}

const MENTALITIES = ["standard", "chaos", "advanced"] as const;
const label = (m: BotMentality) =>
  m === "chaos" ? tr("solo.mentalityChaos") : m === "advanced" ? tr("solo.mentalityAdvanced") : tr("solo.mentalityStandard");
const other = (m: BotMentality): BotMentality => {
  const i = MENTALITIES.indexOf(m as (typeof MENTALITIES)[number]);
  return MENTALITIES[(i + 1) % MENTALITIES.length];
};

function SoloSetup({ close }: { close: () => void }) {
  // Boot the engine worker while the player picks seats.
  useEffect(() => warmSoloEngine(), []);
  // This modal lives outside the scene subtree that `dataVersion` remounts
  // (`ModalHost`), so subscribe here: the roster, the build chips and the
  // stored custom module all change under a live switch while it is open. The
  // load state re-renders after the switch cleared (e.g. `custom` is re-read
  // as gone on clear), and the effect drops picks the new roster lacks.
  const dataVersion = useDataVersion();
  useLoadState();
  useEffect(() => {
    setChars((cs) => {
      const next = cs.map((n) => (n && D.persona(n) ? n : ""));
      return next.some((n, i) => n !== cs[i]) ? next : cs;
    });
  }, [dataVersion]);
  const player = getProfile().playerName;
  const { build } = useServer();
  /** Builds offered by the selected server (`GET /api/builds`); `null` while
   *  loading, `[]` when the server is local / older and lists none. */
  const [builds, setBuilds] = useState<BuildView[] | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let alive = true;
    void api.builds().then((r) => {
      if (alive) setBuilds(r.ok ? (r.data ?? []) : []);
    });
    return () => {
      alive = false;
    };
  }, []);
  const defaultBuild = builds?.find((b) => b.default)?.id ?? "default";
  /** On this origin the bundled `/assets/rules` path (the 本地 chip) is a real
   *  choice alongside any of the server's builds; on a remote server an empty
   *  build id means that server's default build. */
  const remote = isRemote();
  const canCustom = customRulesAvailable();
  const selectedBuild = remote ? build || defaultBuild : build;
  const custom = customRules();
  /**
   * A solo save carries engine strings keyed to the roster / card ids of the
   * ruleset it was played under, and the resume path has no source of its own
   * -- so changing the source drops the save rather than restoring it into a
   * different ruleset.
   */
  const dropSave = () => {
    if (SoloSession.hasSave()) discardSolo();
  };
  const pickBuild = (b: BuildView) => {
    if (b.id === selectedBuild) return;
    // Load the build's roster / tables in place; the setup modal stays open.
    dropSave();
    void switchSource({ build: b.id, buildName: b.name }).then(invalidateSoloEngine).catch(() => {});
  };
  /** Back to the bundled local ruleset (and thus the custom module, if any). */
  const pickLocal = () => {
    if (!build) return;
    dropSave();
    void switchSource({ build: null }).then(invalidateSoloEngine).catch(() => {});
  };
  /**
   * Apply a user's ruleset locally first (always -- solo must not depend on
   * the profile server), then offer it to the profile server when configured.
   * The upload is best-effort and time-boxed: a slow / absent profile server
   * never blocks the live load or starting the match.
   */
  const pickCustom = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    dropSave();
    setBusy(true);
    const upload = Promise.race([
      uploadGameData(file, "ruleset"),
      new Promise((resolve) => setTimeout(resolve, 6000)),
    ]);
    try {
      await switchSource({ custom: { bytes, name: file.name } });
      invalidateSoloEngine();
    } catch {
      /* switchSource reverted and toasted */
    } finally {
      e.target.value = "";
      setBusy(false);
    }
    await upload;
  };
  const clearCustom = () => {
    dropSave();
    void switchSource({ clearCustom: true }).then(invalidateSoloEngine).catch(() => {});
  };
  const [bots, setBots] = useState(() => Math.min(9, Math.max(2, Number(prefs.get(BOTS_KEY)) || 3)));
  const [weights, setWeights] = useState<ScoreWeights>({ ...DEFAULT_WEIGHTS });
  /** The "all bots" default; a per-name `overrides` entry beats it. */
  const [mentality, setMentality] = useState<BotMentality>(() => {
    const raw = prefs.get(MENT_KEY);
    return raw === "chaos" || raw === "advanced" ? raw : "standard";
  });
  /** 进阶 per-decision search cap, seconds (`docs/BOT.md` §3.6 user ruling). */
  const [capSec, setCapSec] = useState(() => Math.round(botSoloCapMs() / 1000));
  const [overrides, setOverrides] = useState<Record<string, BotMentality>>({});
  const [optionsOpen, setOptionsOpen] = useState(() => mentality === "advanced");
  /**
   * One character per seat, seat 0 first: a name, or `""` for 随机. Bots start
   * on 随机; your own seat remembers the last pick (`CHAR_KEY`), falling back
   * to 随机 when there is none.
   */
  const [chars, setChars] = useState<string[]>(() => {
    const saved = prefs.get(CHAR_KEY);
    const you = saved && D.persona(saved) ? saved : "";
    return [you, ...Array(bots).fill("")];
  });
  const names = useMemo(() => botNames(player, bots), [player, bots]);
  /** Seat labels for the picker title / taken stamps: "you", then the bots. */
  const seats = useMemo(() => [tr("common.you"), ...names], [names]);
  const set = (n: number) => {
    const k = Math.min(9, Math.max(2, n));
    setBots(k);
    setChars((cs) => {
      const out = cs.slice(0, k + 1);
      while (out.length < k + 1) out.push("");
      return out;
    });
  };
  const mentalFor = (n: string) => overrides[n] ?? mentality;
  /** One choice for every bot (the default), clearing per-bot overrides. */
  const setAll = (m: BotMentality) => {
    setMentality(m);
    setOverrides({});
    prefs.set(MENT_KEY, m);
  };

  /** Characters named by other seats -- the picker disables those. */
  const takenFor = (seat: number) => {
    const taken = new Map<string, string>();
    chars.forEach((c, i) => {
      if (i !== seat && c) taken.set(c, seats[i] ?? "");
    });
    return taken;
  };

  const pick = (seat: number, c: PersonaData | null) => {
    const name = c?.name ?? "";
    setChars((cs) => cs.map((x, i) => (i === seat ? name : x)));
    if (seat === 0) {
      // Only an explicit pick is remembered; 随机 is the no-history default.
      if (name) prefs.set(CHAR_KEY, name);
      else prefs.remove(CHAR_KEY);
    }
  };

  const openPicker = (seat: number) => {
    const who = seats[seat] ?? "";
    openModal(
      tr("solo.charPick", { who }),
      (cl) => (
        <CharPicker
          current={chars[seat] ?? ""}
          taken={takenFor(seat)}
          onPick={(c) => pick(seat, c)}
          close={cl}
        />
      ),
      { size: "xl", key: "solo-char" }
    );
  };

  const start = () => {
    prefs.set(BOTS_KEY, String(bots));
    close();
    startSolo(
      player,
      chars[0] ?? "",
      names.map((name, i) => ({ name, mentality: mentalFor(name), persona: chars[i + 1] ?? "" })),
      weights
    );
    navigate({ name: "play", id: "solo" });
  };

  return (
    <form className={s.setup} onSubmit={(e) => { e.preventDefault(); start(); }}>
      <div className={s.top}>
        <p className={s.desc}>{tr("solo.shortDesc")}</p>
        <Btn icon="leaderboard" className={s.score} onClick={() => showScoreWeights(weights, true, setWeights)}>{tr("solo.scoreRules")}</Btn>
      </div>
      <details className={s.advanced} open={optionsOpen} onToggle={(e) => setOptionsOpen(e.currentTarget.open)}>
        <summary>{tr("solo.options")}</summary>
        <div className={s.advancedBody}>
          <div className={s.mentalityRow}>
            <span className={s.mentalityLabel}>{tr("solo.buildVersion")}</span>
            {!remote && (
              <button
                type="button"
                className={cx(s.mentality, !build && s.mentalityOn)}
                aria-pressed={!build}
                title={tr("solo.buildLocalHint")}
                onClick={pickLocal}
              >
                {tr("solo.buildLocal")}
              </button>
            )}
            {builds && builds.length > 0 ? (
              builds.map((b) => (
                <button
                  key={b.id}
                  type="button"
                  className={cx(s.mentality, b.id === selectedBuild && s.mentalityOn)}
                  aria-pressed={b.id === selectedBuild}
                  title={b.description || b.name}
                  onClick={() => pickBuild(b)}
                >
                  {b.name}{b.default ? <small className={s.buildTag}>{tr("solo.buildDefault")}</small> : null}
                </button>
              ))
            ) : remote ? (
              <span className={cx(s.mentality, s.mentalityOn)}>{tr("server.defaultBuild")}</span>
            ) : null}
          </div>
          <div className={s.mentalityRow}>
            <span className={s.mentalityLabel}>{tr("solo.buildCustom")}</span>
            {canCustom ? (
              <>
                <label className={s.filePick}>
                  <input type="file" accept=".wasm,application/wasm" onChange={(e) => void pickCustom(e)} disabled={busy} />
                  <span>{tr("solo.buildFile")}</span>
                </label>
                {custom && <span className={s.customName}>{custom.name || tr("solo.buildCustom")}</span>}
                {custom && <Btn size="small" onClick={clearCustom} disabled={busy}>{tr("solo.buildClear")}</Btn>}
                {busy && <span className={s.hint}>{tr("solo.buildUploading")}</span>}
              </>
            ) : (
              <span className={s.hint}>{tr("solo.buildCustomUnavailable")}</span>
            )}
          </div>
          <p className={s.hint}>{canCustom ? tr("solo.buildHint") : tr("solo.buildHintCustomUnavailable")}</p>
          <div className={s.mentalityRow}>
            <span className={s.mentalityLabel}>{tr("solo.mentality")}</span>
            {MENTALITIES.map((m) => (
              <button
                key={m}
                type="button"
                className={`${s.mentality} ${m === mentality ? s.mentalityOn : ""}`}
                aria-pressed={m === mentality}
                onClick={() => setAll(m)}
                title={tr("solo.mentalityHint")}
              >
                {label(m)}
              </button>
            ))}
          </div>
          {mentality === "advanced" || Object.values(overrides).includes("advanced") ? (
            <div className={s.mentalityRow}>
              <span className={s.mentalityLabel}>{tr("solo.botCap")}</span>
              <input
                type="range"
                min={1}
                max={8}
                step={1}
                value={capSec}
                onChange={(e) => {
                  const sec = Math.min(8, Math.max(1, Number(e.target.value) || 3));
                  setCapSec(sec);
                  setBotSoloCapMs(sec * 1000);
                }}
                title={tr("solo.botCapHint")}
              />
              <span className={s.mentalityLabel}>{tr("solo.botCapSeconds", { n: capSec })}</span>
            </div>
          ) : null}
        </div>
      </details>
      <div className={s.rows}>
        <SeatRow
          name={player}
          seatLabel={tr("common.you")}
          persona={chars[0] ?? ""}
          you
          onPick={() => openPicker(0)}
        />
        {names.map((n, i) => (
          <SeatRow
            key={n}
            name={n}
            seatLabel={n}
            persona={chars[i + 1] ?? ""}
            mentality={mentalFor(n)}
            onMentality={() => setOverrides((o) => ({ ...o, [n]: other(mentalFor(n)) }))}
            onPick={() => openPicker(i + 1)}
            onRemove={i === bots - 1 && bots > 2 ? () => set(bots - 1) : undefined}
          />
        ))}
      </div>
      <div className={s.foot}>
        <div className={s.stepper}>
          <RoundBtn icon="remove" disabled={bots <= 2} title={tr("solo.removeBot")} aria-label={tr("solo.removeBot")} onClick={() => set(bots - 1)} />
          <div className={s.count}><b>{tr("common.playersN", { n: bots + 1 })}</b><small>{tr("solo.playersHint")}</small></div>
          <RoundBtn icon="add" disabled={bots >= 9} title={tr("solo.addBot")} aria-label={tr("solo.addBot")} onClick={() => set(bots + 1)} />
        </div>
        <Btn kind="pink" size="big" className={s.go} type="submit">{tr("solo.start")}</Btn>
      </div>
    </form>
  );
}

/** One seat: the character button (avatar or 随机), the name, and its tags. */
function SeatRow({
  name,
  seatLabel,
  persona,
  you,
  mentality,
  onMentality,
  onPick,
  onRemove,
}: {
  name: string;
  seatLabel: string;
  persona: string;
  you?: boolean;
  mentality?: BotMentality;
  onMentality?: () => void;
  onPick: () => void;
  onRemove?: () => void;
}) {
  const c = D.persona(persona);
  return (
    <div className={cx(s.row, you && s.you)}>
      <button
        type="button"
        className={s.charBtn}
        title={tr("solo.charPick", { who: seatLabel })}
        onClick={onPick}
      >
        {c ? <Avatar c={c} size={44} /> : <span className={s.randomAv}><Icon name="cyclone" /></span>}
      </button>
      <div className={s.nameCol}>
        <b>{name}</b>
        <small className={cx(s.charName, !c && s.charRandom)}>{c ? c.display : tr("solo.charRandom")}</small>
      </div>
      {you ? (
        <span className={`${s.tag} ${s.youTag}`}>{tr("common.you")}</span>
      ) : (
        <button
          type="button"
          className={`${s.tag} ${s.mentalityTag} ${mentality === "chaos" ? s.mentalityTagChaos : ""} ${mentality === "advanced" ? s.mentalityTagAdvanced : ""}`}
          title={tr("solo.mentalityHint")}
          onClick={onMentality}
        >
          {label(mentality ?? "standard")}
        </button>
      )}
      {onRemove
        ? <button type="button" className={s.x} onClick={onRemove} title={tr("common.remove")}><Icon name="close" /></button>
        : <span className={s.xSpace} />}
    </div>
  );
}

/** Band chips + a 随机 tile + the character grid, one per free character. */
function CharPicker({
  current,
  taken,
  onPick,
  close,
}: {
  current: string;
  taken: Map<string, string>;
  onPick: (c: PersonaData | null) => void;
  close: () => void;
}) {
  const [tab, setTab] = useState<string>(tr("common.all"));
  return (
    <div className={s.picker}>
      <Chips items={tabLabels()} on={tab as (ReturnType<typeof tabLabels>)[number]} onPick={setTab} />
      <div className={s.pickerGrid}>
        <button
          type="button"
          className={cx(s.randomCard, !current && s.randomOn)}
          aria-pressed={!current}
          onClick={() => { close(); onPick(null); }}
        >
          <span className={s.randomFace}><Icon name="cyclone" size={44} /></span>
          <div className={s.randomName}>{tr("solo.charRandom")}</div>
        </button>
        {D.personas.filter((c) => inTab(c, tab)).map((c) => {
          const who = taken.get(c.name);
          return (
            <CharCard
              key={c.name}
              c={c}
              dim={!!who}
              disabled={!!who}
              chosen={c.name === current}
              pressed={c.name === current}
              stamp={who}
              stampKind="gray"
              check={c.name === current}
              onClick={() => {
                if (who) return;
                close();
                onPick(c);
              }}
            />
          );
        })}
      </div>
    </div>
  );
}

function Resume({ close }: { close: () => void }) {
  return (
    <div className={s.resume}>
      <p>{tr("solo.resumeText")}</p>
      <div className={s.resumeBtns}>
        <Btn onClick={() => { close(); discardSolo(); showSoloSetup(); }}>{tr("solo.resumeDrop")}</Btn>
        <Btn
          kind="pink"
          onClick={() => {
            close();
            void resumeSolo().then((s) => {
              if (s) navigate({ name: "play", id: "solo" });
            });
          }}
        >
          {tr("menu.resume")}
        </Btn>
      </div>
    </div>
  );
}

export function showSoloSetup(): void {
  if (SoloSession.hasSave()) {
    openModal(tr("menu.solo"), (close) => <Resume close={close} />, { size: "mid" });
    return;
  }
  openModal(tr("menu.solo"), (close) => <SoloSetup close={close} />);
}