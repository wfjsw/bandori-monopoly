// BGM (per scene, cross-faded), sound effects and voice lines (BgmPlayer / Sfx).

import { diceSfx, res } from "./assets";
import { settings } from "./store";

const SCENE_TRACKS: Record<string, string> = {
  boot: "21_Enjoy",
  menu: "21_Enjoy",
  lobby: "20_LiveLobby",
  select: "23_BeforeLive",
  board: "12_Odekake",
  gallery: "04_Nobiri",
  deck: "21_Enjoy",
};
const FADE_MS = 800;

// One AudioContext serves BGM, sfx and voice, and every clip is decoded once and
// replayed as a buffer source. Nothing is an <audio>/<video> element, so nothing
// can drag the page onto the "playback" audio session behind our back.
let ac: AudioContext | null = null;

function ctx(): AudioContext | null {
  if (!ac) {
    try {
      ac = new AudioContext();
    } catch {
      return null;
    }
    setSession(BASE_SESSION);
    // iOS suspends the context on backgrounding and on interruptions; a
    // returning tab resumes it without waiting for a gesture.
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible" && ac && ac.state !== "running" && ac.state !== "closed") void ac.resume();
    });
  }
  return ac;
}

// --- Audio session ---------------------------------------------------------
// The page sits on "ambient" (mixable, follows the ringer switch), and sfx and
// voice bump it to "transient" while they sound: short one-shot audio that
// mixes on top instead of taking the page over. Both are short-form, mixable
// types -- no lockscreen media card and no interruption of whatever else the
// phone is playing. (WebKit maps both to AVAudioSessionCategoryAmbient, so this
// split is about intent and other engines, not about the switch: on iOS both
// are silenced by it. Only "playback" is heard through a silenced phone.)
// Safari-only -- Chrome and Android have no Audio Session API, and their Web
// Audio already plays on the media stream, which the ringer switch does not
// touch.
type SessionType = "auto" | "playback" | "transient" | "transient-solo" | "ambient" | "play-and-record";

const BASE_SESSION: SessionType = "ambient";
/** What sfx and voice hold the page on; "transient" is the spec's "ping" type. */
const HOLD_SESSION: SessionType = "transient";
/** Keep the page on the held type this long after the last sfx/voice ends. */
const RELEASE_MS = 400;

function setSession(type: SessionType): void {
  const session = (navigator as Navigator & { audioSession?: { type: SessionType } }).audioSession;
  if (!session || session.type === type) return;
  try {
    session.type = type;
  } catch {
    // No page context (`type` throws InvalidStateError).
  }
}

let audible = 0;
let releaseTimer = 0;

function holdAudible(): void {
  if (releaseTimer) {
    clearTimeout(releaseTimer);
    releaseTimer = 0;
  }
  if (audible++ === 0) setSession(HOLD_SESSION);
}

function releaseAudible(): void {
  if (audible === 0) return;
  if (--audible > 0) return;
  releaseTimer = window.setTimeout(() => {
    releaseTimer = 0;
    if (audible === 0) setSession(BASE_SESSION);
  }, RELEASE_MS);
}

type Bgm = { track: string; gain: GainNode; source: AudioBufferSourceNode; level: number; started: boolean; fade: number };

let current: Bgm | null = null;
let pending: string | null = null;
let seq = 0;
let unlocked = false;

// Sfx and voice play over a persistent BGM and never touch its level: the BGM
// stays at the volume the player set while they sound.
/** Session state, for DevTools on a handset where the switch cannot be read. */
(window as unknown as Record<string, unknown>).__bgmDbg = () => ({ audible, level: current?.level ?? null });

/**
 * Browsers block audio until the first user gesture; every later gesture also
 * resumes a context suspended by an interruption or by backgrounding.
 */
export function unlockAudio(): void {
  const c = ctx();
  if (c && c.state !== "running" && c.state !== "closed") void c.resume();
  if (unlocked) return;
  unlocked = true;
  if (current) startBgm(current);
}

function startBgm(b: Bgm): void {
  if (b.started) return;
  b.started = true;
  b.source.start();
  fadeTo(b, b.level, FADE_MS);
}

/** Fades a Bgm's gain; a newer fade (or `applyVolumes`) supersedes this one. */
function fadeTo(b: Bgm, to: number, ms: number, then?: () => void): void {
  const mine = ++b.fade;
  const from = b.gain.gain.value;
  const start = performance.now();
  const step = (t: number) => {
    if (mine !== b.fade) return;
    const k = Math.min(1, (t - start) / ms);
    b.gain.gain.value = from + (to - from) * k;
    if (k < 1) requestAnimationFrame(step);
    else then?.();
  };
  requestAnimationFrame(step);
}

