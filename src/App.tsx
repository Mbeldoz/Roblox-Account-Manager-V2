import { Gauge, Globe, Lock, Server, SlidersHorizontal, UsersRound } from "lucide-react";
import { type FormEvent, useState } from "react";
import { api } from "./api";
import { errorText, t } from "./i18n";
import { AccountsPage } from "./pages/Accounts";
import { PerformancePage } from "./pages/Performance";
import { ProxiesPage } from "./pages/Proxies";
import { ServersPage } from "./pages/Servers";
import { SettingsPage } from "./pages/Settings";
import { StoreProvider, useStore } from "./store";
import { Button, Field } from "./ui/kit";

const PAGES = [
  ["accounts", UsersRound],
  ["servers", Server],
  ["performance", Gauge],
  ["proxies", Globe],
  ["settings", SlidersHorizontal],
] as const;
export type PageName = (typeof PAGES)[number][0];

export function App() {
  return (
    <StoreProvider
      fallback={(error, retry) => (
        <div className="gate">
          <p>{errorText(error)}</p>
          <Button onClick={retry}>{t("retry")}</Button>
        </div>
      )}
    >
      <Shell />
    </StoreProvider>
  );
}

function Shell() {
  const { locked } = useStore();
  const [page, setPage] = useState<PageName>("accounts");
  if (locked) return <Unlock />;
  return (
    <div className="shell">
      <nav>
        <Mark />
        {PAGES.map(([name, Icon]) => (
          <button key={name} type="button" aria-current={page === name ? "page" : undefined} onClick={() => setPage(name)}>
            <Icon size={18} strokeWidth={1.8} />
            {t(name)}
          </button>
        ))}
      </nav>
      <main key={page}>
        {page === "accounts" && <AccountsPage />}
        {page === "servers" && <ServersPage done={() => setPage("accounts")} />}
        {page === "performance" && <PerformancePage />}
        {page === "proxies" && <ProxiesPage />}
        {page === "settings" && <SettingsPage />}
      </main>
    </div>
  );
}

function Mark() {
  return (
    <div className="mark">
      <svg viewBox="0 0 512 512" aria-hidden="true">
        <rect width="512" height="512" rx="116" fill="var(--accent)" />
        <g fill="none" stroke="#FAF9F5" strokeWidth="36" strokeLinecap="round" strokeLinejoin="round">
          <circle cx="212" cy="196" r="66" />
          <path d="M96 384c8-66 54-104 116-104s108 38 116 104M322 136a66 66 0 0 1 0 120M366 292c30 18 48 50 52 92" />
        </g>
      </svg>
      <span>Account Manager</span>
    </div>
  );
}

function Unlock() {
  const { reload } = useStore();
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      await api.unlock(password);
      await reload();
    } catch (x) {
      setError(errorText(x));
      setBusy(false);
    }
  };
  return (
    <form className="gate" onSubmit={submit}>
      <Lock size={28} strokeWidth={1.6} />
      <h1>{t("unlockTitle")}</h1>
      <Field label="Password">{(id) => <input id={id} type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />}</Field>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      <Button kind="primary" type="submit" disabled={busy || !password}>
        {t("unlock")}
      </Button>
    </form>
  );
}
