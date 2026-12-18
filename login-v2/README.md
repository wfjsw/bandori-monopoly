# Zitadel Login v2 display-name patch

Upstream `zitadel/zitadel` **v4.22.1**, commit
`1b27e35f3973b17da0ce04e6bbef114264401837`. The `src` files and `locales`
are copied from that release and contain the local display-name change;
`display-name.patch` is the complete minimal diff against upstream. The
standalone bundle is built with:

```sh
corepack pnpm install --frozen-lockfile
pnpm --filter @zitadel/proto generate
pnpm --filter @zitadel/client build
cd apps/login && pnpm exec vitest --run src/components/register-form.test.tsx src/lib/actions/register.test.ts && pnpm build
```

The registration form collects one required `displayname`. The password step
preserves it and `addHumanUser` writes `profile.displayName`; no unique
constraint is added. Existing given/family name fields remain separate. The
IDP completion form also permits a display name and defaults it to
`givenName familyName`. The BFF already prefers OIDC `nickname` (mapped from
Zitadel display name), so the application account receives this one name.

## Production deployment

The deployed source and build patch is `../login-v2-single-display-name/` on
production, with the same patch recorded in this Git worktree under
`login-v2-single-display-name/`. This directory is the earlier alternative
patch (kept as reference); it also has first/last internally. Production uses
one public `displayName` in the server action and fills given/family/nick/display.
The OIDC app must assert userinfo in the ID token for the BFF's existing
claim mapping; the production helper is
`login-v2-single-display-name/set-oidc-userinfo-assertion.sh`.
