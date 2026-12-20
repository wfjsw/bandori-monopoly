# UI cue prototypes

Original cues synthesized from scratch by `synth.py` (additive tones, soft band-limited noise, short pitch gestures). No third-party samples, recordings, loops or melodies are used. WAV files are masters; `encode.sh` regenerates them and the Ogg/Opus preview files.

| Cue | Intended use | Preview length |
|---|---|---|
| `tap` | ordinary button press | 0.11 s |
| `prompt` | player's attention / decision needed | 0.47 s |
| `event` | event card / neutral banner | 0.86 s |

Levels are normalized conservatively: tap peaks lower than prompt/event so dense UI clicks stay quiet. These cues are now wired as preview replacements for `webui/public/assets/audio/bandorise/{tap,prompt,event_card}.ogg` at commit `6cbe5248d`. In the real match flow, `tap.ogg` and `prompt.ogg` both loaded with HTTP 200; `event_card.ogg` was then verified through a display-only animator event (8138 B, HTTP 200). Other sound effects and BGM are unchanged.

## Menu BGM loop prototype (unwired)

`bgm_menu.py` synthesizes `bgm_menu_loop.wav` (exactly 60.000 s, 24 bars at 96 BPM,
44.1 kHz stereo) from additive tones and filtered noise only; no samples or quoted
melodies. Chord cycle Dmaj9 / Bm7 / Gmaj7 / A7sus4–A7, soft keys arpeggio, bass,
brushed noise and a sparse bell melody. Every note tail wraps modulo the buffer so
the loop point is sample-continuous; measured seam step 0.023 and no discontinuity.
`preview/bgm_menu_loop.ogg` is Opus 48 kHz stereo 96 kbps (909 KB).
Measured loudness: -17.6 LUFS integrated, -2.2 dBTP peak (current menu track
`21_enjoy.ogg`: -16.5 LUFS, -5.7 dBTP, 57.5 s).
It is **not wired** into `SCENE_TRACKS` or the manifest yet; `audio/bandoribgm/21_enjoy.ogg`
is still the original Bandori track. Listen and confirm before replacing.
