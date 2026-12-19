// Boot: the splash UI. BootController: load manifest, fonts, game data and the
// wasm rules; create a profile on the first run. Once the load is in it drops
// straight into the menu (or, with a route in the URL and a profile on disk,
// back to that screen) -- there is no tap-to-start gate.

import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { navigate } from "../../app/router";
import { setBackdrop } from "../../app/Stage";
import { installFonts, loadManifest, res } from "../../core/assets";
import { loadCardLocales } from "../../i18n";
import { playSceneBgm, unlockAudio } from "../../core/audio";
import { engineReady, loadGameData } from "../../core/data";
import { preloadImage } from "../../core/preload";
import { createProfileFirstLaunch, hasPendingFirstLaunchChoice, hasProfile, loadProfile, markFirstLaunchChoice, markFirstLaunchLegacyChoice, startProfileSync } from "../../core/store";
import { warmSoloAfterSources } from "../../game/session";
import { flushProfileSync, profileSync, refreshProfileSync } from "../../core/profileSync";
import { login } from "../../net/oidc";
import { Btn } from "../../ui/Button";
import { toast } from "../../ui/Toast";
import s from "./Boot.module.css";
import { t as tr } from "../../i18n/t";

const TIPS = [
  tr("boot.tip.circle"),
  tr("boot.tip.dealer"),
  tr("boot.tip.mortgage"),
  tr("boot.tip.timer"),
  tr("boot.tip.vote"),
  tr("boot.tip.disconnect"),
  tr("boot.tip.refresh"),
];

/**
 * Boot-screen splash ids (`BandoriBoot/<id>`). Presentation only: which splash
 * shows is a UI decision, so the list lives here rather than in the ruleset
 * metadata. The keys match the asset set (`tools/asset-pipe/check.py`).
 */
const BOOT_ART = ["001", "002", "003", "004", "005", "018", "021", "045"];

/** Splash for this page load, picked at random -- not from the home persona.
 *  The art must not wait on the roster (or the progress bar), so the choice is
 *  made before any game data is in and every boot of the same page shows it. */
const bootArtId = BOOT_ART[Math.floor(Math.random() * BOOT_ART.length)];

/** Widths `tools/asset-pipe/hires.py` generates, native first. The rest are
 *  pre-sharpened upscales; the boot must not stretch the 1624px source 2.4x on
 *  a 4K screen (nor 1.6x on a 2560 one) when a prepared size costs one fetch. */
const BOOT_WIDTHS = [1624, 3248, 4060];
const BOOT_SUFFIX = ["", "@2x", "@2.5x"];

const bootArtBase = () => res(`BandoriBoot/${bootArtId}`);
const splashAt = (base: string, k: number) => base.replace(/\.webp$/, `${BOOT_SUFFIX[k]}.webp`);

/** The smallest splash that covers this viewport at its device pixel ratio.
 *  The `srcSet` can still override it (a resize, a DPR change); this is the
 *  eager pick, so the preload and the first paint agree. */
function bootArtUrl(): string {
  const base = bootArtBase();
  if (!base) return "";
  const need = (window.innerWidth || 1600) * (window.devicePixelRatio || 1);
  const k = BOOT_WIDTHS.findIndex((w) => w >= need);
  return splashAt(base, k === -1 ? BOOT_WIDTHS.length - 1 : k);
}

/**
 * Full-bleed boot splash. The URL lands with the asset manifest (the first
 * fetch of `loadAll`); until then the layer is just the white plate. It is up
 * for the whole load, not gated on game data.
 */
function BootArt() {
  const base = bootArtBase();
  if (!base) return <div className={s.art} />;
  const set = BOOT_WIDTHS.map((w, k) => `${splashAt(base, k)} ${w}w`).join(", ");
  return (
    <div className={s.art}>
      <img src={bootArtUrl()} srcSet={set} sizes="100vw" alt="" draggable={false} />
    </div>
  );
}

let loading: Promise<void> | null = null;
let progressNow = 0;
let onProgress: (p: number) => void = () => {};
/** Engine failure after Boot already handed the resumed route to the shell. */
let onError: (msg: string) => void = () => {};

