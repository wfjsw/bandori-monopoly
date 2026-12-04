# Dice SFX

Hand-picked replacements for the game's roll/result pair: shorter (~0.3-0.7 s)
and mixed quieter, cycled by `sfxDice` in `webui/src/core/audio.ts`. Listed in
`manifest.json` under `diceSfx`, which `tools/asset-pipe/extract.py` keeps when
it rebuilds the manifest.

Cut from these Pixabay clips (Pixabay Content License, no attribution needed):

| File | Source |
|---|---|
| `dice_roll_1.ogg` | https://pixabay.com/sound-effects/film-special-effects-070921-2d6-rolling-dice-37050/ |
| `dice_roll_2.ogg` | https://pixabay.com/sound-effects/film-special-effects-dice-roll-37917/ |
| `dice_roll_3.ogg` | https://pixabay.com/sound-effects/household-dice-sound-40081/ |
| `dice_roll_4.ogg` | https://pixabay.com/sound-effects/household-dice-throw-38476/ |
| `dice_result_1.ogg` | https://pixabay.com/sound-effects/film-special-effects-dice-142528/ |
| `dice_result_2.ogg` | https://pixabay.com/sound-effects/film-special-effects-dice-95077/ |
| `dice_result_3.ogg` | https://pixabay.com/sound-effects/film-special-effects-rolling-dice-2-102706/ |

Mono Opus 48 kHz, 48 kbit/s. Peaks were levelled to about -9 dBFS and both ends
faded, so the clips sit together and under the BGM. The extracted game audio is
gitignored; these files are force-added (`git add -f`).
