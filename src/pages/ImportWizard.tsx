import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { defaultServersRoot, importInstance, probeExistingServer } from "../lib/api";
import { SERVER_TYPE_OPTIONS } from "../lib/serverTypes";
import type { ExistingServerProbe, ServerType } from "../lib/types";

interface Props {
  onCancel: () => void;
  onDone: (id: string) => void;
}

export function ImportWizard({ onCancel, onDone }: Props) {
  const { t } = useI18n();
  const [folder, setFolder] = useState("");
  const [root, setRoot] = useState("");
  const [probe, setProbe] = useState<ExistingServerProbe | null>(null);
  const [name, setName] = useState("");
  const [serverType, setServerType] = useState<ServerType>("vanilla");
  const [version, setVersion] = useState("");
  const [jarFile, setJarFile] = useState("server.jar");
  const [memoryMb, setMemoryMb] = useState(2048);
  const [eulaAccepted, setEulaAccepted] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    defaultServersRoot()
      .then((value) => setRoot(value))
      .catch(() => setRoot(""));
  }, []);

  async function pickFolder() {
    if (root && !folder.trim()) setFolder(root);
  }

  async function scanFolder() {
    const selected = folder.trim();
    if (!selected) return;
    setError(null);
    setScanning(true);
    setProbe(null);
    try {
      const result = await probeExistingServer(selected);
      setProbe(result);
      setName(result.suggestedName);
      setServerType(result.suggestedType);
      setVersion(result.suggestedVersion);
      setJarFile(result.jarFile ?? "server.jar");
      setMemoryMb(result.suggestedMemoryMb || 2048);
      setEulaAccepted(result.eulaAccepted);
      if (!result.hasJar) {
        setError(t("import.noLaunch"));
      }
    } catch (err) {
      setProbe(null);
      setError(String(err));
    } finally {
      setScanning(false);
    }
  }

  async function submit() {
    if (!probe) return;
    setBusy(true);
    setError(null);
    try {
      const instance = await importInstance({
        name,
        serverType,
        version,
        path: probe.path,
        jarFile,
        memoryMb,
        eulaAccepted,
      });
      onDone(instance.id);
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>{t("import.title")}</h1>
          <p className="muted">{t("import.subtitle")}</p>
        </div>
        <button type="button" className="btn-ghost" onClick={onCancel} disabled={busy || scanning}>
          {t("common.cancel")}
        </button>
      </header>

      {error && <p className="error-text">{error}</p>}

      <section className="panel">
        <label className="field">
          <span>{t("import.folder")}</span>
          <div className="inline-row">
            <input
              value={folder}
              placeholder={t("import.folderPlaceholder")}
              spellCheck={false}
              onChange={(e) => setFolder(e.target.value)}
            />
            <button
              type="button"
              className="btn-secondary"
              onClick={pickFolder}
              disabled={busy || scanning}
            >
              {t("common.browse")}
            </button>
            <button
              type="button"
              onClick={scanFolder}
              disabled={busy || scanning || !folder.trim()}
            >
              {scanning ? t("import.scanning") : t("import.scan")}
            </button>
          </div>
          {root && <span className="hint">{t("import.insideRoot", { root })}</span>}
        </label>

        {scanning && <p className="muted">{t("import.scanningHint")}</p>}

        {probe && !scanning && (
          <>
            <div className="banner ok">
              <div>
                <strong>{t("import.autoDetected")}</strong>
                <div className="muted banner-sub">
                  {serverType} · {version || "unknown"} · {jarFile} · {memoryMb} MB
                </div>
              </div>
            </div>

            {probe.notes.length > 0 && (
              <ul className="summary-list">
                {probe.notes.map((note) => (
                  <li key={note}>{note}</li>
                ))}
              </ul>
            )}

            <label className="field">
              <span>{t("import.name")}</span>
              <input value={name} onChange={(e) => setName(e.target.value)} />
            </label>

            <label className="field">
              <span>{t("import.type")}</span>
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
              <span>{t("import.version")}</span>
              <input
                value={version}
                onChange={(e) => setVersion(e.target.value)}
                placeholder="e.g. 26.2 / 1.21.1"
              />
            </label>

            <label className="field">
              <span>{t("import.launchFile")}</span>
              <input
                value={jarFile}
                onChange={(e) => setJarFile(e.target.value)}
                spellCheck={false}
              />
            </label>

            <label className="field">
              <span>{t("import.memory")}</span>
              <input
                type="number"
                min={512}
                step={256}
                value={memoryMb}
                onChange={(e) => setMemoryMb(Number(e.target.value) || 512)}
              />
            </label>

            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={eulaAccepted}
                onChange={(e) => setEulaAccepted(e.target.checked)}
                disabled={busy}
              />
              <span>
                {t("import.acceptEula")} (
                <a href="https://aka.ms/MinecraftEULA" target="_blank" rel="noreferrer">
                  EULA
                </a>
                )
              </span>
            </label>

            <div className="toolbar">
              <button
                type="button"
                disabled={busy || !name.trim() || !jarFile.trim() || !eulaAccepted || !probe.hasJar}
                onClick={submit}
              >
                {busy ? t("import.importing") : t("import.importServer")}
              </button>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
