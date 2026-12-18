# Zitadel v4.22.1 Login v2 single-display-name deployment

`zitadel-v4.22.1.patch` is the complete diff against upstream `zitadel/zitadel`
commit `1b27e35f3973b17da0ce04e6bbef114264401837` (`v4.22.1`). The source
checkout is `/home/monopoly/bm-production/zitadel-login-source`. Keep the source
and this patch together for future upstream re-bases. The production archive and build evidence are under `/home/wfjsw/qa/login-display-name-20261218T211413Z`. The production archive and build evidence are under `/home/wfjsw/qa/login-display-name-20261218T211413Z`.

Official docs describe a built-in form with first/last name and email, not a
single-name field setting. They also document the custom user form and
`AddHumanUser.profile.displayName`; the API requires `givenName` and
`familyName` (https://zitadel.com/docs/guides/integrate/onboarding/end-users).
This patch therefore changes the actual Login form, not only the BFF, and sends
the one trimmed name to given, family, nick and display-name fields. Zitadel maps `displayName` to the `name` claim and `nickName` to `nickname`. No uniqueness constraint is
added. The username remains the unique email. External IDP completion keeps
its existing first/last fields and joins them for the display name. The BFF
uses `nickname -> preferred_username -> name`. `idTokenUserinfoAssertion=true` is required because this BFF reads the ID token rather than calling UserInfo separately.

Build (from the upstream checkout, with the patch applied) with `corepack` so
the release's `pnpm@10.30.3` is used:
```sh
corepack pnpm install --frozen-lockfile
corepack pnpm --dir packages/zitadel-proto exec buf generate ../../proto
corepack pnpm --dir packages/zitadel-client run build
corepack pnpm --dir apps/login exec vitest --run src/components/register-form.test.tsx src/components/register-form-idp-incomplete.test.tsx src/lib/server/zitadel.test.ts src/lib/actions/register.test.ts
corepack pnpm --dir apps/login run build
# From the source repository root (not apps/login):
tar -czf zitadel-login-v4.22.1-single-display-name.tar.gz -C apps/login/.next/standalone .
```
The archive was checked at the current source and deployed only by replacing
`login/` and restarting `bm-zitadel-login.service`. No Zitadel configuration or
account_id change was needed. Rollback is the adjacent `login.pre-login-display-name-<stamp>` directory plus the full backup described in RUNBOOK.
