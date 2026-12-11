// The install / rotate cover decision table, pure: no DOM, no I/O, so the
// gates can be checked with `node --test` (installHint.test.ts). The browser
// side (media queries, `beforeinstallprompt`, the dismiss flag) lives in
// installHint.ts and feeds these.

/**
 * Should the install cover take the screen? A first-run profile is created
 * before any prompt. Either orientation after that: a handset already turned
 * sideways is still a browser tab worth installing. It sits in front of the
 * rotate cover rather than beside it, so the user resolves one prompt at a time.
 *
 * `profileCreated` is false while Boot's first-run form is available. `phone`
 * is a handset. The trigger on its own is "not running as an installed app",
 * which is true in every browser tab on every platform -- without the phone
 * gate the prompt would land on desktops and tablets too. `standalone` is an
 * installed PWA; `dismissed` is the user's override.
 */
export function showInstallHint(env: {
  profileCreated: boolean;
  phone: boolean;
  standalone: boolean;
  dismissed: boolean;
}): boolean {
  return env.profileCreated && env.phone && !env.standalone && !env.dismissed;
}

/**
 * Rotation may precede the first-run profile form, giving that form the larger
 * compact landscape layout. The install cover still waits for a profile, and
 * only one cover shows at a time.
 */
export function showRotateHint(env: {
  portrait: boolean;
  forced: boolean;
  installCover: boolean;
}): boolean {
  return env.portrait && !env.forced && !env.installCover;
}