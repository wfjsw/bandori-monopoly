# Bandori Monopoly production operations

Updated: 2026-12-18. This is a **no-migration** deployment. Old guest accounts,
names, profile tokens and game data are not promised. Initial full application
backup is in `backups/20261218T051408Z`; Zitadel fresh-instance backups are in
`backups/20261218T095900Z` and `backups/daily/`.

## Public origins and services

- App: `https://bm.piggy.link`
- OIDC issuer: `https://bmauth.piggy.link`
- OIDC callback: `https://bm.piggy.link/api/auth/oidc/callback`
- Zitadel console: `https://auth.piggy.link/ui/console`
- Existing game: loopback `127.0.0.1:8081` (unchanged `monopoly.service`)
- Profile BFF + static React: loopback `127.0.0.1:8082`
- Zitadel API/console: loopback `127.0.0.1:8080`
- Zitadel Login v2: loopback `127.0.0.1:3000`
- Dedicated Zitadel PostgreSQL 17.4: loopback `127.0.0.1:55433`
- Existing Valkey: loopback `127.0.0.1:6379`, existing RDB snapshots; AOF is
  currently off, so its RPO is not zero. Redis is not the Zitadel database.

All four production identity/application services are enabled systemd **user**
units owned by `monopolyd`: `bm-postgres.service`, `bm-zitadel.service`,
`bm-zitadel-login.service`, `bm-profile.service`. `monopolyd` has lingering
enabled. Use the existing controlled helper:

```sh
sudo -n /usr/local/bin/monopoly-systemctl status bm-postgres.service bm-zitadel.service bm-zitadel-login.service bm-profile.service
sudo -n /usr/local/bin/monopoly-systemctl restart bm-profile.service bm-zitadel-login.service bm-zitadel.service bm-postgres.service
sudo -n /usr/local/bin/monopoly-systemctl logs bm-profile.service 100
```

Do not edit or restart the unrelated PostgreSQL on 55432 or development server
8090. Nginx changes require:

```sh
sudo -n /usr/sbin/nginx -t && sudo -n /usr/bin/systemctl reload nginx
```

## Data and secrets

- Zitadel DB: `/home/monopoly/bm-production/postgres-live` (owned by
  `monopolyd`, required PostgreSQL 0700/0750 permissions).
- Profile accounts, identity links, local sessions and login transactions:
  `/home/monopoly/bm-production/profile/data`.
- Master key, DB passwords, OIDC client secret, PATs, origin private key:
  `/home/monopoly/bm-production/secrets`. These files are not Git content.
- Runtime Zitadel 4.22.1 and matching Login 4.22.1 checksums are recorded in
  `zitadel-checksums-v4.22.1.txt` and the release asset SHA256 in the handoff.
- The runtime does not depend on Podman; Podman/LXC namespace experiments are
  not production data. Native binaries and persistent directories are used.

## Backup and restore

Run `/home/monopoly/bm-production/backup-production.sh`. It writes a new
`backups/daily/<UTC>` directory with a custom-format Zitadel dump, PostgreSQL
globals, profile data, configs, secrets and Nginx files, plus SHA256SUMS.
The latest pointer is `backups/LATEST-DAILY`. Keep secrets readable only by the
small `monopoly` group; do not commit them.

Restore to a **new** database first, not production:

```sh
P=/home/monopoly/bm-production/postgres-runtime/bin
$P/createdb -h /tmp -p 55433 -U postgres zitadel_restore_check
$P/pg_restore -h /tmp -p 55433 -U postgres -d zitadel_restore_check --clean --if-exists /home/monopoly/bm-production/backups/daily/<STAMP>/zitadel.dump
$P/psql -h /tmp -p 55433 -U postgres -d zitadel_restore_check -c 'select count(*) from projections.users14;'
$P/dropdb -h /tmp -p 55433 -U postgres zitadel_restore_check
```

Verified 2026-12-18: restored 3 users and 5 applications. Production restore
should stop Zitadel, create a fresh DB with the same name, `pg_restore`, then
restart `bm-zitadel.service`. Keep the masterkey and DB secrets with the dump;
without the masterkey encrypted IdP fields are not recoverable.

## Reset/no-migration policy

No migration is performed. Old local guest names/tokens can be forgotten. A
full reset must first run the backup script, then stop the application and
Zitadel, move (not blindly `rm`) `profile/data` and `postgres-live` to a
timestamped directory, recreate the PostgreSQL database through the existing
bootstrap path, and restart. Do not delete unrelated `/home/monopoly` worktrees,
`autoresearch.sh`, `memory`, or the 55432/8090 services. Resetting removes new
OIDC account links and local app sessions unless the backup is restored.

## Administrator

The human Zitadel admin is `jianshu@bandori-monopoly.bmauth.piggy.link`.
The current strong password is stored only in
`secrets/zitadel-admin-current-password` (not printed here). The
`admin-machine` and `login-client` PATs are in the same secret directory.
No masterkey is printed in the handoff or process arguments.

## Known validation boundary

Real browser OIDC login/callback, CSRF session view, refresh rotation, revoke
and local logout were verified. Game health remains HTTP 200. Detailed UI
smoke, second-browser cloud-profile conflict UX and game authorization (M2)
remain separate tasks; game bearer and profile cookie are not the same token.

## Final verified revision (2026-12-18 11:05 UTC)

- Application commit: `a077e1bbbd710403f196ce6e079304415c688dcc`, branch
  `feat/production-profile-oidc`, ahead of `origin/master` by two commits,
  **not pushed** as of this handoff. Production BFF binary matches this build.
- Independent QA: M0 and M1 passed. Two real browsers map to one OIDC account;
  cloud profile import/update, second-browser 409 conflict/retry, CSRF, refresh
  rotation and logout passed. M2 game account-seat authorization is **not yet
  accepted**: game smoke used the classic name/opaque bearer path.