function loadAll(progress: (p: number) => void, resume: boolean): Promise<void> {
  // The latest caller wins. StrictMode (and any remount) swaps the hook in
  // while the one-shot load is already in flight; without this the bar froze
  // at zero and nothing re-rendered once the manifest landed -- so the splash,
  // whose URL the manifest carries, never painted either.
  onProgress = progress;
  if (loading) {
    onProgress(progressNow);
    return loading;
  }
  // `loadGameData` is the single gate: it loads the ruleset first (the roster
  // source), then the tables, and assigns `D` only at the end. Deck builder /
  // gallery / home may read `D` as soon as this resolves -- never before.
  loading = (async () => {
    const tick = (p: number) => {
      progressNow = Math.max(progressNow, p);
      onProgress(progressNow);
    };
    // The engine does not depend on the manifest: overlap both rather than
    // leaving wasm / rules / tables behind the splash's first fetch.
    const engine = loadGameData((p) => tick(0.15 + p * 0.75));
    void engine.then(() => {
      loadProfile();
      startProfileSync();
      tick(1);
    }, () => undefined);
    await loadManifest();
    installFonts();
    void loadCardLocales();
    // The splash needs only the manifest. Start its download now so it runs
    // alongside the wasm / ruleset instead of after the progress bar fills.
    void preloadImage(bootArtUrl());
    tick(Math.max(progressNow, 0.15));
    // The stored profile, as stored: it lets a resumed route render the shell
    // before the engine is up. Repaired once the engine is (below).
    loadProfile();
    // A reload straight onto the saved solo match: the helper re-checks the
    // route and save when the boot source resolves, then warms that source.
    if (resume) warmSoloAfterSources();
    // A resumed deep route does not wait for the engine: every rule-dependent
    // screen gates itself (`EngineGate`), and the worker-driven board only
    // needs the worker. First run, the menu, and no-profile boots still wait,
    // so their error stage and create flow keep the old ordering.
    if (resume && hasProfile()) {
      void engine.catch((e: Error) => onError(String(e.message ?? e)));
      return;
    }
    await engine;
    tick(1);
  })();
  return loading;
}

type Stage = "loading" | "create" | "welcome" | "error";
type FirstLaunchStage = "create" | "welcome" | "ready";
const LEGACY_CHOICE_KEY = "firstLaunchLegacyChoice";

/** Only a profile created by this feature with `pending` may see welcome.
 * `done`, `legacy`, and an old profile with no key are all ready. */
export function firstLaunchStage(profileExists: boolean, pending: boolean, authenticated: boolean): FirstLaunchStage {
  if (!profileExists) return "create";
  return pending && !authenticated ? "welcome" : "ready";
}

function markLegacyChoice(): void {
  localStorage.setItem(LEGACY_CHOICE_KEY, "done");
}

export interface FirstLaunchProfileDeps {
  hasProfile: () => boolean;
  createProfile: (name: string) => unknown;
  startProfileSync: () => void;
  ready: () => Promise<void>;
  flush: () => Promise<void>;
  authenticated: () => boolean;
  markDone: () => void;
  markLegacyDevice: () => void;
}

/** Synchronous ownership is acquired before the first await: a strict double
 * click cannot create two guests or finish twice while state is not rendered.
 * The caller owns the ref across retries and StrictMode effect remounts. */
export async function createFirstLaunchProfile(
  name: string,
  deps: FirstLaunchProfileDeps,
  submitting: { current: boolean },
): Promise<FirstLaunchStage> {
  if (submitting.current) return "welcome";
  submitting.current = true;
  try {
    await deps.ready();
    prepareFirstLaunchProfile(name, deps);
    await deps.flush().catch(() => undefined);
    if (!deps.authenticated()) return "welcome";
    deps.markDone();
    deps.markLegacyDevice();
    return "ready";
  } catch (error) {
    // Allow the user to retry after an engine or create failure. Do not reset
    // the lock on a save error: profileSync deliberately retains pending.
    submitting.current = false;
    throw error;
  }
}

export interface FirstLaunchResolveDeps {
  hasProfile: () => boolean;
  hasPending: () => boolean;
  authenticated: () => boolean;
  flush: () => Promise<void>;
  markDone: () => void;
  markLegacy: () => void;
  markLegacyDevice: () => void;
}

/** Resolve the session before looking at authenticated, but never turn a
 * missing session cache into a new-user welcome. Save errors stay local to
 * profileSync and do not replace the engine loading/error screen. */
