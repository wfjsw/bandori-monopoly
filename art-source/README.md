# Generated art source

This branch contains generated candidates for the non-character interface art. The original BanG Dream characters, bands, cards and Live2D assets are retained.

Generation uses `remote-magpie/codex/gpt-image-2` through the Magpie daemon on `bmdev` (`http://127.0.0.1:3425/v1`). `tools/art-generation/batch.py` supports `flex`, `submit`, `collect` and `download`. Local Magpie currently proxies `/v1/images/generations`; `/files` and `/batches` must be supported by the configured gateway for a true Batch. The local daemon alone does not currently forward those endpoints.

The final scene prompts are in `art-source/prompts/final-scene-prompts.md`. `masters/` contains original PNGs and intermediate alternatives. The WebP files under `webui/public/assets/img/scene/` are ignored extracted assets, so the selected replacements must be added explicitly with `git add -f`.

The first accepted direction is restrained warm white and pale wood, with a few muted coral and blue accents. The first background was refined for consistent wood plank perspective, less glare and less dense counter slats. The rehearsal room subsequently received a wall-panel correction.

Generation does not imply that the whole project is an original IP while BanG Dream characters, songs and logos remain.