- Independent security: no new high-severity blocker after fixes. Legacy name
  takeover, OIDC cookie profile access/CSRF, object import, azp and backup
  integrity fixes verified.
- Latest verified backup: `backups/daily/20261218T110031Z`; all 30 manifest
  entries pass SHA256, including `valkey-dump.rdb` (59,820 bytes). The backup
  script is outside the application Git commit. RDB restore was checked by
  format/header and transfer log; perform an isolated Valkey restore before a
  disaster recovery drill. Historical failed Redis backups are not silently
  considered complete.
- Test users: initial human administrator plus QA-created user
  `404492286546675466`. They are disposable test identities, not migration
  guarantees. Do not delete the production administrator PATs.

### Accepted residual risks / next implementation work

1. Local BFF sessions last seven days. IdP global logout, disablement or
   password change is not guaranteed to invalidate a BFF session immediately.
   `idp_session_id` is currently unset and back-channel logout is not enabled.
2. `accounts.json` and `identity-links.json` each use atomic rename, but there
   is no cross-file transaction. A crash between writes can strand an account;
   add transactional storage/repair before stronger M2 guarantees.
3. The configured 15-second OIDC HTTP timeout is not yet used by the actual
   discovery/code/refresh/revoke client; responses also lack an independent
   body limit. Add shared timeout client and size limits.
4. Concurrent refresh can produce recoverable 401 responses; add per-session
   single-flight/retry coordination.
5. Legacy `bm_profile` cookie remains for compatibility and lacks `Secure`;
   the classic legacy token is separate from OIDC and is not globally revoked
   by OIDC logout. HTTPS/HSTS is expected; legacy cookie Secure/HTTP redirect
   should be tightened in the next release.
6. Login transactions are TTL-limited but have no absolute count/rate cap.
   A name-only legacy sign-in can update metadata before an OIDC-linked account
   rejects the unauthenticated request with 401.
7. QA did not separately capture a full real callback replay, did not exercise
   an interactive conflict chooser, and did not run a complete solo/game E2E.
   M2 requires separate account-seat, reconnect and token-boundary tests.

## bmauth, guest and account UX deployment (2026-12-18 15:22 UTC)

Application commits `66c6856640aab0451fa7c84b4ff96550b04b828d` and
`2db5e311e58ad79aaf32d1655b8a1ce44716a381` are pushed on
`feat/production-profile-oidc`. Deployed BFF/static content includes both.

### Issuer migration and rollback

The pre-change backup is `backups/daily/20261218T150435Z`; its full manifest
passed SHA256. `profile/bin/profile-server.pre-bmauth-20261218T1511Z` is the
previous binary and `/etc/nginx/sites-available/auth.piggy.link.pre-bmauth` is
the previous Nginx file. The issuer was changed with Zitadel 4.22.1 `setup`,
not by assuming that a config-only restart migrates instance domains.
`config/zitadel.yaml` is `ExternalDomain: bmauth.piggy.link`; instance domains
now include bmauth and its generated subdomain. `login-start.sh` uses
`Host:bmauth.piggy.link`, and `profile-start.sh` uses
`BM_OIDC_ISSUER=https://bmauth.piggy.link` and unchanged application callback
`https://bm.piggy.link/api/auth/oidc/callback`.

`https://bmauth.piggy.link/.well-known/openid-configuration`, its token and
authorization endpoints all use bmauth. BFF new logins accept that exact issuer.
The two pre-existing application identity links were changed from auth to
bmauth in `profile/data/identity-links.json` (backup beside the file and in the
full backup), preventing second accounts. Existing BFF local sessions are not
reissued. Old-issuer IdP tokens remain readable by Zitadel through the retained
legacy auth route; this is a compatibility route, not a second issuer in the
BFF. Keep it temporarily; removing it will make old-issuer token validation
fail unless a separate legacy-validator configuration is added. A blanket HTTP
redirect must not change POST token/revocation semantics (use 307/308 if added).

Cloudflare: bmauth is an AAAA record for `2a01:4f8:2b03:fd07::1:7`, proxied;
record id `4982ec895d292b840e7b3adcbee080a9`. A proxied public-IPv4 helper A record
`157.90.9.72`, id `9284c66cf7d88f525f7a1ac917f0878e`, was added during DNS
recovery; it is not a direct-to-origin A record. `bmauth-origin.piggy.link` is a DNS-only AAAA helper. Origin CA cert
id `598050474920543365507323526448597864563210078936` covers both bmauth and
auth and expires 2041-12-14. The certificate/key are in `secrets/bmauth-origin.*`.
Nginx has a new bmauth server plus the auth compatibility server. Nginx test
and reload passed. The backup script now saves both server files.

`BM_OIDC_API_ORIGIN=https://127.0.0.1` in `profile-start.sh` pins the BFF HTTP
client's bmauth host to loopback Nginx, accepting the Origin CA on this
internal connection only. It does not change public discovery, issuer, browser
redirect or token signature. This also made the existing 15-second OIDC HTTP
client effective for discovery/code exchange/refresh/revoke. Do not replace it
with an issuer override or disable public TLS verification.

### Guest behavior and security boundary

- Main-menu `AccountEntry` creates a server guest only after the local profile
  exists; login remains optional. The same modal shows account state and local
  logout. Local solo IndexedDB is separate from the server guest.
- Guest cookies are random 256-bit server-side sessions, HttpOnly Secure
  SameSite=Lax Path=/ with no browser expiry; 30-day idle TTL, last-used
  renewal, startup and hourly cleanup. Cleanup touches neither logged-in
  accounts nor IndexedDB. Name-only legacy sessions remain distinct.
- Mutations need CSRF. Cookie theft impersonates the guest; a client account id
  alone never grants access. New devices get separate guests until OIDC login.
  Login binds the new IdP subject to the authenticated guest, or imports the
  guest profile into an existing empty account. Existing nonempty account
  profile wins; the old guest remains for recovery.
