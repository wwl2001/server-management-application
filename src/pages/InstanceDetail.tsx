import { useEffect, useMemo, useState } from "react";
import { AddonsManager } from "../components/AddonsManager";
import { Console } from "../components/Console";
import { FileManager } from "../components/FileManager";
import { LaunchSettings } from "../components/LaunchSettings";
import { PropertiesEditor } from "../components/PropertiesEditor";
import { RuntimeStatsPanel } from "../components/RuntimeStatsPanel";
import { StatusBadge } from "../components/StatusBadge";
import { useI18n } from "../i18n/I18nProvider";
import {
  detectJava,
  instanceLogs,
  listInstances,
  runningServers,
  startServer,
  stopServer,
} from "../lib/api";
import { serverTypeLabel } from "../lib/serverTypes";
import type { Instance, JavaInfo } from "../lib/types";

interface Props {
  id: string;
  onBack: () => void;
}

type Tab = "console" | "addons" | "files" | "properties" | "settings";

export function InstanceDetail({ id, onBack }: Props) {
  const { t } = useI18n();
  const [instance, setInstance] = useState<Instance | null>(null);
  const [running, setRunning] = useState(false);
  const [tab, setTab] = useState<Tab>("console");
  const [logs, setLogs] = useState<{ stream: string; line: string }[]>([]);
  const [java, setJava] = useState<JavaInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const title = useMemo(() => instance?.name ?? t("nav.servers"), [instance, t]);

  async function refresh() {
    const [list, ids, javaInfo] = await Promise.all([
      listInstances(),
      runningServers(),
      detectJava(),
    ]);
    const found = list.find((i) => i.id === id) ?? null;
    setInstance(found);
    setRunning(ids.includes(id));
    setJava(javaInfo);
  }

  useEffect(() => {
    refresh().catch((err) => setError(String(err)));
  }, [id]);

  useEffect(() => {
    let after = 0;
    let cancelled = false;

    async function tick() {
      try {
        const page = await instanceLogs(id, after);
        if (cancelled) return;
        if (page.lines.length > 0) {
          after = page.lines[page.lines.length - 1].id;
          setLogs((prev) => {
            const next = [
              ...prev,
              ...page.lines.map((line) => ({ stream: line.stream, line: line.line })),
            ];
            return next.length > 2000 ? next.slice(next.length - 2000) : next;
          });
        }
        const ids = await runningServers();
        if (!cancelled) setRunning(ids.includes(id));
      } catch {
        // Keep the last console contents if a poll fails.
      }
    }

    tick();
    const timer = window.setInterval(tick, 1500);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [id]);

  async function toggle() {
    if (!instance) return;
    setBusy(true);
    setError(null);
    try {
      if (running) {
        await stopServer(id);
      } else {
        await startServer(id);
        setRunning(true);
      }
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  if (!instance) {
    return (
      <div className="page">
        <p className="muted">{t("common.loading")}</p>
        {error && <p className="error-text">{error}</p>}
        <button type="button" className="btn-secondary" onClick={onBack}>
          {t("common.back")}
        </button>
      </div>
    );
  }

  return (
    <div className="page detail-page">
      <header className="page-header">
        <div>
          <button type="button" className="btn-ghost back-link" onClick={onBack}>
            {t("detail.back")}
          </button>
          <div className="instance-title-row">
            <h1>{title}</h1>
            <StatusBadge running={running} installed={instance.installed} />
          </div>
          <div className="detail-meta">
            <span className="meta-chip type">{serverTypeLabel(instance.serverType)}</span>
            <span className="meta-chip">{instance.version}</span>
            <span className="meta-chip">{instance.memoryMb} MB</span>
          </div>
          <p className="detail-path">{instance.path}</p>
        </div>
        <div className="detail-actions">
          <button
            type="button"
            className={running ? "btn-danger" : undefined}
            disabled={!instance.installed || busy}
            onClick={toggle}
          >
            {busy ? "…" : running ? t("common.stop") : t("common.start")}
          </button>
        </div>
      </header>

      {java && !java.found && (
        <div className="banner warn">
          <div>
            <strong>{t("detail.javaMissing")}</strong>
          </div>
          <a className="btn-secondary link-button" href="https://adoptium.net/" target="_blank" rel="noreferrer">
            {t("detail.getJava")}
          </a>
        </div>
      )}

      {java?.found && (
        <p className="hint">
          {t("detail.java", {
            version: java.version ?? "",
            path: java.path ? `(${java.path})` : "",
          })}
        </p>
      )}

      {error && <p className="error-text">{error}</p>}

      <RuntimeStatsPanel instanceId={id} running={running} />

      <div className="tabs">
        <button
          type="button"
          className={tab === "console" ? "tab active" : "tab"}
          onClick={() => setTab("console")}
        >
          {t("detail.tabConsole")}
        </button>
        {instance.serverType !== "vanilla" && (
          <button
            type="button"
            className={tab === "addons" ? "tab active" : "tab"}
            onClick={() => setTab("addons")}
          >
            {instance.serverType === "paper" ? t("detail.tabPlugins") : t("detail.tabMods")}
          </button>
        )}
        <button
          type="button"
          className={tab === "files" ? "tab active" : "tab"}
          onClick={() => setTab("files")}
        >
          {t("detail.tabFiles")}
        </button>
        <button
          type="button"
          className={tab === "properties" ? "tab active" : "tab"}
          onClick={() => setTab("properties")}
        >
          {t("detail.tabProperties")}
        </button>
        <button
          type="button"
          className={tab === "settings" ? "tab active" : "tab"}
          onClick={() => setTab("settings")}
        >
          {t("detail.tabSettings")}
        </button>
      </div>

      {tab === "console" && <Console instanceId={id} running={running} lines={logs} />}
      {tab === "addons" && (
        <AddonsManager
          instanceId={id}
          serverType={instance.serverType}
          installed={instance.installed}
          running={running}
        />
      )}
      {tab === "files" && <FileManager instanceId={id} />}
      {tab === "properties" && (
        <PropertiesEditor instanceId={id} installed={instance.installed} />
      )}
      {tab === "settings" && (
        <LaunchSettings instance={instance} onUpdated={setInstance} />
      )}
    </div>
  );
}