export async function resolveFirstLaunch(deps: FirstLaunchResolveDeps): Promise<FirstLaunchStage> {
  if (!deps.hasProfile()) return "create";
  await deps.flush().catch(() => undefined);
  if (deps.authenticated()) {
    deps.markDone();
    deps.markLegacyDevice();
    return "ready";
  }
  if (deps.hasPending()) return "welcome";
  deps.markLegacy();
  deps.markLegacyDevice();
  return "ready";
}

export interface FirstLaunchChoiceDeps {
  phase: () => string;
  refresh: () => Promise<void>;
  flush: () => Promise<void>;
  markDone: () => void;
  markLegacyDevice: () => void;
}

/** Commit the choice only after the new guest save is confirmed. */
export async function finishFirstLaunchChoice(deps: FirstLaunchChoiceDeps): Promise<void> {
  if (deps.phase() === "error") await deps.refresh();
  await deps.flush();
  deps.markDone();
  deps.markLegacyDevice();
}

/** Both welcome buttons use this same initialization. The caller's guard and
 * the store check make repeat submits and StrictMode remounts idempotent. */
export function prepareFirstLaunchProfile(name: string, deps: FirstLaunchProfileDeps): void {
  if (!deps.hasProfile()) deps.createProfile(name);
  deps.startProfileSync();
}

/**
 * One-shot boot: manifest, fonts, then `loadGameData` (ruleset + tables + the
 * typed `D`), with a progress meter. On success it plays the boot BGM and
 * either hands back to the shell (`resume`) or drops into the menu; only the
 * create screen still waits on the player. A throw leaves `D` unset and lands
 * on the error stage -- `loadGameData` assigns `D` only after every piece is in.
 */
