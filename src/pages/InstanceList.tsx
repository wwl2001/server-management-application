import { useEffect, useState } from "react";
import { StatusBadge } from "../components/StatusBadge";
import { useI18n } from "../i18n/I18nProvider";
import {
  deleteInstance,
  listInstances,
  runningServers,
  startServer,
  stopServer,
} from "../lib/api";
import { serverTypeLabel } from "../lib/serverTypes";
import type { Instance } from "../lib/types";

interface Props {
  onCreate: () => void;
  onImport: () => void;
  onOpen: (id: string) => void;
  refreshKey: number;
}

export function InstanceList({ onCreate, onImport, onOpen, refreshKey }: Props) {
  const { t } = useI18n();
  const [instances, setInstances] = useState<Instance[]>([]);
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  async function refresh() {
    try {
      const [list, ids] = await Promise.all([listInstances(), runningServers()]);
      setInstances(list);
      setRunning(new Set(ids));
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }

  useEffect(() => {
    refresh();
    const timer = window.setInterval(() => {
      runningServers()
        .then((ids) => setRunning(new Set(ids)))
        .catch(() => undefined);
    }, 2000);
    return () => window.clearInterval(timer);
  }, [refreshKey]);

  async function toggle(instance: Instance) {
    setBusyId(instance.id);
    setError(null);
    try {
      if (running.has(instance.id)) {
        await stopServer(instance.id);
      } else {
        await startServer(instance.id);
      }
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyId(null);
    }
  }

  async function remove(instance: Instance) {
    const ok = window.confirm(
      t("list.removeConfirm", { name: instance.name, path: instance.path }),
    );
    if (!ok) return;
    setBusyId(instance.id);
    try {
      if (running.has(instance.id)) {
        await stopServer(instance.id);
      }
      await deleteInstance(instance.id, false);
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>{t("list.title")}</h1>
          <p className="muted">{t("list.subtitle")}</p>
        </div>
        <div className="toolbar header-actions">
          <button type="button" className="btn-secondary" onClick={onImport}>
            {t("list.import")}
          </button>
          <button type="button" onClick={onCreate}>
            {t("list.new")}
          </button>
        </div>
      </header>

      {error && <p className="error-text">{error}</p>}

      {instances.length === 0 ? (
        <div className="empty-state">
          <h2>{t("list.emptyTitle")}</h2>
          <p className="muted">{t("list.emptyBody")}</p>
          <div className="toolbar">
            <button type="button" className="btn-secondary" onClick={onImport}>
              {t("list.importServer")}
            </button>
            <button type="button" onClick={onCreate}>
              {t("list.createServer")}
            </button>
          </div>
        </div>
      ) : (
        <div className="instance-list">
          {instances.map((instance) => {
            const isRunning = running.has(instance.id);
            return (
              <article
                key={instance.id}
                className={`instance-card${isRunning ? " is-running" : ""}`}
              >
                <button
                  type="button"
                  className="instance-main"
                  onClick={() => onOpen(instance.id)}
                >
                  <div className="instance-title-row">
                    <h2>{instance.name}</h2>
                    <StatusBadge running={isRunning} installed={instance.installed} />
                  </div>
                  <div className="instance-meta">
                    <span className="meta-chip type">
                      {serverTypeLabel(instance.serverType)}
                    </span>
                    <span className="meta-chip">{instance.version}</span>
                    <span className="meta-chip">{instance.memoryMb} MB</span>
                  </div>
                  <p className="path-text">{instance.path}</p>
                </button>
                <div className="instance-actions">
                  <button
                    type="button"
                    className={isRunning ? "btn-danger" : undefined}
                    disabled={!instance.installed || busyId === instance.id}
                    onClick={() => toggle(instance)}
                  >
                    {busyId === instance.id
                      ? "…"
                      : isRunning
                        ? t("common.stop")
                        : t("common.start")}
                  </button>
                  <button
                    type="button"
                    className="btn-ghost"
                    disabled={busyId === instance.id}
                    onClick={() => remove(instance)}
                  >
                    {t("common.delete")}
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
