import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { getRemoteAccess, setRemoteAccess } from "../lib/api";
import type { RemoteAccessInfo } from "../lib/types";

function randomPassword(): string {
  const bytes = new Uint8Array(9);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function RemoteAccess() {
  const { t } = useI18n();
  const [enabled, setEnabled] = useState(false);
  const [port, setPort] = useState(8787);
  const [password, setPassword] = useState("");
  const [serversRoot, setServersRoot] = useState("");
  const [info, setInfo] = useState<RemoteAccessInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);

  useEffect(() => {
    getRemoteAccess()
      .then((next) => {
        setInfo(next);
        setEnabled(next.enabled);
        setPort(next.port || 8787);
        setPassword(next.password);
        setServersRoot(next.serversRoot ?? "");
      })
      .catch((err) => setError(String(err)));
  }, []);

  async function save() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const next = await setRemoteAccess(enabled, Number(port), password.trim(), serversRoot.trim());
      setInfo(next);
      setPassword(next.password);
      setServersRoot(next.serversRoot ?? "");
      if (next.error) setError(next.error);
      else setNotice(t("remote.saved"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function pickRoot() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: t("remote.root"),
      defaultPath: serversRoot || undefined,
    });
    if (typeof selected === "string") setServersRoot(selected);
  }

  async function copy(url: string) {
    await navigator.clipboard.writeText(url);
    setCopied(url);
    window.setTimeout(() => setCopied(null), 1500);
  }

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>{t("remote.title")}</h1>
          <p className="muted">{t("remote.subtitle")}</p>
        </div>
        <span className={info?.running ? "badge badge-running" : "badge badge-stopped"}>
          {info?.running ? t("remote.listening") : t("remote.idle")}
        </span>
      </header>

      <section className="panel">
        <label className="field">
          <span>{t("remote.root")}</span>
          <div className="inline-row">
            <input
              value={serversRoot}
              onChange={(e) => setServersRoot(e.target.value)}
              spellCheck={false}
              placeholder={t("remote.root")}
            />
            <button type="button" className="btn-secondary" onClick={pickRoot}>
              {t("common.browse")}
            </button>
          </div>
          <span className="hint">{t("remote.rootHint")}</span>
        </label>

        <label className="checkbox-row">
          <input
            type="checkbox"
            checked={enabled}
            onChange={(e) => setEnabled(e.target.checked)}
          />
          <span>{t("remote.enable")}</span>
        </label>

        <label className="field">
          <span>{t("remote.port")}</span>
          <input
            type="number"
            min={1}
            max={65535}
            value={port}
            onChange={(e) => setPort(Number(e.target.value))}
          />
        </label>

        <label className="field">
          <span>{t("remote.password")}</span>
          <div className="inline-row">
            <input
              type="text"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              autoComplete="off"
              spellCheck={false}
            />
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setPassword(randomPassword())}
            >
              {t("remote.generate")}
            </button>
          </div>
        </label>

        <p className="hint">{t("remote.warn")}</p>
        <p className="hint">{t("remote.hint")}</p>

        {error && <p className="error-text">{error}</p>}
        {notice && <p className="ok-text">{notice}</p>}

        <div className="toolbar">
          <button type="button" disabled={busy} onClick={save}>
            {busy ? t("common.saving") : t("remote.save")}
          </button>
        </div>
      </section>

      {info?.running && info.urls.length > 0 && (
        <section className="panel remote-urls">
          <h2>{t("remote.urls")}</h2>
          <ul>
            {info.urls.map((url) => (
              <li key={url}>
                <a href={url} target="_blank" rel="noreferrer">
                  {url}
                </a>
                <button type="button" className="btn-secondary" onClick={() => copy(url)}>
                  {copied === url ? t("remote.copied") : t("remote.copy")}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