- The portrait-return button was introduced by 53acb59c, not arbitrarily
  attributed to another change. Its rendering, CSS, translation keys and unused
  `clearForced` import were removed; opt-in forced landscape remains.

### Reproducible validation / QA

Focused checks: `cargo test -p profile-server` (16 integration tests plus
session/OIDC unit tests), `npm run typecheck`, frontend
`node --test src/net/oidc.test.ts src/app/installHint.test.ts src/app/stageBox.test.ts`,
`npm run build`, `cargo build --release -p profile-server`, and `git diff --check`.
No full slow Rust ruleset test suite was run. Independent QA/security signoff
is still required.

Real managed-browser smoke created local profile `QA Guest`, displayed the
main-menu guest/login entry and server-guest modal, and clicked login. Hosted
Login 2 returned HTTP 200. bmdev and the browser-host DNS initially had an empty
bmauth response, so the complete interactive callback still needs QA after DNS
propagation. The BFF itself has a loopback workaround and returns HTTP 303 to
bmauth authorization.

Disposable test accounts can be created through the visible Register/Create
account flow on `https://bmauth.piggy.link/ui/v2/login`; use a unique test name
and retain credentials only in the QA secret store. The existing QA subject
`404492286546675466` is available if its QA credentials are retained. Do not
use or delete the human admin PATs. The admin login name remains
`jianshu@bandori-monopoly.bmauth.piggy.link`; the login identifier suffix is
not an email-delivery promise.

For guest API QA, `curl -c /tmp/guest -X POST https://bm.piggy.link/api/auth/guest`,
save the JSON CSRF/account, then `curl -b /tmp/guest https://bm.piggy.link/api/auth/session`.
Check Set-Cookie has no Max-Age/Expires. A profile PUT requires
`X-CSRF-Token`. Logout is `POST /api/auth/guest/logout` with that header; guest
state is retained server-side, the session revoked, and a new guest is created
on the next call. Public verification: app health 200, guest 200, login 303 to
bmauth, bmauth discovery issuer bmauth, legacy auth compatibility discovery
issuer auth, and hosted Login 200.

`bm-backup.timer` is enabled with `Persistent=true`, daily 03:15 UTC. The guest
cleanup is inside `bm-profile.service`, not a separate systemd timer. All four
identity/application units are enabled and running. No changes to main checkout
`autoresearch.sh`, other worktrees, 8090 or unrelated PostgreSQL 55432.

## Guest TTL and cleanup fixes (2026-12-18 15:39 UTC)

Application commit `d6b1782d` (`fix(profile): align guest expiry and upload
cleanup`) is committed and pushed on `feat/production-profile-oidc`. The
production BFF binary is the release build from that worktree and has SHA256
`ea51d0cf98369a82078cf0e25814dbf3fcb769ce0a664bbae5eac082f8f22496`.
Only `bm-profile.service` was restarted; the existing game, development 8090
and unrelated PostgreSQL 55432 were not restarted or edited.

- Existing guest cookies now renew both session and account idle expiry through
  the shared local-session path, including `GET /api/auth/session` and
  `GET /api/profile`. The cookie remains browser-session scoped and the server
  guest TTL remains 30 days. Writes are hourly. A session write failure returns
  an error and rolls back the in-memory expiry; an account write failure also
  rolls back, so retries renew the two files without creating a new guest.
- Expired guest-owned upload directories, upload index entries and accounts
  are removed. OIDC/legacy accounts and uploads are retained. Cleanup removes
  bytes before `uploads.json`, then `accounts.json`; each memory mutation is
  rolled back on a write failure. Missing bytes are accepted on retry, so an
  interrupted cleanup does not leave a file orphan after account deletion.
  The files are still not one cross-file transaction; an upload index written
  before a failed account write leaves an index entry with a deleted directory,
  which the next cleanup removes.
- The focused suite is 20 integration tests plus two unit tests. Real local
  HTTP tests advance the clock through 29/58 days and expiry, verify existing
  cookie GETs, cleanup, guest upload deletion, OIDC preservation, session and
  cleanup write failures. `cargo test -p profile-server`, `cargo clippy -p
  profile-server --all-targets`, `cargo build --release -p profile-server` and
  `git diff --check` passed. No full slow Rust ruleset suite was run. Clippy
  reports only the pre-existing five warnings; `--no-deps -D warnings` is not
  yet a clean gate.
- Production self-smoke (not independent QA) created a disposable guest, made
  three consecutive cookie-authenticated GETs, wrote/read a profile with CSRF,
  logged out, and confirmed the anonymous session response. The cookie remains
  Secure with no Max-Age/Expires. Existing two identity links remain intact.
  Local and public profile health and game health are HTTP 200; all four
  identity/application services plus `monopoly.service` are active. The three
  earlier smoke guests from incomplete cookie-client runs are disposable and
  will be removed by normal guest TTL cleanup.

Pre-deploy full backup: `backups/daily/20261218T153902Z`; every SHA256 manifest
entry passed. Rollback binary:
`profile/bin/profile-server.pre-guest-ttl-20261218T153907Z`, SHA256
`c66215f026319ffb462a76f9ce0936b6253e599fad76003c3e384594379b8bfb`.
For rollback, stop only `bm-profile.service`, restore that binary atomically,
start it and repeat health/guest smoke. This does not undo accounts legitimately
created or expired since deployment; restore profile data separately only if
required. Independent Reviewer/QA re-review is still required; maintainer
self-tests are not independent QA signoff.

## Login loop and CSRF preflight security fixes (2026-12-18 15:54 UTC)

