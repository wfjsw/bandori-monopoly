# Display-name and M2 QA handoff

Evidence: `/home/wfjsw/qa/login-display-name-20261218T211413Z` on bmdev.
28 focused Vitest checks and the upstream v4.22.1 standalone build passed.
Chromium: one visible display-name input; multi-word display-name registration
and password continuation; exact BFF name after callback; old-account login kept
account id `141133fcb42bc16fb4b20896`; no page errors. The v2 User API query
shows the four profile fields equal to the entered name and unique email
username. `user-profile.json`, `browser-results.json`, screenshots and build
logs have no QA passwords; two `*-private.json` files contain the test login.
No uniqueness or account_id schema change. Full backup
`20261218T211413Z`, all SHA256 entries valid. Rollback and deployment details
are in `/home/monopoly/bm-production/RUNBOOK.md` (copy appended here).
Independent QA/security remains a separate owner acceptance step.
