# UI cue prototypes

Original cues synthesized from scratch by `synth.py` (additive tones, soft band-limited noise, short pitch gestures). No third-party samples, recordings, loops or melodies are used. WAV files are masters; `encode.sh` regenerates them and the Ogg/Opus preview files.

| Cue | Intended use | Preview length |
|---|---|---|
| `tap` | ordinary button press | 0.11 s |
| `prompt` | player's attention / decision needed | 0.47 s |
| `event` | event card / neutral banner | 0.86 s |

Levels are normalized conservatively: tap peaks lower than prompt/event so dense UI clicks stay quiet. These cues are now wired as preview replacements for `webui/public/assets/audio/bandorise/{tap,prompt,event_card}.ogg` at commit `6cbe5248d`. In the real match flow, `tap.ogg` and `prompt.ogg` both loaded with HTTP 200; `event_card.ogg` was then verified through a display-only animator event (8138 B, HTTP 200). Other sound effects and BGM are unchanged.