Application commit `d3296c37f5166e152977e39fa1b3368249a4511b`
(`fix(profile): allow CSRF header in CORS preflight`) is committed and pushed on
`feat/production-profile-oidc`. The production BFF binary was built from that
worktree and has SHA256
`30b8fcb82a177220624047f1d115af3ec4a7f46bc7b630e9dd25e268d5f0702d`.
Only `bm-profile.service` was restarted; Login v2, Zitadel, PostgreSQL and the
existing game were left running. Nginx was tested and reloaded, not restarted.

- Both `bmauth.piggy.link` and the retained `auth.piggy.link` compatibility
  server now proxy the exact `/ui/v2/login` path directly to Login v2 using the
  same forwarding headers as `/ui/v2/login/`. The Next trailing-slash 308 still
  runs in the other direction, so there is no redirect loop. No other IdP/API
  route changed. POST to the slashed path remains a 308, preserving its method.
- `CorsLayer` now explicitly allows `x-csrf-token` in addition to authorization
  and content-type. CORS does not replace CSRF: the existing server-side session
  token comparison remains required on cookie-authenticated mutations.
- The new real-HTTP regression sends OPTIONS with
  `Access-Control-Request-Headers: x-csrf-token`, checks the allow header, then
  proves missing and incorrect tokens return 403 and the correct token returns
  200. It failed before the source change because only authorization and
  content-type were allowed.

Maintainer verification, not independent QA/security signoff:
`cargo test -p profile-server` passed 21 integration tests and two unit tests;
the four focused frontend files passed 27 tests; `npm run typecheck`,
`cargo build --release -p profile-server` and `git diff --check` passed. No full
slow Rust ruleset suite was run. Public and loopback `curl -L` both returned 200
for `https://bmauth.piggy.link/` and `/ui/v2/login`; the latter followed zero
redirects. Public OAuth started with BFF 303, Zitadel authorize 302 to
`/ui/v2/login/login?authRequest=…`, and finished 200 at
`/ui/v2/login/loginname?requestId=…` on both public and loopback paths. Legacy
`auth` discovery returned 200. Public preflight returned 200 with
`Access-Control-Allow-Headers: authorization,content-type,x-csrf-token`; a
fresh disposable guest returned 403/403/200 for missing/wrong/valid CSRF and
logged out with 200. Public app/game health and all five relevant services were
200/active after deployment.

The full pre-deploy backup is `backups/daily/20261218T155115Z`; all 34 manifest
entries passed SHA256. The earlier configuration backup
`backups/security-fixes-20261218T154919Z` contains both original Nginx files and
the previous BFF binary. Adjacent Nginx rollback copies use suffix
`.pre-login-loop-20261218T154919Z`. The immediate rollback binary is
`profile/bin/profile-server.pre-login-csrf-20261218T155337Z`, SHA256
`ea51d0cf98369a82078cf0e25814dbf3fcb769ce0a664bbae5eac082f8f22496`.
For rollback, restore the two Nginx files or their adjacent copies, test/reload
Nginx, stop only `bm-profile.service`, atomically restore that binary and start
it, then repeat public health, OAuth and CSRF smoke. Restoring the BFF alone
rolls back CORS, not the Nginx routing change.

Remaining low-priority items are unchanged: response body limits (the shared
OIDC HTTP timeout is already configured), an explicit CA for the loopback API
origin instead of accepting the Origin CA there, cross-file transactional
storage, and IdP global/back-channel logout. These were recorded rather than
expanded into this focused patch. Independent Reviewer/QA/Security re-review is
still required; this handoff makes no independent signoff claim.

## Unified account menu and player-save UX (2026-12-18 17:30 UTC)

Application commits `4a4a6474e28c11060c28b71c662853ab7281a12b`
(`feat(profile): unify account menu and player saves`) and
`625d53012c920c435b45959ec520fdf227299d0f` (`fix(profile): space
logged-in account label`), `5ae4878f049181fd0a181124b6c8fd002fd76cb5`
(`fix(profile): expose retained account save after login`) and final head
`4ecf194a7924563b6cd815ec69b2ecfdc9d0c6fd` (`fix(profile): read retained
account save from login`) are committed and pushed
on `feat/production-profile-oidc`, based on `d3296c37`. The deployed profile
static site is the `webui/dist` build from that exact head; its index is
`static/js/index.40c0245150.js`. This is a **frontend-only** deployment: the
BFF remains the d3296c37 binary with SHA256
`30b8fcb82a177220624047f1d115af3ec4a7f46bc7b630e9dd25e268d5f0702d`.
No service restart or Nginx configuration edit was needed.

### Final UX and save behavior

- The separate main-menu `AccountEntry` pill is gone. Every ordinary `TopBar`
  hamburger opens the same account menu and retains its translated accessible
  label. Settings no longer repeats the entire account panel.
- The menu shows the local player name, level and EXP, then the account/save
  panel, then Home, Lobby and Gallery. The technical player ID and long stats
  line were removed from this popup; full stats remain in Match history.
  Solo, online, history, replay, settings, rules, deck and gallery tiles on the
  main menu were not removed. Gallery is intentionally still present both as a
  main-menu tile and a hamburger shortcut.
- Guest, logged-in, save and logout state are in one panel, not nested account
  modals. Guest accounts can explicitly save locally before optional login.
  Existing account saves use the existing base-revision PUT. A 409 refreshes
  the account save and asks the player to check before saving again; this does
  not add automatic background synchronization.
- Restore is now an explicit player action with a replacement confirmation.
  It writes the fetched account profile to the existing local profile store;
  local saves survive logout. Login itself still does not implicitly replace a
  local save. The M2 game account-seat/token boundary is unchanged.
- Account/menu copy uses Local save / Account save in English and
  本地存档 / 账号存档 in Chinese. Login is “登录并保存存档” / “Log in & save”.
  IndexedDB, server guest, identity provider, cookie, account-id takeover,
  cloud, session and other implementation words are out of this player flow;
  network errors remain useful and all Account UI strings use i18n.