function useBootAssets(opts: {
  resume: boolean;
  onReady: () => void;
  setP: (p: number) => void;
  setStage: (s: Stage) => void;
  setError: (e: string) => void;
}): void {
  const { resume, onReady, setP, setStage, setError } = opts;
  useEffect(() => {
    let alive = true;
    onError = (msg) => {
      if (!alive) return;
      setError(msg);
      setStage("error");
    };
    loadAll((v) => alive && setP(v), resume)
      .then(async () => {
        if (!alive) return;
        playSceneBgm("boot");
        // A profile from before the choice feature is an existing player, not a
        // half-created new device. New profiles enter through create -> welcome.
        const first = await resolveFirstLaunch({
          hasProfile,
          hasPending: hasPendingFirstLaunchChoice,
          authenticated: () => profileSync.getState().session?.authenticated === true,
          flush: flushProfileSync,
          markDone: markFirstLaunchChoice,
          markLegacy: markFirstLaunchLegacyChoice,
          markLegacyDevice: markLegacyChoice,
        });
        if (first !== "ready") return setStage(first);
        // No tap gate: keep a deep route, or land on the menu. Deliberately no
        // `unlockAudio` here -- that would flip `unlocked` before a gesture and
        // the global pointerdown handler would then skip the real resume/play.
        if (!resume) navigate({ name: "menu" }, { replace: true });
        onReady();
      })
      .catch((e: Error) => {
        if (!alive) return;
        setError(String(e.message ?? e));
        setStage("error");
      });
    return () => {
      alive = false;
    };
    // Mount-only: the boot sequence runs once (its loaders are memoized).
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}

export function BootController({ resume, onReady }: { resume: boolean; onReady: () => void }) {
  useEffect(() => setBackdrop(null), []);
  const [p, setP] = useState(0);
  const [stage, setStage] = useState<Stage>("loading");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const submitting = useRef(false);
  useBootAssets({ resume, onReady, setP, setStage, setError });

  const create = async (name: string) => {
    if (submitting.current || busy) return;
    setBusy(true);
    // Profile maths lives in the engine. The create screen can show before the
    // engine is up (first run still waits in `loadAll`, but a failure here is
    // the one path that may still be pending).
    try {
      const next = await createFirstLaunchProfile(name, {
        hasProfile, createProfile: createProfileFirstLaunch, startProfileSync,
        ready: () => engineReady,
        flush: flushProfileSync,
        authenticated: () => profileSync.getState().session?.authenticated === true,
        markDone: markFirstLaunchChoice,
        markLegacyDevice: markLegacyChoice,
      }, submitting);
      if (next === "ready") finish();
      else {
        // The create submit owns the lock only until welcome is visible;
        // guest/login must acquire it independently on the next click.
        submitting.current = false;
        setStage(next);
      }
    } catch (err) {
      setError(String((err as Error).message ?? err));
      setStage("error");
    } finally {
      setBusy(false);
    }
  };

  const finish = () => {
    unlockAudio();
    if (!resume) navigate({ name: "menu" }, { replace: true });
    onReady();
  };

  const guest = async () => {
    if (submitting.current || busy) return;
    submitting.current = true;
    setBusy(true);
    try {
      // A failed initial import must be retried before the choice is durable;
      // otherwise a guest button can hide an unsaved profile forever.
      await finishFirstLaunchChoice({
        phase: () => profileSync.getState().phase,
        refresh: refreshProfileSync,
        flush: flushProfileSync,
        markDone: markFirstLaunchChoice,
        markLegacyDevice: markLegacyChoice,
      });
      finish();
    } catch {
      // profileSync publishes the save failure; stay on welcome to retry.
      submitting.current = false;
    } finally {
      setBusy(false);
    }
  };

  const beginLogin = async () => {
    if (submitting.current || busy) return;
    submitting.current = true;
    setBusy(true);
    try {
      // The guest has been created and imported above; flush any later edits
      // before OIDC leaves the page, then remember the choice before redirect.
      await finishFirstLaunchChoice({
        phase: () => profileSync.getState().phase,
        refresh: refreshProfileSync,
        flush: flushProfileSync,
        markDone: markFirstLaunchChoice,
        markLegacyDevice: markLegacyChoice,
      });
      login();
    } catch {
      // profileSync publishes the save failure; stay on the welcome to retry.
      submitting.current = false;
    } finally {
      setBusy(false);
    }
  };

  return <Boot progress={p} stage={stage} error={error} busy={busy} onCreate={create} onGuest={guest} onLogin={beginLogin} />;
}

/** Presentational splash. This component never loads data or changes routes. */
export function Boot({ progress, status, stage = "loading", error = "", busy = false, onCreate, onGuest, onLogin }: {
  progress?: number;
  status?: ReactNode;
  stage?: Stage;
  error?: string;
  busy?: boolean;
  onCreate?: (name: string) => void | Promise<void>;
  onGuest?: () => void;
  onLogin?: () => void | Promise<void>;
}) {
  const [tip] = useState(() => TIPS[Math.floor(Math.random() * TIPS.length)]);
  const [name, setName] = useState("");

  const create = async (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return toast(tr("boot.nameEmpty"));
    await onCreate?.(name.trim());
  };

  const indeterminate = progress === undefined;
  const value = progress ?? 0;
  return (
    <div className={s.boot} role="status" aria-live="polite">
      <BootArt />
      <div className={s.panel}>
        {res("BandoriUI/transition_logo") && <img className={s.logo} src={res("BandoriUI/transition_logo")} alt="" />}
        <div className={s.tip}>{tip}</div>
        <div className={s.progress + (indeterminate ? ` ${s.indeterminate}` : "")}>
          <div style={indeterminate ? undefined : { width: `${Math.round(value * 100)}%` }} />
        </div>
        <div className={stage === "error" ? s.error : s.status}>
          {stage === "loading" ? status ?? tr("boot.loading") : stage === "error" ? error : stage === "welcome" ? tr("boot.welcomeTitle") : tr("boot.needSave")}
        </div>
      </div>
      {stage === "create" && (
        <div className={s.createBack}>
          <form className={s.create} onSubmit={create}>
            <h2>{tr("boot.createTitle")}</h2>
            <p>{tr("boot.createText")}</p>
            <input className={s.input} maxLength={16} placeholder={tr("boot.namePlaceholder")} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
            <Btn kind="pink" type="submit" wide disabled={busy}>{tr("common.start")}</Btn>
          </form>
        </div>
      )}
      {stage === "welcome" && (
        <div className={s.createBack}>
          <section className={s.create} aria-labelledby="welcome-title">
            <h2 id="welcome-title">{tr("boot.welcomeTitle")}</h2>
            <p>{tr("boot.welcomeText")}</p>
            <div className={s.choices}>
              <Btn kind="pink" type="button" wide disabled={busy} onClick={() => void onLogin?.()}>{tr("boot.login")}</Btn>
              <Btn type="button" wide disabled={busy} onClick={onGuest}>{tr("boot.guestPlay")}</Btn>
            </div>
            <p className={s.welcomeHint}>{tr("boot.welcomeHint")}</p>
          </section>
        </div>
      )}
    </div>
  );
}