function stopBgm(b: Bgm): void {
  // `stop()` throws InvalidStateError on a source that never started.
  if (!b.started) {
    b.gain.disconnect();
    return;
  }
  fadeTo(b, 0, FADE_MS, () => {
    b.source.stop();
    b.gain.disconnect();
  });
}

function startNewBgm(track: string, buf: AudioBuffer): void {
  const c = ctx();
  if (!c) return;
  const old = current;
  const gain = c.createGain();
  gain.gain.value = 0;
  gain.connect(c.destination);
  const source = c.createBufferSource();
  source.buffer = buf;
  source.loop = true;
  source.connect(gain);
  const b: Bgm = { track, gain, source, level: settings().bgm / 10, started: false, fade: 0 };
  current = b;
  if (old) stopBgm(old);
  if (unlocked) startBgm(b);
}

function stopBgmNow(): void {
  const b = current;
  if (!b) return;
  current = null;
  stopBgm(b);
}

export function playSceneBgm(scene: string): void {
  const track = SCENE_TRACKS[scene];
  if (!track) {
    seq++;
    pending = null;
    return stopBgmNow();
  }
  if (track === pending) return;
  if (track === current?.track) {
    // Back to what is already playing: cancel a load for the track we left.
    seq++;
    pending = null;
    return;
  }
  const src = res(`BandoriBGM/${track}`);
  if (!src || !ctx()) {
    seq++;
    pending = null;
    return stopBgmNow();
  }
  const mine = ++seq;
  pending = track;
  void bgmBuffer(src).then((buf) => {
    if (mine !== seq) return; // superseded by a newer scene
    pending = null;
    if (buf) startNewBgm(track, buf);
  });
}

export function applyVolumes(): void {
  if (!current) return;
  current.level = settings().bgm / 10;
  current.fade++; // drop a fade still running, so it cannot overwrite this
  current.gain.gain.value = current.level;
}

const FETCH_TIMEOUT_MS = 15_000;

/** Fetch and decode a clip; `null` on any failure, including a stalled fetch. */
function fetchDecode(src: string): Promise<AudioBuffer | null> {
  const c = ctx();
  if (!c) return Promise.resolve(null);
  const timeout = (AbortSignal as { timeout?: (ms: number) => AbortSignal }).timeout;
  return fetch(src, { signal: timeout?.(FETCH_TIMEOUT_MS) })
    .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(String(r.status)))))
    .then((data) => c.decodeAudioData(data))
    .catch(() => null);
}

// Decoded BGM is far bigger than an sfx clip (a whole track of PCM), so only
// the few most recent tracks are kept; a playing source holds its own buffer.
const BGM_CACHE = 3;
const bgmBuffers = new Map<string, AudioBuffer>();
const bgmLoads = new Map<string, Promise<AudioBuffer | null>>();

function bgmBuffer(src: string): Promise<AudioBuffer | null> {
  const hit = bgmBuffers.get(src);
  if (hit) {
    bgmBuffers.delete(src); // re-insert: recent tracks are evicted first
    bgmBuffers.set(src, hit);
    return Promise.resolve(hit);
  }
  const loading = bgmLoads.get(src);
  if (loading) return loading;
  const p = fetchDecode(src)
    .then((buf) => {
      if (!buf) return null;
      bgmBuffers.set(src, buf);
      // Evict the oldest entries, but never the one just loaded or the track
      // that is playing (its source would hold it anyway; re-decoding is the
      // cost of getting this wrong).
      const playing = current ? `BandoriBGM/${current.track}` : null;
      for (const key of bgmBuffers.keys()) {
        if (bgmBuffers.size <= BGM_CACHE) break;
        if (key !== src && key !== playing) bgmBuffers.delete(key);
      }
      return buf;
    })
    .finally(() => bgmLoads.delete(src));
  bgmLoads.set(src, p);
  return p;
}

const lastPlayed = new Map<string, number>();

// Sfx and voice clips are small, so they stay decoded for the whole session.
const clips = new Map<string, Promise<AudioBuffer | null>>();

function clipBuffer(src: string): Promise<AudioBuffer | null> {
  let p = clips.get(src);
  if (!p) {
    p = fetchDecode(src).then((buf) => {
      if (!buf) clips.delete(src); // allow a retry on the next play
      return buf;
    });
    clips.set(src, p);
  }
  return p;
}