### Verification (maintainer smoke, not independent QA)

`npm run typecheck`, `npm run build`, `git diff --check`, and
`node --experimental-transform-types --test src/scenes/menu/Account.test.ts
src/net/oidc.test.ts src/app/installHint.test.ts src/app/stageBox.test.ts`
passed on final commit 4ecf194a (29 tests). The real React tests cover the
accessible hamburger, player/navigation structure and guest account copy, with
real WASM initialization and the existing Rspack SWC loader. No slow full
ruleset suite was run.

Real Chromium checked the main menu and hamburger at desktop and 844x390
landscape sizes, with no page errors or clipped controls. Guest save reached
revision 1 and explicit restore worked. A disposable real OIDC account was
registered, returned through bmauth and saved to revision 2. An isolated
second browser profile created `Second Local`, logged into the same account,
saw the existing account save and restored it to `QA Guest`. Final retained-save
smoke also verified explicit replacement: the login-retained profile appears as
an account save, the player confirms replacement, and the resulting current
account profile is `QA Guest` at revision 2 with no page errors. Logout returned
to the guest state without removing that local save. English account copy and
the same hamburger were checked on the Lobby TopBar. This is maintainer smoke;
independent QA should still review conflict choices, solo continuity and M2.

The disposable test identity is `qa-menu-170454@example.invalid`, subject
`Player 404528140`; its QA-only credentials are in
`secrets/qa-menu-account-20261218T170454`, not Git. Do not use the human admin
PAT for this flow. The additional managed browser profile is
`bm-second-device`; it is test state, not another production service.

### Backup, ACL and rollback

Pre-deploy full backup: `backups/daily/20261218T165838Z`; all 34 SHA256SUMS
entries passed. Previous static trees are
`profile/static.pre-account-menu-20261218T165906Z` (d3296c37 rollback) and
`profile/static.old-account-menu-intermediate` (an intermediate pre-commit
build), `profile/static.old-account-menu-4a4a6474`, `static.old-account-menu-625d5301`
and `static.old-account-menu-5ae4878f` (prior deployed commits). The pre-change RUNBOOK copy
is `RUNBOOK.md.pre-account-menu-20261218T170900Z`.

When atomically replacing the static directory, preserve `user:www-data:r-x`
and `default:user:www-data:r-x` on the directory, read/execute ACLs on
subdirectories, and read ACLs on files. A directory copied from `webui/dist`
without these entries returns Nginx 403 even while loopback BFF remains 200;
the deployment restored the existing ACL and public `/menu` became 200. Do not
loosen the whole production tree to world-readable.

To roll back only this frontend, stop `bm-profile.service`, move the current
static directory aside, move `static.pre-account-menu-20261218T165906Z` to
`profile/static`, and start only `bm-profile.service`. Check its loopback and
public health, `/menu`, guest session and static JS. No Rust rebuild, account
reset or migration is needed. Main checkout, other worktrees, 8090 and 55432
were not edited or restarted. Existing Login, Zitadel, profile PostgreSQL,
Valkey and game health remained active/200.

## Server-owned automatic player saves (2026-12-18 18:40 UTC)

Frontend work is based on the clean `4ecf194a7924563b6cd815ec69b2ecfdc9d0c6fd`
`feat/production-profile-oidc` worktree. The final commit is recorded in Git;
this is a frontend-only deployment; final commit `795fb9594a103e7adfbc9d8bb172cab8c0140fac`. The BFF remains the existing d3296c37
binary with SHA256 `30b8fcb82a177220624047f1d115af3ec4a7f46bc7b630e9dd25e268d5f0702d`.
No BFF protocol, Nginx, M2 game-seat authorization, other worktree or game
service was changed or restarted.

### Player state machine

- Once a player has created a profile, Boot automatically claims a fresh
  server guest if there is no browser session and imports that new profile.
  This is not a local-save-then-upload choice. The server profile is the
  authoritative player save; IndexedDB is only this device's cache.
- Every profile mutation (`createProfile`, `updateProfile`, `patchProfile`,
  `markSeen`, `applyMatch`, daily load repair) enters the same store-owned
  400 ms debounced single-flight scheduler. It does not depend on opening the
  menu. Writes retain the exact local JSON as dirty until accepted; 403/network
  failure leaves the cache and displays a retryable not-synced error.
- OIDC login binds the account. If that account has no profile, the existing
  guest profile is retained/imported. An existing nonempty account profile is
  automatically adopted, so a new device's new guest never overwrites it.
  `auth_session.profile` retained copies are reconciled with `/api/profile`.
- Refreshes, subsequent visits and Account-menu opens read the server; there is
  no websocket/realtime claim. A 409 fetches the latest revision and adopts its
  nonempty profile, announcing that unsaved changes on this device were
  replaced. It does not blindly retry/overwrite the other device. An empty
  response after an initial-import 409 remains dirty and is retried instead.
- Logout unbinds the account, keeps the current device cache, creates a new
  guest and automatically initializes it from that current profile. It never
  clears the profile or makes the device unexpectedly empty.

The previous guest server TTL remains 30 days from last use. Authenticated
cookie GETs renew both session and guest last-used state; hourly writes and
startup/hourly cleanup, OIDC exemptions, guest upload cleanup and the M2
boundary are unchanged. Server cleanup never clears browser IndexedDB.
The six focused guest/TTL HTTP tests remain passing; no slow full ruleset suite
was run.

### Account menu and evidence

The menu has only account state, login/logout, an automatic-save hint and a
conditional retry. Manual Save/Restore buttons, local-vs-account save choices,
conflict/overwrite selectors and technical revision/session words are gone.
TopBar says `此设备` / `This device`. Chinese: `新设备会自动创建存档。登录后保存到账号；未登录且长期未游玩的存档会定期清理。`; the logged-in hint says progress saves automatically and menu open/refresh syncs. English mirrors the same model.

