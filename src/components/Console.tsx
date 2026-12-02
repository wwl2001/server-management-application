import { useEffect, useRef, useState, type FormEvent } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { sendConsoleCommand } from "../lib/api";

interface LogLine {
  stream: string;
  line: string;
}

interface Props {
  instanceId: string;
  running: boolean;
  lines: LogLine[];
}

export function Console({ instanceId, running, lines }: Props) {
  const { t } = useI18n();
  const [command, setCommand] = useState("");
  const [error, setError] = useState<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [lines]);

  async function onSubmit(e: FormEvent) {
    e.preventDefault();
    const value = command.trim();
    if (!value) return;
    setError(null);
    try {
      await sendConsoleCommand(instanceId, value);
      setCommand("");
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="console-panel">
      <div className="console-output" ref={scroller}>
        {lines.length === 0 ? (
          <div className="console-empty">{t("console.empty")}</div>
        ) : (
          lines.map((entry, idx) => (
            <div key={idx} className={`console-line stream-${entry.stream}`}>
              {entry.line}
            </div>
          ))
        )}
      </div>
      <form className="console-input-row" onSubmit={onSubmit}>
        <input
          value={command}
          onChange={(e) => setCommand(e.target.value)}
          placeholder={running ? t("console.placeholderOn") : t("console.placeholderOff")}
          disabled={!running}
          spellCheck={false}
        />
        <button type="submit" disabled={!running || !command.trim()}>
          {t("common.send")}
        </button>
      </form>
      {error && <p className="error-text">{error}</p>}
    </div>
  );
}
