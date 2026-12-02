import { useEffect, useRef, useState, type DragEvent } from "react";
import { useI18n } from "../i18n/I18nProvider";
import {
  createServerFile,
  createServerFolder,
  deleteServerPath,
  listFiles,
  readFileContent,
  renameServerPath,
  uploadServerFiles,
  writeFileContent,
} from "../lib/api";
import type { FileContent, FileEntry, FileList as ServerFileList } from "../lib/types";

interface Props {
  instanceId: string;
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function joinPath(dir: string, name: string): string {
  return dir ? `${dir}/${name}` : name;
}

function parentPath(path: string): string {
  const idx = path.lastIndexOf("/");
  return idx === -1 ? "" : path.slice(0, idx);
}

function applyList(
  list: ServerFileList,
  setDir: (v: string) => void,
  setEntries: (v: FileEntry[]) => void,
) {
  setDir(list.path);
  setEntries(list.entries);
}

export function FileManager({ instanceId }: Props) {
  const { t } = useI18n();
  const [dir, setDir] = useState("");
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [editor, setEditor] = useState<FileContent | null>(null);
  const [draft, setDraft] = useState("");
  const fileInput = useRef<HTMLInputElement>(null);

  async function refresh(path = dir) {
    setLoading(true);
    setError(null);
    try {
      const list = await listFiles(instanceId, path);
      applyList(list, setDir, setEntries);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    setEditor(null);
    setDraft("");
    refresh("");
  }, [instanceId]);

  async function openEntry(entry: FileEntry) {
    setError(null);
    setMessage(null);
    if (entry.isDir) {
      setEditor(null);
      await refresh(entry.path);
      return;
    }
    setBusy(true);
    try {
      const content = await readFileContent(instanceId, entry.path);
      setEditor(content);
      setDraft(content.content ?? "");
      if (!content.editable) {
        setMessage(t("files.binaryHint"));
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function goUp() {
    if (!dir) return;
    setEditor(null);
    await refresh(parentPath(dir));
  }

  async function onUpload(files: globalThis.FileList | File[] | null) {
    if (!files) return;
    const selected = Array.from(files);
    if (selected.length === 0) return;
    setBusy(true);
    setError(null);
    setMessage(t("files.uploading", { count: selected.length }));
    try {
      const list = await uploadServerFiles(instanceId, dir, selected);
      applyList(list, setDir, setEntries);
      setMessage(t("files.uploaded", { count: selected.length }));
    } catch (err) {
      setError(String(err));
      setMessage(null);
    } finally {
      setBusy(false);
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
    if (busy) return;
    onUpload(event.dataTransfer.files);
  }

  async function onNewFolder() {
    const name = window.prompt(t("files.newFolderPrompt"))?.trim();
    if (!name) return;
    setBusy(true);
    setError(null);
    try {
      const list = await createServerFolder(instanceId, joinPath(dir, name));
      applyList(list, setDir, setEntries);
      setMessage(t("files.folderCreated"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function onNewFile() {
    const name = window.prompt(t("files.newFilePrompt"))?.trim();
    if (!name) return;
    setBusy(true);
    setError(null);
    try {
      const path = joinPath(dir, name);
      const list = await createServerFile(instanceId, path, "");
      applyList(list, setDir, setEntries);
      const content = await readFileContent(instanceId, path);
      setEditor(content);
      setDraft(content.content ?? "");
      setMessage(t("files.fileCreated"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function onRename(entry: FileEntry) {
    const name = window.prompt(t("files.renamePrompt"), entry.name)?.trim();
    if (!name || name === entry.name) return;
    setBusy(true);
    setError(null);
    try {
      const list = await renameServerPath(instanceId, entry.path, joinPath(parentPath(entry.path), name));
      applyList(list, setDir, setEntries);
      if (editor?.path === entry.path) {
        setEditor(null);
        setDraft("");
      }
      setMessage(t("files.renamed"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function onDelete(entry: FileEntry) {
    const ok = window.confirm(
      t(entry.isDir ? "files.deleteFolderConfirm" : "files.deleteFileConfirm", { name: entry.name }),
    );
    if (!ok) return;
    setBusy(true);
    setError(null);
    try {
      const list = await deleteServerPath(instanceId, entry.path);
      applyList(list, setDir, setEntries);
      if (editor?.path === entry.path || editor?.path.startsWith(`${entry.path}/`)) {
        setEditor(null);
        setDraft("");
      }
      setMessage(t("files.deleted"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function onSave() {
    if (!editor?.editable) return;
    setBusy(true);
    setError(null);
    try {
      const saved = await writeFileContent(instanceId, editor.path, draft);
      setEditor(saved);
      setDraft(saved.content ?? "");
      setMessage(t("files.saved"));
      await refresh(dir);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const crumbs = dir ? dir.split("/") : [];

  return (
    <div className="file-manager">
      <div
        className={`file-dropzone${dragging ? " is-dragging" : ""}${busy ? " is-busy" : ""}`}
        onDragOver={onDragOver}
        onDragEnter={onDragOver}
        onDragLeave={onDragLeave}
        onDrop={onDrop}
      >
        <input
          ref={fileInput}
          type="file"
          multiple
          hidden
          onChange={(e) => onUpload(e.target.files)}
        />
        <div className="file-breadcrumb">
          <button type="button" className="btn-ghost" disabled={busy} onClick={() => { setEditor(null); refresh(""); }}>
            {t("files.root")}
          </button>
          {crumbs.map((part, index) => {
            const path = crumbs.slice(0, index + 1).join("/");
            return (
              <span key={path} className="file-crumb">
                <span className="muted">/</span>
                <button
                  type="button"
                  className="btn-ghost"
                  disabled={busy}
                  onClick={() => {
                    setEditor(null);
                    refresh(path);
                  }}
                >
                  {part}
                </button>
              </span>
            );
          })}
        </div>
        <div className="toolbar">
          <button type="button" onClick={() => fileInput.current?.click()} disabled={busy}>
            {t("files.upload")}
          </button>
          <button type="button" className="btn-secondary" onClick={onNewFolder} disabled={busy}>
            {t("files.newFolder")}
          </button>
          <button type="button" className="btn-secondary" onClick={onNewFile} disabled={busy}>
            {t("files.newFile")}
          </button>
          <button type="button" className="btn-secondary" onClick={goUp} disabled={busy || !dir}>
            {t("files.up")}
          </button>
          <button type="button" className="btn-secondary" onClick={() => refresh(dir)} disabled={loading || busy}>
            {t("common.refresh")}
          </button>
        </div>
        <p className="muted file-hint">{t("files.hint")}</p>
      </div>

      {message && <p className="ok-text">{message}</p>}
      {error && <p className="error-text">{error}</p>}

      <div className="file-layout">
        <div className="file-browser">
          {loading ? (
            <p className="muted">{t("common.loading")}</p>
          ) : entries.length === 0 ? (
            <div className="empty-state" style={{ boxShadow: "none" }}>
              <h2>{t("files.emptyTitle")}</h2>
              <p className="muted">{t("files.emptyBody")}</p>
            </div>
          ) : (
            <div className="file-list">
              {entries.map((entry) => (
                <article key={entry.path} className="file-row">
                  <button
                    type="button"
                    className="file-open"
                    disabled={busy}
                    onClick={() => openEntry(entry)}
                  >
                    <strong>{entry.name}</strong>
                    <span className="muted">
                      {entry.isDir ? t("files.folder") : formatSize(entry.sizeBytes)}
                    </span>
                  </button>
                  <div className="file-actions">
                    <button
                      type="button"
                      className="btn-secondary"
                      disabled={busy}
                      onClick={() => onRename(entry)}
                    >
                      {t("files.rename")}
                    </button>
                    <button
                      type="button"
                      className="btn-ghost"
                      disabled={busy}
                      onClick={() => onDelete(entry)}
                    >
                      {t("common.delete")}
                    </button>
                  </div>
                </article>
              ))}
            </div>
          )}
        </div>

        {editor && (
          <section className="file-editor panel">
            <div className="toolbar">
              <div>
                <strong>{editor.path}</strong>
                <p className="muted">{formatSize(editor.sizeBytes)}</p>
              </div>
              <div className="file-actions">
                {editor.editable && (
                  <button type="button" onClick={onSave} disabled={busy}>
                    {t("common.save")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn-secondary"
                  disabled={busy}
                  onClick={() => {
                    setEditor(null);
                    setDraft("");
                  }}
                >
                  {t("common.cancel")}
                </button>
              </div>
            </div>
            {editor.editable ? (
              <textarea
                className="code-area file-editor-area"
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                spellCheck={false}
                disabled={busy}
              />
            ) : (
              <p className="muted">{t("files.binaryBody")}</p>
            )}
          </section>
        )}
      </div>
    </div>
  );
}
