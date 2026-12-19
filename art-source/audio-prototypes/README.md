# UI cue prototypes

Original cues synthesized from scratch by `synth.py` (additive tones, soft band-limited noise, short pitch gestures). No third-party samples, recordings, loops or melodies are used. WAV files are masters; `encode.sh` regenerates them and the Ogg/Opus preview files.

| Cue | Intended use | Preview length |
|---|---|---|
| `tap` | ordinary button press | 0.11 s |
| `prompt` | player's attention / decision needed | 0.47 s |
| `event` | event card / neutral banner | 0.86 s |

Levels are normalized conservatively: tap peaks lower than prompt/event so dense UI clicks stay quiet. These are **prototypes only**; they are not yet wired into `webui/src/core/audio.ts` or the asset manifest, so the current game audio is unchanged.
