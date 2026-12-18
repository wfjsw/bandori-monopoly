import { useCallback, useEffect, useState } from "react";
import { getCloudProfile, getSession, importCloudProfile, login, logout, type AuthSession, type CloudProfile } from "../../net/oidc";
import { Btn } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import s from "./Account.module.css";

function accountName(account: AuthSession["account"]): string {
  if (!account) return "云账户";
  return account.displayName || account.playerName || account.name || account.email || account.id || "云账户";
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "网络请求失败";
}

export function Account({ localName }: { localName: string }) {
  const [session, setSession] = useState<AuthSession | null>(null);
  const [cloud, setCloud] = useState<CloudProfile | null>(null);
  const [busy, setBusy] = useState<"loading" | "import" | "logout" | null>("loading");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  const refresh = useCallback(async () => {
    setBusy("loading");
    setError("");
    try {
      const next = await getSession();
      setSession(next);
      if (next.authenticated) setCloud(await getCloudProfile());
      else setCloud(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }, []);

  useEffect(() => { void refresh(); }, [refresh]);

  const importLocal = async () => {
    if (!session?.csrfToken) return;
    setBusy("import");
    setError("");
    setMessage("");
    try {
      const { getProfile } = await import("../../core/store");
      const result = await importCloudProfile(getProfile(), session.csrfToken);
      setCloud({ profile: result.profile, revision: result.revision });
      setMessage(result.conflict ? "云端已有更新，已保留最新存档；请重试或核对。" : "本机存档已导入，原有存档未删除。");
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
      await logout(session.csrfToken);
      setSession({ authenticated: false });
      setCloud(null);
      setMessage("已退出云账户；本机存档保留。");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const authenticated = session?.authenticated === true;
  const cloudMissing = cloud?.profile === null || cloud?.profile === undefined;
  const disabled = busy !== null;

  return (
    <section className={s.account} aria-labelledby="account-heading">
      <div className={s.heading}>
        <Icon name="account_circle" />
        <h3 id="account-heading">账户与存档</h3>
        <button type="button" className={s.retry} onClick={() => void refresh()} disabled={disabled}>刷新</button>
      </div>
      <div className={s.local}><span>本机访客</span><b>{localName}</b><small>登录不是游玩的必要条件</small></div>
      {!session && busy === "loading" && <p className={s.status} role="status">正在读取账户…</p>}
      {session && (
        <div className={s.cloud}>
          {authenticated ? (
            <>
              <div><span>已登录云账户</span><b>{accountName(session.account)}</b></div>
              {cloud && <small>{cloudMissing ? "云端暂无存档" : `云端存档 · 版本 ${cloud.revision}`}</small>}
              <div className={s.actions}>
                {cloud && cloudMissing && <Btn kind="pink" size="small" disabled={disabled || !session.csrfToken} onClick={() => void importLocal()}>导入当前本机存档</Btn>}
                <Btn size="small" disabled={disabled || !session.csrfToken} onClick={() => void endSession()}>退出云账户</Btn>
              </div>
            </>
          ) : (
            <>
              <span>当前使用本机访客存档</span>
              <Btn kind="pink" size="small" disabled={disabled} onClick={login}>登录并同步</Btn>
            </>
          )}
        </div>
      )}
      {cloud && cloudMissing && <p className={s.hint}>仅在你点击导入时上传；已有云端存档不会自动覆盖。</p>}
      {message && <p className={s.status} role="status">{message}</p>}
      {error && <p className={s.error} role="alert">{error}</p>}
    </section>
  );
}
