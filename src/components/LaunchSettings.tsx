import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { listJvmPresets, updateLaunchSettings } from "../lib/api";
import type { Instance, JvmPreset } from "../lib/types";

interface Props {
  instance: Instance;
  onUpdated: (instance: Instance) => void;
}

export function LaunchSettings({ instance, onUpdated }: Props) {
  const { t } = useI18n();
  const [memoryMb, setMemoryMb] = useState(instance.memoryMb);
  const [equalMemory, setEqualMemory] = useState(instance.equalMemory ?? false);
  const [jvmExtra, setJvmExtra] = useState(instance.jvmExtra ?? "");
  const [programArgs, setProgramArgs] = useState(instance.programArgs ?? "");
  const [presets, setPresets] = useState<JvmPreset[]>([]);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setMemoryMb(instance.memoryMb);
    setEqualMemory(instance.equalMemory ?? false);
    setJvmExtra(instance.jvmExtra ?? "");
    setProgramArgs(instance.programArgs ?? "");
  }, [instance]);

  useEffect(() => {
    listJvmPresets(instance.serverType)
      .then(setPresets)
      .catch(() => setPresets([]));
  }, [instance.serverType]);

  function applyPreset(preset: JvmPreset) {
    setEqualMemory(preset.equalMemory);
    setJvmExtra(preset.jvmExtra);
    setMessage(t("launch.appliedPreset", { name: preset.name }));
    setError(null);
  }

  async function save() {
    setSaving(true);
    setError(null);
    setMessage(null);
    try {
      const updated = await updateLaunchSettings(instance.id, {
        memoryMb,
        equalMemory,
        jvmExtra,
        programArgs,
      });
      onUpdated(updated);
      setMessage(t("launch.saved"));
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  const xmsPreview = equalMemory ? memoryMb : Math.max(512, Math.floor(memoryMb / 2));

  return (
    <section className="panel launch-settings">
      <h2>{t("launch.title")}</h2>
      <p className="muted">{t("launch.subtitle")}</p>

      <label className="field">
        <span>{t("launch.memory")}</span>
        <input
          type="number"
          min={512}
          step={256}
          value={memoryMb}
          onChange={(e) => setMemoryMb(Number(e.target.value) || 512)}
        />
        <span className="hint">
          {t("launch.preview", { flags: `-Xms${xmsPreview}M -Xmx${memoryMb}M` })}
        </span>
      </label>

      <label className="checkbox-row">
        <input
          type="checkbox"
          checked={equalMemory}
          onChange={(e) => setEqualMemory(e.target.checked)}
        />
        <span>{t("launch.equalMemory")}</span>
      </label>

      <div className="field">
        <span>{t("launch.presets")}</span>
        <div className="preset-list">
          {presets.map((preset) => (
            <button
              key={preset.id}
              type="button"
              className="btn-secondary preset-card"
              onClick={() => applyPreset(preset)}
            >
              <strong>{preset.name}</strong>
              <span className="muted">{preset.description}</span>
            </button>
          ))}
        </div>
      </div>

      <label className="field">
        <span>{t("launch.jvmExtra")}</span>
        <textarea
          className="code-area"
          rows={10}
          value={jvmExtra}
          onChange={(e) => setJvmExtra(e.target.value)}
          placeholder={"-XX:+UseG1GC\n-XX:MaxGCPauseMillis=200"}
          spellCheck={false}
        />
        <span className="hint">{t("launch.jvmHint")}</span>
      </label>

      <label className="field">
        <span>{t("launch.programArgs")}</span>
        <input
          value={programArgs}
          onChange={(e) => setProgramArgs(e.target.value)}
          placeholder={t("launch.programPlaceholder")}
          spellCheck={false}
        />
      </label>

      <div className="toolbar">
        <button type="button" onClick={save} disabled={saving}>
          {saving ? t("common.saving") : t("launch.save")}
        </button>
      </div>
      {message && <p className="ok-text">{message}</p>}
      {error && <p className="error-text">{error}</p>}
    </section>
  );
}
