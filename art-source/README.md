# Generated art source

This branch contains generated candidates for the non-character interface art. The original BanG Dream characters, bands, cards and Live2D assets are retained.

Generation uses `remote-magpie/codex/gpt-image-2` through the Magpie daemon on `bmdev` (`http://127.0.0.1:3425/v1`). `tools/art-generation/batch.py` supports `flex`, `submit`, `collect` and `download`. Local Magpie currently proxies `/v1/images/generations`; `/files` and `/batches` must be supported by the configured gateway for a true Batch. The local daemon alone does not currently forward those endpoints.

The final scene prompts are in `art-source/prompts/final-scene-prompts.md`. `masters/` contains original PNGs and intermediate alternatives. The WebP files under `webui/public/assets/img/scene/` are ignored extracted assets, so the selected replacements must be added explicitly with `git add -f`.

The first accepted direction is restrained warm white and pale wood, with a few muted coral and blue accents. The first background was refined for consistent wood plank perspective, less glare and less dense counter slats. The rehearsal room subsequently received a wall-panel correction.

Generation does not imply that the whole project is an original IP while BanG Dream characters, songs and logos remain.

D20 roll button: the approved rounded cream/lavender die is `art-source/masters/dice_simple_20_v1.png`. The printed `20` on its central face was removed with a local mask and OpenCV inpainting into `dice_simple_20_clean_v1.png`; the side `8`, `3`, outline, colors and alpha are preserved. `dice_d20.webp` uses the cleaned version so the live roll value shown by `Ring.tsx` does not collide with a permanently printed number. The 256×256 WebP is centered to the original tile and cropped only to the alpha bounds before resize.

Validation: `DICE_PORT=5208 node /home/wfjsw/qa/dice-roll-preview.mjs` plays a solo setup, keeps the opening hand, clicks the enabled die, and records the result numeral geometry; the last run rolled 12 with `errors=[]`. `npm --prefix webui run build` also passes.


Menu icon second pass: `art-source/masters/icon-v2-source/` contains the two original generated sheets (`icons_v2.png`, `mode_icons_v2.png`) and the cropped 256×256 master icons. The cropped pair sets replace `icon_fire`, `icon_star`, `icon_coin`, `icon_medal`, `pic_story`, `pic_single` and `pic_group` at their existing manifest paths. Previous WebPs were backed up outside the tree during review. The palette is muted cream/lavender with dusty coral and blue, matching the accepted rounded d20. Page checks: `node /home/wfjsw/qa/generated-art-preview.mjs` at 1600×900, 844×390 and 390×844 reports `errors=[]`; production build passed. Not deployed.


Brand decorations: Jianshu kept the original game wordmark (`logo_game.webp` restored byte-for-byte) and accepted the refined `deco_star_stripes.webp` and `badge_new.webp`. Masters are in `art-source/masters/brand-v2/`. The menu hides Story mode temporarily (`SHOW_STORY = false`) and stretches Solo to the same full height as Online.