`npm run typecheck`, `npm run build`, `git diff --check`, the focused frontend
Node tests and `cargo test -p profile-server --test http guest` passed at the
final diff. Real Chromium created and automatically saved a fresh guest,
registered/logged into the existing disposable OIDC account, used an isolated
second browser context, automatically adopted the nonempty account profile,
persisted it across reload, synchronized on menu open, produced a real 409 via
a Gallery profile mutation, adopted/announced the latest profile, and logged
out while retaining the cache and automatically initializing a fresh guest.
Independent English and 844x390 layout smoke passed with no page errors or
horizontal overflow. QA scripts/results/screenshots are outside Git in
`/home/wfjsw/qa/auto-profile-sync`; this is maintainer smoke, not independent
QA/security signoff.

The full pre-deploy backup is `backups/daily/20261218T175245Z`; all 34 SHA256
entries passed. The initial 4ecf194a static rollback is
`profile/static.pre-auto-sync-20261218T175255Z`; intermediate rollback trees
are `static.pre-auto-sync-20261218T182550Z` and
`static.pre-auto-sync-20261218T183536Z`. The pre-change RUNBOOK copy is the
`RUNBOOK.md.pre-auto-sync-<stamp>` sibling. Static replacement retained
`user:www-data:r-x` and default/child ACLs. To roll back the frontend only,
stop `bm-profile.service`, atomically swap the desired saved static tree into
`profile/static` and start only that service, then verify loopback/public
health, `/menu`, guest session and static JS. Do not rebuild or reset the BFF,
accounts, profile data or M2 game services for a frontend rollback.

## Automatic-save refresh race correction (2026-12-18 19:10 UTC)

Reviewer REQUEST CHANGES on `795fb9594a103e7adfbc9d8bb172cab8c0140fac` is
implemented by commit `a51a1b530dfa72640af4ecb1dd0119b708c8012c`
(`fix(profile): preserve dirty saves during refresh`) and pushed on
`feat/production-profile-oidc`. The frontend-only deployed entry is
`static/js/index.539ce648cd.js`. The BFF remains SHA256
`30b8fcb82a177220624047f1d115af3ec4a7f46bc7b630e9dd25e268d5f0702d`;
no protocol, TTL, M2 seat/token boundary, Nginx, other worktree or game service
changed or restarted.

### Dirty lineage and queue rules

- `current` is the store snapshot and `dirty` is explicit local-edit lineage,
  not merely a JSON string comparison. `lastConfirmedServer` plus `revision`
  identifies the confirmed server generation; each PUT records its exact sent
  snapshot and local generation.
- A same-identity menu/startup refresh preserves dirty local work. A revision
  newer than the confirmed baseline is an explicit other-device update and may
  be adopted. Older/equal snapshots cannot roll back an edit made during a GET
  or PUT. First account binding always prefers an existing nonempty account
  save, even over a dirty new guest; an empty account still accepts the guest
  save. There is no implicit merge.
- Adoption updates the actual local store and invokes `changed`; its callback
  is distinguished from a subsequent user edit. A 409 fetches the latest save;
  a newer local edit made during the failed PUT remains dirty and is retried
  against the fetched revision, while no later edit adopts the other-device
  save without a blind overwrite.
- One 400 ms-debounced promise chain and one write per run replace the nested
  save loops. Changes, refreshes and logout received during I/O are queued.
  Logout waits for the in-flight PUT, retains the newest local edit and imports
  it into the new guest; a later refresh cannot resurrect the old account
  snapshot. Failed writes stop automatic looping until a queued retry/change.

### Verification and deployment evidence

At final commit a51a1b53, `npm run typecheck`, `npm run build`,
`git diff --check` and 48 focused frontend Node tests passed. The command was
`node --experimental-transform-types --test src/core/profileSync.test.ts
src/core/profileSync.review.test.ts src/scenes/menu/Account.test.ts
src/net/oidc.test.ts src/app/installHint.test.ts src/app/stageBox.test.ts`.
The new controlled-Promise tests cover edits during GET, edits during PUT,
refresh during PUT with stale and newer server revisions, multiple refreshes,
logout during PUT, failed-PUT retry without a loop, first account binding,
post-logout refresh and 409 with a later local edit. Five of these tests fail
against the original 795fb959 implementation. No slow full ruleset suite was
run.

Real Chromium against `https://bm.piggy.link` created a guest, logged into the
disposable OIDC account, used an isolated second browser context, adopted and
persisted the existing account save, synchronized on menu open, produced a real
409 and logout/new-guest import, and checked English copy. It reported no page
or unexpected console errors. Evidence is outside Git in
`/home/wfjsw/qa/auto-profile-sync-race/final-browser.log` and `results.json`.
This is maintainer smoke, not independent QA/security signoff.

The full pre-deploy backup is `backups/daily/20261218T190748Z`; all 35 SHA256
entries passed. Static rollback is
`profile/static.pre-auto-sync-race-20261218T190800Z`. The pre-change RUNBOOK
copy is `RUNBOOK.md.pre-auto-sync-race-20261218T190916Z`. Atomic replacement
preserved `user:www-data:r-x`, default/child ACLs; loopback/public `/menu` and
the new bundle are 200 and deployed bundle SHA256 matches dist. For rollback,
atomically swap the saved static tree into `profile/static` using the same ACL
procedure; no BFF rebuild/restart, data reset, migration or M2 restart is
needed. Independent reviewer re-review remains required.

## Login flush and logout retry fixes (2026-12-18 19:19 UTC)

Application commit `74f5bec3` (`fix(profile): flush login and retry logout`)
is committed and pushed on `feat/production-profile-oidc`; the deployed static
frontend was built from that exact worktree. M2 is unchanged. No BFF, Zitadel,
PostgreSQL, Nginx or game-server binary/configuration changed, and no service
restart was needed. `bm-profile.service` and `monopoly.service` remained active.

