import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import {
  createInstance,
  defaultServersRoot,
  fetchVersions,
  installProgress,
  installServer,
} from "../lib/api";
import { SERVER_TYPE_OPTIONS } from "../lib/serverTypes";
import type { ServerType, VersionInfo } from "../lib/types";

interface Props {
  onCancel: () => void;
  onDone: (id: string) => void;
}

export function CreateWizard({ onCancel, onDone }: Props) {
  const { t } = useI18n();
  const [step, setStep] = useState(1);
  const [name, setName] = useState("");
  const [serverType, setServerType] = useState<ServerType>("vanilla");
  const [versions, setVersions] = useState<VersionInfo[]>([]);
  const [version, setVersion] = useState("");
  const [path, setPath] = useState("");
  const [memoryMb, setMemoryMb] = useState(2048);
  const [eulaAccepted, setEulaAccepted] = useState(false);
  const [loadingVersions, setLoadingVersions] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    defaultServersRoot()
      .then((root) => setPath(root))
      .catch((err) => setError(String(err)));
  }, []);

  useEffect(() => {
    let active = true;
    setLoadingVersions(true);
    setError(null);
    fetchVersions(serverType)
      .then((list) => {
        if (!active) return;
        setVersions(list);
        setVersion(list[0]?.id ?? "");
      })
      .catch((err) => {
        if (!active) return;
        setError(String(err));
        setVersions([]);
        setVersion("");
      })
      .finally(() => {
        if (active) setLoadingVersions(false);
      });
    return () => {
      active = false;
    };
  }, [serverType]);

  function joinPath(root: string, folder: string) {
    const sep = root.includes("\\") ? "\\" : "/";
    return `${root.replace(/[\\/]+$/, "")}${sep}${folder}`;
  }

  function sanitizeFolderName(value: string) {
    return value
      .replace(/[<>:"/\\|?*]/g, "_")
      .replace(/^\.+|\.+$/g, "")
      .trim();
  }

  const instanceFolder = sanitizeFolderName(name);
  const instancePath = path && instanceFolder ? joinPath(path, instanceFolder) : "";

  async function createAndInstall() {
    setBusy(true);
    setError(null);
    setProgress(t("create.creating"));
    setPercent(0);

    let timer = 0;
    try {
      const instance = await createInstance({
        name,
        serverType,
        version,
        path,
        memoryMb,
        eulaAccepted,
      });
      setProgress(t("create.downloading"));
      timer = window.setInterval(() => {
        installProgress(instance.id)
          .then((payload) => {
            if (!payload) return;
            setProgress(payload.message);
            setPercent(payload.percent);
          })
          .catch(() => undefined);
      }, 400);
      await installServer(instance.id);
      onDone(instance.id);
    } catch (err) {
      setError(String(err));
      setBusy(false);
    } finally {
      window.clearInterval(timer);
    }
  }

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>{t("create.title")}</h1>
          <p className="muted">{t("create.stepOf", { step })}</p>
        </div>
        <button type="button" className="btn-ghost" onClick={onCancel} disabled={busy}>
          {t("common.cancel")}
        </button>
      </header>

      {error && <p className="error-text">{error}</p>}

      {step === 1 && (
        <section className="panel">
          <h2>{t("create.typeVersion")}</h2>
          <label className="field">
            <span>{t("create.name")}</span>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t("create.namePlaceholder")}
            />
          </label>
          <label className="field">
            <span>{t("create.type")}</span>
            <select
              value={serverType}
              onChange={(e) => setServerType(e.target.value as ServerType)}
            >
              {SERVER_TYPE_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t("create.mcVersion")}</span>
            <select
              value={version}
              onChange={(e) => setVersion(e.target.value)}
              disabled={loadingVersions || versions.length === 0}
            >
              {loadingVersions && <option>{t("create.loadingVersions")}</option>}
              {versions.map((v) => (
                <option key={v.id} value={v.id}>
                  {v.id}
                </option>
              ))}
            </select>
          </label>
          <div className="toolbar">
            <button
              type="button"
              disabled={!name.trim() || !version}
              onClick={() => setStep(2)}
            >
              {t("common.next")}
            </button>
          </div>
        </section>
      )}

      {step === 2 && (
        <section className="panel">
          <h2>{t("create.locationMemory")}</h2>
          <label className="field">
            <span>{t("create.installFolder")}</span>
            <input value={path} readOnly spellCheck={false} />
            <span className="hint">{t("create.installHint")}</span>
            {instancePath && (
              <span className="hint">{t("create.serverPath", { path: instancePath })}</span>
            )}
          </label>
          <label className="field">
            <span>{t("create.memory")}</span>
            <input
              type="number"
              min={512}
              step={256}
              value={memoryMb}
              onChange={(e) => setMemoryMb(Number(e.target.value) || 512)}
            />
          </label>
          <div className="toolbar">
            <button type="button" className="btn-secondary" onClick={() => setStep(1)}>
              {t("common.back")}
            </button>
            <button type="button" disabled={!path.trim()} onClick={() => setStep(3)}>
              {t("common.next")}
            </button>
          </div>
        </section>
      )}

      {step === 3 && (
        <section className="panel">
          <h2>{t("create.confirm")}</h2>
          <ul className="summary-list">
            <li>
              <strong>{t("create.name")}:</strong> {name}
            </li>
            <li>
              <strong>{t("create.type")}:</strong> {serverType} {version}
            </li>
            <li>
              <strong>{t("create.installRoot")}:</strong> {path}
            </li>
            <li>
              <strong>{t("create.serverFolder")}:</strong> {instancePath}
            </li>
            <li>
              <strong>{t("create.memory")}:</strong> {memoryMb} MB
            </li>
          </ul>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={eulaAccepted}
              onChange={(e) => setEulaAccepted(e.target.checked)}
              disabled={busy}
            />
            <span>
              {t("create.acceptEula")} (
              <a href="https://aka.ms/MinecraftEULA" target="_blank" rel="noreferrer">
                EULA
              </a>
              )
            </span>
          </label>

          {busy && (
            <div className="progress-block">
              <div className="progress-bar">
                <div
                  className="progress-fill"
                  style={{ width: `${Math.max(percent ?? 5, 5)}%` }}
                />
              </div>
              <p className="muted">{progress}</p>
            </div>
          )}

          <div className="toolbar">
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setStep(2)}
              disabled={busy}
            >
              {t("common.back")}
            </button>
            <button type="button" disabled={!eulaAccepted || busy} onClick={createAndInstall}>
              {busy ? t("create.installing") : t("create.createInstall")}
            </button>
          </div>
        </section>
      )}
    </div>
  );
}