function playBuffer(buf: AudioBuffer, volume: number, dest?: AudioNode): AudioBufferSourceNode | null {
  const c = ctx();
  if (!c) return null;
  const node = c.createBufferSource();
  node.buffer = buf;
  const g = c.createGain();
  g.gain.value = volume;
  node.connect(g).connect(dest ?? c.destination);
  holdAudible();
  node.onended = () => {
    g.disconnect();
    releaseAudible();
  };
  node.start();
  return node;
}

/** Play a one-shot effect; the same name is rate-limited by `minGapMs`. */
export function sfx(name: string, minGapMs = 60): void {
  const level = settings().se;
  if (level <= 0 || !unlocked) return;
  const t = performance.now();
  if (t - (lastPlayed.get(name) ?? -1e9) < minGapMs) return;
  lastPlayed.set(name, t);
  const src = res(`BandoriSE/${name}`);
  if (!src) return;
  void clipBuffer(src).then((buf) => {
    if (buf) playBuffer(buf, level / 10);
  });
}

// The game ships one loud 1.2s roll and one 1.3s result; these hand-picked
// clips are shorter and sit under the general SE level, so repeated rolls stay
// background. Each call takes the next clip of its kind (see assets/diceSfx).
const DICE_VOLUME = 0.75;
const diceNext = { roll: 0, result: 0 };

/** A short, quiet dice clip; `kind` has its own rotation. */
export function sfxDice(kind: "roll" | "result", minGapMs = 60): void {
  const level = settings().se;
  if (level <= 0 || !unlocked) return;
  const list = diceSfx(kind);
  if (list.length === 0) return sfx(kind === "roll" ? "dice_roll" : "dice_result", minGapMs);
  const slot = diceNext[kind]++ % list.length;
  const name = `dice_${kind}_${slot}`;
  const t = performance.now();
  if (t - (lastPlayed.get(name) ?? -1e9) < minGapMs) return;
  lastPlayed.set(name, t);
  void clipBuffer(list[slot]).then((buf) => {
    if (buf) playBuffer(buf, (level / 10) * DICE_VOLUME);
  });
}

// Voice lines pass through an AnalyserNode and the smoothing lives here so the
// model just reads one value per frame.

let voice: AudioBufferSourceNode | null = null;
let latestVoice: symbol | null = null;
let analyser: AnalyserNode | null = null;
let tapBuf: Float32Array<ArrayBuffer> | null = null;
let mouth = 0;
let forcedMouth = -1;

function voiceAnalyser(c: AudioContext): AnalyserNode {
  if (!analyser) {
    analyser = c.createAnalyser();
    analyser.fftSize = 512;
    analyser.connect(c.destination);
    tapBuf = new Float32Array(analyser.fftSize);
  }
  return analyser;
}

/** A character voice line (`BandoriVoice/<cnId>/<voice>`). */
export function playVoice(cnId: string, line: string): void {
  const src = res(`BandoriVoice/${cnId}/${line}`);
  const c = ctx();
  if (!src || !unlocked || !c) return;
  try {
    voice?.stop();
  } catch {
    // already stopped
  }
  voice = null;
  const token = (latestVoice = Symbol());
  void clipBuffer(src).then((buf) => {
    if (!buf || latestVoice !== token) return; // superseded by a newer line
    const node = playBuffer(buf, settings().voice / 10, voiceAnalyser(c));
    if (!node) return;
    voice = node;
    node.addEventListener("ended", () => {
      if (voice === node) voice = null;
    });
  });
}

/** Raw RMS of the playing voice line, clamped to `[0,1]` (0 when silent). */
export function voiceLevel(): number {
  if (!analyser || !tapBuf || !voice) return 0;
  analyser.getFloatTimeDomainData(tapBuf);
  let sum = 0;
  for (let i = 0; i < tapBuf.length; i++) sum += tapBuf[i] * tapBuf[i];
  return Math.min(1, Math.sqrt(sum / tapBuf.length) * 7);
}

/** Hold the mouth at a fixed opening (`<0` releases, matching `forcedMouthOpen`). */
export function forceMouth(open: number): void {
  forcedMouth = open;
}

/**
 * `UpdateLipSync` per frame: returns the `PARAM_MOUTH_OPEN_Y` value, or
 * `undefined` when the mouth should not be written (the game only sets the
 * param once it opens past 0.02).
 */
export function mouthOpen(): number | undefined {
  const target = voiceLevel();
  mouth += (target - mouth) * (target > mouth ? 0.6 : 0.3);
  if (forcedMouth >= 0) mouth = forcedMouth;
  return mouth > 0.02 ? mouth : undefined;
}
