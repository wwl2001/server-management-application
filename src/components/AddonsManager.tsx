import { useEffect, useRef, useState, type DragEvent } from "react";
import { useI18n } from "../i18n/I18nProvider";
import {
  addonsFolder,
  listAddons,
  removeAddon,
  setAddonEnabled,
  uploadAddons,
} from "../lib/api";
import type { AddonInfo, ServerType } from "../lib/types";

interface Props {
  instanceId: string;
  serverType: ServerType;
  installed: boolean;
  running: boolean;
}

function supportsAddons(serverType: ServerType): boolean {
  return serverType !== "vanilla";
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function onlyJars(files: FileList | File[]): File[] {
  return Array.from(files).filter((file) => file.name.toLowerCase().endsWith(".jar"));
}

export function AddonsManager({ instanceId, serverType, installed, running }: Props) {
  const { t } = useI18n();
  const [items, setItems] = useState<AddonInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyName, setBusyName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);

  const kind = serverType === "paper" ? t("detail.tabPlugins") : t("detail.tabMods");
  const kindLower = kind.toLowerCase();
  const uploading = busyName === "__add__";

  async function refresh() {
    if (!supportsAddons(serverType) || !installed) return;
    setLoading(true);
    setError(null);
    try {
      setItems(await listAddons(instanceId));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    refresh();
  }, [instanceId, serverType, installed]);

  async function onAdd(files: FileList | File[] | null) {
    if (!files) return;
    const selected = onlyJars(files);
    if (selected.length === 0) {
      setError(t("addons.jarOnly"));
      return;
    }
    setError(null);
    setMessage(t("addons.uploading", { count: selected.length }));
    setBusyName("__add__");
    try {
      setItems(await uploadAddons(instanceId, selected));
      setMessage(
        t(running ? "addons.addedRestart" : "addons.added", { count: selected.length }),
      );
    } catch (err) {
      setError(String(err));
      setMessage(null);
    } finally {
      setBusyName(null);
      if (fileInput.current) fileInput.current.value = "";
    }
  }

  function onDragOver(event: DragEvent) {
    event.preventDefault();
    event.stopPropagation();
    setDragging(true);
  }

  function onDragLeave(event: DragEvent) {
    event.preventDefault();
    event.stopPropagation();
    setDragging(false);
  }

  function onDrop(event: DragEvent) {
    event.preventDefault();
    event.stopPropagation();
    setDragging(false);
    if (uploading) return;
    onAdd(event.dataTransfer.files);
  }

  async function onToggle(item: AddonInfo) {
    setBusyName(item.fileName);
    setError(null);
    setMessage(null);
    try {
      setItems(await setAddonEnabled(instanceId, item.fileName, !item.enabled));
      setMessage(
        running
          ? t("addons.changedRestart")
          : item.enabled
            ? t("addons.disabledMsg")
            : t("addons.enabled"),
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyName(null);
    }
  }

  async function onRemove(item: AddonInfo) {
    const ok = window.confirm(t("addons.deleteConfirm", { name: item.fileName }));
    if (!ok) return;
    setBusyName(item.fileName);
    setError(null);
    setMessage(null);
    try {
      setItems(await removeAddon(instanceId, item.fileName));
      setMessage(t(running ? "addons.deletedRestart" : "addons.deleted"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyName(null);
    }
  }

  async function onOpenFolder() {
    try {
      const folder = await addonsFolder(instanceId);
      setMessage(folder);
    } catch (err) {
      setError(String(err));
    }
  }

  if (!supportsAddons(serverType)) {
    return (
      <section className="panel">
        <p className="muted">{t("addons.vanilla")}</p>
      </section>
    );
  }

  if (!installed) {
    return (
      <section className="panel">
        <p className="muted">{t("addons.needInstall", { kind: kindLower })}</p>
      </section>
    );
  }

  return (
    <div className="addons-manager">
      <div
        className={`addon-dropzone${dragging ? " is-dragging" : ""}${uploading ? " is-busy" : ""}`}
        onDragOver={onDragOver}
        onDragEnter={onDragOver}
        onDragLeave={onDragLeave}
        onDrop={onDrop}
      >
        <input
          ref={fileInput}
          type="file"
          accept=".jar,application/java-archive"
          multiple
          hidden
          onChange={(e) => onAdd(e.target.files)}
        />
        <div className="addon-dropzone-copy">
          <strong>{t("addons.uploadTitle", { kind })}</strong>
          <p className="muted">{t("addons.uploadHint", { kind: kindLower })}</p>
        </div>
        <div className="toolbar">
          <button
            type="button"
            onClick={() => fileInput.current?.click()}
            disabled={busyName !== null}
          >
            {uploading ? t("common.loading") : t("addons.add", { kind: kindLower })}
          </button>
          <button
            type="button"
            className="btn-secondary"
            onClick={refresh}
            disabled={loading || busyName !== null}
          >
            {t("common.refresh")}
          </button>
          <button type="button" className="btn-secondary" onClick={onOpenFolder}>
            {t("addons.openFolder")}
          </button>
        </div>
      </div>

      {running && <p className="hint">{t("addons.runningHint")}</p>}
      {message && <p className="ok-text">{message}</p>}
      {error && <p className="error-text">{error}</p>}

      {loading ? (
        <p className="muted">{t("common.loading")}</p>
      ) : items.length === 0 ? (
        <div className="empty-state" style={{ boxShadow: "none" }}>
          <h2>{t("addons.emptyTitle", { kind: kindLower })}</h2>
          <p className="muted">{t("addons.emptyBody", { kind: kindLower })}</p>
        </div>
      ) : (
        <div className="addons-list">
          {items.map((item) => (
            <article key={item.fileName} className="addon-row">
              <div>
                <div className="instance-title-row">
                  <strong>{item.fileName}</strong>
                  <span className={item.enabled ? "badge badge-running" : "badge badge-stopped"}>
                    {item.enabled ? t("common.enabled") : t("common.disabled")}
                  </span>
                </div>
                <p className="muted">
                  {formatSize(item.sizeBytes)} · {item.folder}/
                </p>
              </div>
              <div className="addon-actions">
                <button
                  type="button"
                  className="btn-secondary"
                  disabled={busyName === item.fileName || uploading}
                  onClick={() => onToggle(item)}
                >
                  {item.enabled ? t("common.disable") : t("common.enable")}
                </button>
                <button
                  type="button"
                  className="btn-ghost"
                  disabled={busyName === item.fileName || uploading}
                  onClick={() => onRemove(item)}
                >
                  {t("common.delete")}
                </button>
              </div>
            </article>
          ))}
        </div>
      )}
    </div>
  );
}
