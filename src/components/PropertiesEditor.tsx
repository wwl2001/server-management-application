import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { readProperties, writeProperties } from "../lib/api";

interface Props {
  instanceId: string;
  installed: boolean;
}

export function PropertiesEditor({ instanceId, installed }: Props) {
  const { t } = useI18n();
  const [props, setProps] = useState<[string, string][]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function load() {
    if (!installed) return;
    setLoading(true);
    setError(null);
    try {
      const data = await readProperties(instanceId);
      setProps(Object.entries(data));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    load();
  }, [instanceId, installed]);

  function updateValue(index: number, value: string) {
    setProps((prev) => prev.map((row, i) => (i === index ? [row[0], value] : row)));
  }

  function updateKey(index: number, key: string) {
    setProps((prev) => prev.map((row, i) => (i === index ? [key, row[1]] : row)));
  }

  function addRow() {
    setProps((prev) => [...prev, ["", ""]]);
  }

  function removeRow(index: number) {
    setProps((prev) => prev.filter((_, i) => i !== index));
  }

  async function save() {
    setSaving(true);
    setError(null);
    setMessage(null);
    try {
      const map: Record<string, string> = {};
      for (const [k, v] of props) {
        const key = k.trim();
        if (!key) continue;
        map[key] = v;
      }
      await writeProperties(instanceId, map);
      setMessage(t("props.saved"));
      await load();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  if (!installed) {
    return <p className="muted">{t("props.needInstall")}</p>;
  }

  return (
    <div className="properties-editor">
      <div className="toolbar">
        <button type="button" className="btn-secondary" onClick={load} disabled={loading}>
          {t("props.reload")}
        </button>
        <button type="button" className="btn-secondary" onClick={addRow}>
          {t("props.add")}
        </button>
        <button type="button" onClick={save} disabled={saving}>
          {saving ? t("common.saving") : t("common.save")}
        </button>
      </div>
      {loading ? (
        <p className="muted">{t("common.loading")}</p>
      ) : (
        <div className="properties-table">
          {props.length === 0 ? (
            <p className="muted">{t("props.empty")}</p>
          ) : (
            props.map(([key, value], index) => (
              <div className="properties-row" key={index}>
                <input
                  className="prop-key"
                  value={key}
                  onChange={(e) => updateKey(index, e.target.value)}
                  placeholder={t("props.key")}
                  spellCheck={false}
                />
                <input
                  className="prop-value"
                  value={value}
                  onChange={(e) => updateValue(index, e.target.value)}
                  placeholder={t("props.value")}
                  spellCheck={false}
                />
                <button type="button" className="btn-ghost" onClick={() => removeRow(index)}>
                  {t("common.remove")}
                </button>
              </div>
            ))
          )}
        </div>
      )}
      {message && <p className="ok-text">{message}</p>}
      {error && <p className="error-text">{error}</p>}
    </div>
  );
}