- Login awaits `ProfileSync.flush()`/`idle()` before `location.assign`, covering
  the real 400 ms debounce and an accepted in-flight PUT/import. A network error
  leaves the local edit dirty, publishes the existing error/retry UI, and does
  not redirect or claim that the profile was saved; clicking Login retries.
- Concurrent logout callers share one Promise and one logout/create sequence.
  The guest `logoutRequested` flag is retained until createGuest succeeds, so a
  network rejection remains retryable. Account UI catches the rejection and the
  next logout invokes the API again. Latest local edits remain in the queue.
- Controlled tests prove PUT before login navigation, failed writes reject,
  three logouts produce one logout/create, and a rejected logout retries the
  real API. Focused checks: 23 `profileSync` tests, 3 Account tests, TypeScript
  typecheck, production `npm run build`, and `git diff --check` all passed.
  This is maintainer validation, not independent browser QA.

Pre-deploy backup: `backups/daily/20261218T191816Z`; all 34 SHA256 manifest
entries passed. Previous static tree:
`profile/static.pre-auth-flush-20261218T191832Z`. For static rollback, atomically
swap that directory into `profile/static` (no server restart). Deployed index
SHA256 is `af3b199718829e36b91bac8f6dd24ea6dc878917d0049aa6f524b7c151129092`;
BFF loopback `/menu` references `static/js/index.80fb0a7efe.js`. Public
Cloudflare requests from this host returned the pre-existing 403; origin
loopback BFF smoke returned the new asset, while anonymous profile 401 is
expected. M2/game acceptance remains separate and unchanged.

## M2 stable guest/account game identity — 2026-12-18

Worktree `/home/monopoly/production-profile-oidc`, branch
`feat/production-profile-oidc`, base `74f5bec3`. M2 uses a short-lived BFF
HMAC game ticket (`purpose=game`, `audience=monopoly-game`, 15 minutes), then
an independent random opaque game bearer. Profile cookies remain BFF-only.
Game sessions and rooms store stable account ids; old guest aliases are issued
by the OIDC callback and preserve seats when an existing account wins. Same-name
accounts/guests do not share identity. Same-account tabs/devices share a game
session and seat. Logout retains the old account seat; the new guest has no
inheritance and logging in restores it. Nickname changes are display-only. Old
Room/Session records have serde defaults and legacy token fallback; no old
nickname migration is promised.

Production shares the existing `BM_PROFILE_SECRET` via `EnvironmentFile` in
`monopolyd`'s `monopoly.service`; it is not a browser credential or static
content. Secret rotation must update both services, and old opaque game
bearers survive. Redis session/room key and lock meanings are unchanged except
for the new `account:{id}` session lock. Full backup before deployment:
`/home/monopoly/bm-production/backups/daily/20261218T203337Z` (all checksums
valid). Binary/static/unit backups use `pre-m2-20261218T203337Z` in their
existing directories. The main checkout, other worktrees, 8090, 55432 and
autoresearch remain untouched. Independent QA/security review is a separate
later step, not claimed by this maintainer implementation.

### M2 deployment result and same-origin compatibility

Final pushed commits are `d3ea17b4`, `d76dfe43`, `fcb8da87` and `c2d66cbd`
(final head `c2d66cbd`). Focused checks passed: 24 profile integration tests,
5 profile-token tests, 19 server unit + 32 server HTTP + 10 identity + 12 store
tests, frontend typecheck/build and 30 account/network tests. No slow full
ruleset suite, Kani or fuzz run was claimed.

Production Nginx routes same-origin `/api/session` to the legacy BFF, unlike a
remote game origin. The final BFF therefore accepts the scoped game ticket on
that route and returns a separate purpose-scoped opaque bearer; the game also
verifies that bearer and recovers the roster by stable account id. A legacy
profile bearer without game scope is still not accepted by the game. This is
not forwarding the HttpOnly BFF cookie to the game. The public static root is
`/home/monopoly/bm-production/profile/static`, not just the deploy script's
`/home/monopoly/bm-webui/dist`; after game `--no-merge`, copying the verified
build into the actual BFF root made `/assets/engine/index.json` answer 200.
No Nginx configuration change was needed.

`secrets/game-ticket.env` is mode 0640, group `monopoly` plus read ACL for
`monopolyd`; `monopoly.service` uses it as an EnvironmentFile. Only
`monopoly.service` and `bm-profile.service` were restarted. Final public
maintainer smoke created room `77T22Q`, proved same-name guest seats 1/2,
renaming retained account identity, distinct third guest, opaque-bearer seat
recovery and archive 200 (`qa/m2-stable-identity-20261218/smoke.json`). Real
managed OIDC room `BH7Z42` proved binding retains seat 1, a second browser
context shares that seat, and logout creates a new guest in seat 2 without
taking the account seat (`oidc-results.json`, no page errors). These are
maintainer checks; independent QA/security remains a separate owner step.

Rollback: use backup `backups/daily/20261218T203337Z`, the matching
`server.pre-m2-20261218T203337Z`, `profile-server.pre-m2-20261218T203337Z`,
`monopoly.service.pre-m2-20261218T203337Z`, and
`profile/static.pre-m2-20261218T203337Z`. Restore atomically, remove the
EnvironmentFile when restoring the old unit, daemon-reload, restart only the
two application services and verify `/api/health`, `/menu`, guest ticket and
engine archive. Existing post-M2 Redis records include optional stable ids;
restoring the old binary ignores those fields. Restoring profile data is a
separate decision because game aliases added after backup should be retained.

## M2 invalid game-ticket fallback and cookie TTL — 2026-12-18 21:24 UTC

