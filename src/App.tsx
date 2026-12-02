import { useEffect, useState, type FormEvent } from "react";
import { CreateWizard } from "./pages/CreateWizard";
import { ImportWizard } from "./pages/ImportWizard";
import { InstanceDetail } from "./pages/InstanceDetail";
import { InstanceList } from "./pages/InstanceList";
import { RemoteAccess } from "./pages/RemoteAccess";
import { useI18n } from "./i18n/I18nProvider";
import { isDesktop } from "./lib/platform";
import type { Locale } from "./i18n/types";
import type { View } from "./lib/types";
import "./App.css";

function LanguageSelect() {
  const { t, locale, setLocale } = useI18n();
  return (
    <label className="lang-switch">
      <span>{t("lang.label")}</span>
      <select value={locale} onChange={(e) => setLocale(e.target.value as Locale)}>
        <option value="zh-Hant">繁體中文</option>
        <option value="en">English</option>
      </select>
    </label>
  );
}

function DesktopApp() {
  const { t } = useI18n();
  return (
    <div className="app-shell desktop-setup">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">MC</span>
          <div>
            <div className="brand-title">{t("app.brand")}</div>
            <div className="brand-sub">{t("nav.remote")}</div>
          </div>
        </div>
        <LanguageSelect />
      </aside>
      <main className="content">
        <RemoteAccess />
      </main>
    </div>
  );
}

function LoginScreen({ onSuccess }: { onSuccess: () => void }) {
  const { t } = useI18n();
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await fetch("/api/login", {
        method: "POST",
        credentials: "same-origin",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ password }),
      });
      if (!res.ok) {
        const data = await res.json().catch(() => ({}));
        throw new Error(data.error || t("web.signInFailed"));
      }
      onSuccess();
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="login-screen">
      <form className="panel login-card" onSubmit={submit}>
        <h1>{t("web.loginTitle")}</h1>
        <p className="muted">{t("web.loginHint")}</p>
        <label className="field">
          <span>{t("web.password")}</span>
          <input
            type="password"
            value={password}
            autoComplete="current-password"
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {error && <p className="error-text">{error}</p>}
        <button type="submit" disabled={busy || !password}>
          {busy ? t("common.loading") : t("web.signIn")}
        </button>
      </form>
    </div>
  );
}

function WebApp() {
  const { t } = useI18n();
  const [authed, setAuthed] = useState<boolean | null>(null);
  const [view, setView] = useState<View>({ page: "list" });
  const [refreshKey, setRefreshKey] = useState(0);

  useEffect(() => {
    fetch("/api/session", { credentials: "same-origin" })
      .then((res) => setAuthed(res.ok))
      .catch(() => setAuthed(false));
  }, []);

  function openImportedOrCreated(id: string) {
    setRefreshKey((k) => k + 1);
    setView({ page: "detail", id });
  }

  async function logout() {
    await fetch("/api/logout", { method: "POST", credentials: "same-origin" });
    setAuthed(false);
    setView({ page: "list" });
  }

  if (authed === null) {
    return (
      <div className="login-screen">
        <p className="muted">{t("common.loading")}</p>
      </div>
    );
  }
  if (!authed) return <LoginScreen onSuccess={() => setAuthed(true)} />;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">MC</span>
          <div>
            <div className="brand-title">{t("app.brand")}</div>
            <div className="brand-sub">{t("app.brandSub")}</div>
          </div>
        </div>
        <nav className="side-nav">
          <button
            type="button"
            className={view.page === "list" ? "nav-item active" : "nav-item"}
            onClick={() => setView({ page: "list" })}
          >
            {t("nav.servers")}
          </button>
          <button
            type="button"
            className={view.page === "create" ? "nav-item active" : "nav-item"}
            onClick={() => setView({ page: "create" })}
          >
            {t("nav.new")}
          </button>
          <button
            type="button"
            className={view.page === "import" ? "nav-item active" : "nav-item"}
            onClick={() => setView({ page: "import" })}
          >
            {t("nav.import")}
          </button>
        </nav>
        <button type="button" className="btn-ghost logout-button" onClick={logout}>
          {t("web.logout")}
        </button>
        <LanguageSelect />
      </aside>
      <main className="content">
        {view.page === "list" && (
          <InstanceList
            refreshKey={refreshKey}
            onCreate={() => setView({ page: "create" })}
            onImport={() => setView({ page: "import" })}
            onOpen={(id) => setView({ page: "detail", id })}
          />
        )}
        {view.page === "create" && (
          <CreateWizard onCancel={() => setView({ page: "list" })} onDone={openImportedOrCreated} />
        )}
        {view.page === "import" && (
          <ImportWizard onCancel={() => setView({ page: "list" })} onDone={openImportedOrCreated} />
        )}
        {view.page === "detail" && (
          <InstanceDetail id={view.id} onBack={() => setView({ page: "list" })} />
        )}
      </main>
    </div>
  );
}

function App() {
  return isDesktop ? <DesktopApp /> : <WebApp />;
}

export default App;
