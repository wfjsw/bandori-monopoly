import { useCallback, useEffect, useState } from "react";
import { createGuest, getCloudProfile, getSession, guestLogout, importCloudProfile, login, logout, updateCloudProfile, type AuthSession, type CloudProfile } from "../../net/oidc";
import { getProfile, updateProfile } from "../../core/store";
import { Btn } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { ask } from "../../ui/Modal";
import s from "./Account.module.css";
import { t as tr } from "../../i18n/t";

export function accountName(account: AuthSession["account"]): string {
  if (!account) return tr("account.account");
  return account.displayName || account.playerName || account.name || account.email || account.id || tr("account.account");
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : tr("account.networkError");
}

export function Account({ localName }: { localName: string }) {
  const [session, setSession] = useState<AuthSession | null>(null);
  const [cloud, setCloud] = useState<CloudProfile | null>(null);
  const [busy, setBusy] = useState<"loading" | "save" | "restore" | "logout" | null>("loading");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  const refresh = useCallback(async () => {
    setBusy("loading");
    setError("");
    try {
      let next = await getSession();
      // Opening the account menu creates a guest save; logging in is optional.
      if (!next.account) next = await createGuest();
      let profile = next.account ? await getCloudProfile() : null;
      // An OIDC login can retain the existing account save on the login
      // session while this device's new guest account has no save yet.
      if (next.authenticated && profile?.profile == null && next.profile != null) {
        profile = { profile: next.profile, revision: 0 };
      }
      setSession(next);
      setCloud(profile);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }, []);

  useEffect(() => { void refresh(); }, [refresh]);

  const save = async () => {
    if (!session?.csrfToken || !cloud) return;
    setBusy("save");
    setError("");
    setMessage("");
    try {
      if (cloudMissing) {
        if (cloud.revision > 0 && !await ask(tr("account.overwriteTitle"), tr("account.overwriteAsk"), tr("account.save"))) return;
        const result = await importCloudProfile(getProfile(), session.csrfToken);
        setCloud({ profile: result.profile, revision: result.revision });
        setMessage(result.conflict ? tr("account.saveConflict") : tr("account.saved"));
      } else {
        const result = await updateCloudProfile(getProfile(), cloud.revision, session.csrfToken);
        setCloud({ ...cloud, profile: getProfile(), revision: result.revision });
        setMessage(tr("account.saved"));
      }
    } catch (e) {
      const conflict = e instanceof Error && "status" in e && e.status === 409;
      setError(conflict ? tr("account.saveConflict") : errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const restore = async () => {
    if (!cloud || cloudMissing || busy) return;
    if (!await ask(tr("account.restoreTitle"), tr("account.restoreAsk"), tr("account.restore"))) return;
    setBusy("restore");
    setError("");
    setMessage("");
    try {
      updateProfile(typeof cloud.profile === "string" ? cloud.profile : JSON.stringify(cloud.profile));
      setMessage(tr("account.restored"));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const endSession = async () => {
    if (!session?.csrfToken) return;
    setBusy("logout");
    setError("");
    setMessage("");
    try {
      if (session.guest) await guestLogout(session.csrfToken);
      else await logout(session.csrfToken);
      setSession(await createGuest());
      setCloud(null);
      setMessage(tr("account.loggedOut"));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const authenticated = session?.authenticated === true;
  const hasAccount = !!session?.account;
  const cloudMissing = cloud?.profile === null || cloud?.profile === undefined;
  const disabled = busy !== null;

  return (
    <section className={s.account} aria-labelledby="account-heading">
      <div className={s.heading}>
        <Icon name="account_circle" />
        <h3 id="account-heading">{tr("account.title")}</h3>
        <button type="button" className={s.retry} onClick={() => void refresh()} disabled={disabled}>{tr("account.refresh")}</button>
      </div>
      <div className={s.local}><span>{tr("account.localSave")}</span><b>{localName}</b><small>{tr("account.localHint")}</small></div>
      {!session && busy === "loading" && <p className={s.status} role="status">{tr("account.loading")}</p>}
      {session && (
        <div className={s.cloud}>
          <div><span>{authenticated ? tr("account.signedIn") : tr("account.guestPlay")}</span>{authenticated && <b>{accountName(session.account)}</b>}</div>
          {cloud && <small>{cloudMissing ? tr("account.noAccountSave") : tr("account.accountSave")}</small>}
          <div className={s.actions}>
            {!authenticated && <Btn kind="pink" size="small" disabled={disabled} onClick={login}>{tr("account.loginSync")}</Btn>}
            {hasAccount && cloud && <Btn kind="pink" size="small" disabled={disabled || !session.csrfToken} onClick={() => void save()}>{tr("account.save")}</Btn>}
            {cloud && !cloudMissing && <Btn size="small" disabled={disabled} onClick={() => void restore()}>{tr("account.restore")}</Btn>}
            {authenticated && <Btn size="small" disabled={disabled || !session.csrfToken} onClick={() => void endSession()}>{tr("account.logout")}</Btn>}
          </div>
        </div>
      )}
      {cloud && cloudMissing && <p className={s.hint}>{tr("account.importHint")}</p>}
      <p className={s.hint}>{tr("account.securityHint")}</p>
      {message && <p className={s.status} role="status">{message}</p>}
      {error && <p className={s.error} role="alert">{error}</p>}
    </section>
  );
}