M2 Security findings against `c2d66cbd` are fixed by pushed commit
`9f075eb198a71f1c982b56ddf627c365389b0070`
(`fix(profile): reject invalid game tickets`) on
`feat/production-profile-oidc`, based on the concurrent display-name commit
`86a766967`. No static frontend, Nginx, game-server binary/configuration,
Zitadel, Login v2, PostgreSQL or Redis configuration was changed. Only the BFF
binary was atomically replaced and `bm-profile.service` restarted;
`monopoly.service` and `bm-zitadel-login.service` retained their previous PIDs.

- `POST /api/session` uses legacy name-based account creation only when
  `ticket` is absent, JSON null or the empty string. A nonempty malformed,
  tampered, expired, wrong-purpose, wrong-audience or missing-`sub` ticket now
  returns 401 instead of falling back to a separate same-name identity. A
  valid ticket still requires a BFF guest/account cookie with `sub` equal to
  its `account_id`; request `player` and `accountId` are display/legacy fields,
  not authoritative account ids.
- The returned game-scoped cookie has `Max-Age=900`, matching
  `GAME_TTL_SECS`; legacy profile tickets retain `Max-Age=604800`. Legacy
  `Secure` behavior is deliberately unchanged.
- Focused checks at the pushed commit: 26 profile HTTP integration tests,
  5 profile-token tests and 2 profile unit tests passed, plus `cargo fmt` and
  `git diff --check`. Bad-ticket HTTP coverage proves only the original guest
  account exists after every rejected exchange and verifies valid scoped
  `sub`. Full slow ruleset/Kani/fuzz suites were not run.

Pre-deploy full backup is `backups/daily/20261218T212401Z`; all 36 SHA256SUMS
entries passed. The prior BFF is
`profile/bin/profile-server.pre-bad-game-ticket-20261218T212412Z` (SHA256
`763e68388eaac720a0452dbf60f6d03de25e31926b7135b0924659a707d47453`).
The deployed BFF is `9f7513572008a1d87ac99ab68b23015c9a7ccb0d1c379d35ef132d16f45dad9a`.
For rollback, atomically restore the old binary and restart only
`bm-profile.service`; do not restore static data or accounts automatically,
because QA smoke creates additional legacy accounts and a guest. Production
loopback evidence in `/home/wfjsw/qa/bad-game-ticket-20261218/smoke.json` has
valid 200/same-account/900, five bad-ticket 401 responses and missing/null/empty
legacy 200/604800 responses. `/api/health`, `/menu` and `/assets/engine/index.json`
returned 200. Independent Security review is still required after this
maintainer deployment.

## Login v2 single display name and M2 identity QA — 2026-12-18

The hosted Login v2 local registration form now asks for one display name
instead of first and last name. Official Zitadel docs
(https://zitadel.com/docs/guides/integrate/onboarding/end-users) show the
built-in form's mandatory first/last/email fields but no single-name toggle.
A versioned patch is therefore retained, not a BFF-only cosmetic change. The
upstream is `zitadel/zitadel` v4.22.1 commit
`1b27e35f3973b17da0ce04e6bbef114264401837`; the complete diff is
`login-v2-single-display-name/zitadel-v4.22.1.patch`, source checkout
`/home/monopoly/bm-production/zitadel-login-source`, build instructions
`login-v2-single-display-name/README.md` and archive
`zitadel-login-v4.22.1-single-display-name.tar.gz` (SHA256
`d6eb65eb70bca0c53a74880a44a2bfb6556086507694c27b14d42b123caee6da`).
The 28 focused Vitest checks and standalone build passed. The deployed
`login/` is that archive, unchanged upstream Zitadel 4.22.1 server.

The standard `AddHumanUser` profile has given/family/nick/display all equal to
the entered display name, with no extra space or concatenation. Whitespace-only
names are rejected client- and server-side. The unique email username and
account_id primary key are untouched; no unique display-name constraint was
added. Zitadel self-service can change the display fields. External-IDP
completion still collects its original first/last fields and supplies a joined
display name. The official app setting `idTokenUserinfoAssertion=true` makes
Zitadel put the `nickname`/`name` claims into the ID token for the existing
BFF `nickname -> preferred_username -> name` mapping; without it the BFF got
only the subject. The update is recorded in
`oidc-app-single-display-name.json`, and the rollback helper is
`login-v2-single-display-name/set-oidc-userinfo-assertion.sh true|false`.
Only `bm-zitadel-login.service` was restarted. Zitadel and BFF binaries were
not rebuilt or restarted for this task.

Real Chromium at `/home/wfjsw/qa/login-display-name-20261218T211413Z` proved
one visible text/nickname display-name input (plus email), registration with a
multi-word name, password continuation, `/menu` callback and exact BFF account
name. Existing account login returned stable account id
`141133fcb42bc16fb4b20896`; no browser page errors. The User v2 query evidence
in `user-profile.json` has given/family/nick/display identical and the distinct
email username. `session-private.json` and `new-account-private.json` are
private; no QA secrets are committed. Earlier browser attempts with
`idTokenUserinfoAssertion=false` fell back to `Player <subject>` and are not
failures of user creation. Public Login health and app `/health` are 200.

Full pre-deploy backup is `backups/daily/20261218T211413Z`; every manifest
checksum passed. Original Login rollback directory is
`login.pre-login-display-name-20261218T211413Z` (intermediate
`login.current-single-display-name-20261218T211413Z` and
`login.pre-nickname-20261218T211413Z` are also preserved). Rollback: move the
old directory back to `login/`, restart only `bm-zitadel-login.service`, run
the assertion helper with `false`, and verify public Login/app health. The
config change is in the full database dump and the adjacent JSON. Keep the
source patch when upgrading; reapply and retest it on the new upstream tag.
Main checkout, development 8090 and unrelated PostgreSQL 55432 were untouched.
M2 stable account identity was not modified and existing-account regression
above is included in its QA. Independent QA/security owner review remains a
separate acceptance step.
