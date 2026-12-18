import { useCallback, useEffect, useState } from "react";
import { createGuest, getSession, type AuthSession } from "../../net/oidc";
import { Icon } from "../../ui/Icon";
import { showAccount } from "./Account";
import { t as tr } from "../../i18n/t";
import s from "./AccountEntry.module.css";

export function AccountEntry() {
  const [session, setSession] = useState<AuthSession | null>(null);
  const refresh = useCallback(async () => {
    try {
      let next = await getSession();
      // Merely visiting the game creates a server guest; OIDC stays optional.
      if (!next.account) next = await createGuest();
      setSession(next);
    } catch { setSession({ authenticated: false }); }
  }, []);
  useEffect(() => { void refresh(); }, [refresh]);
  const name = session?.account?.name || session?.account?.displayName || tr("account.serverGuest");
  return <button type="button" className={s.entry} onClick={() => showAccount(name)} aria-label={tr("account.entry")}>
    <Icon name="account_circle" />
    <span>{session?.authenticated ? name : tr("account.guestPlay")}</span>
    <small>{session?.authenticated ? tr("account.signedIn") : tr("account.loginOptional")}</small>
  </button>;
}
