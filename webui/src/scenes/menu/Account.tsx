import { useEffect, useState, useSyncExternalStore } from "react";
import { login } from "../../net/oidc";
import { flushProfileSync, logoutProfileSync, profileSync, refreshProfileSync } from "../../core/profileSync";
import { Btn } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import s from "./Account.module.css";
import { t as tr } from "../../i18n/t";

export function accountName(account: NonNullable<ReturnType<typeof profileSync.getState>["session"]>["account"]): string {
  if (!account) return tr("account.account");
  return account.displayName || account.playerName || account.name || account.email || account.id || tr("account.account");
}

export async function loginAfterProfileFlush(
  flush: () => Promise<void> = flushProfileSync,
  navigate: () => void = login,
): Promise<void> {
  await flush();
  navigate();
}

export function Account() {
  const sync = useSyncExternalStore(profileSync.subscribe, profileSync.getState, profileSync.getState);
  const [loggingIn, setLoggingIn] = useState(false);
  const [loggingOut, setLoggingOut] = useState(false);
  const session = sync.session;
  const authenticated = session?.authenticated === true;

  useEffect(() => { void refreshProfileSync(); }, []);

  const beginLogin = async () => {
    setLoggingIn(true);
    try {
      // Navigate only after the debounce and accepted PUT/import have finished.
      // A failed save remains visible and the same button is an explicit retry.
      await loginAfterProfileFlush();
    } catch {
      // profileSync publishes the actionable error; stay on this page.
    } finally {
      setLoggingIn(false);
    }
  };

  const endSession = async () => {
    setLoggingOut(true);
    try {
      await logoutProfileSync();
    } catch {
      // Keep the retained local edit and allow another real logout attempt.
    } finally {
      setLoggingOut(false);
    }
  };

  const busy = loggingIn || loggingOut || sync.phase === "loading";
  return (
    <section className={s.account} aria-labelledby="account-heading">
      <div className={s.heading}>
        <Icon name="account_circle" />
        <h3 id="account-heading">{tr("account.title")}</h3>
        {sync.phase === "error" && <button type="button" className={s.retry} onClick={() => void refreshProfileSync()} disabled={busy}>{tr("account.retry")}</button>}
      </div>
      {!session && <p className={s.status} role="status">{tr("account.loading")}</p>}
      {session && (
        <div className={s.cloud}>
          <div><span>{authenticated ? tr("account.signedIn") : tr("account.guestPlay")}</span>{authenticated && <b>{accountName(session.account)}</b>}</div>
          <div className={s.actions}>
            {!authenticated && <Btn kind="pink" size="small" disabled={busy} onClick={() => void beginLogin()}>{tr("account.loginSync")}</Btn>}
            {authenticated && <Btn size="small" disabled={busy || !session.csrfToken} onClick={() => void endSession()}>{tr("account.logout")}</Btn>}
          </div>
        </div>
      )}
      <p className={s.hint}>{authenticated ? tr("account.autoHint") : tr("account.guestHint")}</p>
      {sync.synced && !sync.error && <p className={s.status} role="status">{tr("account.saved")}</p>}
      {sync.notice && <p className={s.status} role="status">{sync.notice}</p>}
      {sync.error && <p className={s.error} role="alert">{tr("account.syncFailed", { detail: sync.error })}</p>}
    </section>
  );
}
