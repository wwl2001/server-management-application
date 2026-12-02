import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { getRuntimeStats, refreshRuntimeStats } from "../lib/api";
import type { RuntimeStats } from "../lib/types";

interface Props {
  instanceId: string;
  running: boolean;
}

const EMPTY: RuntimeStats = {
  running: false,
  memoryUsedMb: 0,
  memoryLimitMb: 0,
  players: [],
  playerCount: 0,
  maxPlayers: null,
  tps1m: null,
  tps5m: null,
  tps15m: null,
  msptAvg: null,
  tpsState: "pending",
};

function formatNum(n: number | null | undefined, digits = 1): string {
  if (n == null || Number.isNaN(n)) return "—";
  return n.toFixed(digits);
}

export function RuntimeStatsPanel({ instanceId, running }: Props) {
  const { t } = useI18n();
  const [stats, setStats] = useState<RuntimeStats>(EMPTY);

  useEffect(() => {
    let cancelled = false;
    let refreshTick = 0;

    async function poll() {
      try {
        const next =
          running && refreshTick % 5 === 0
            ? await refreshRuntimeStats(instanceId)
            : await getRuntimeStats(instanceId);
        if (!cancelled) setStats(next);
      } catch {
        if (!cancelled && !running) setStats(EMPTY);
      }
      refreshTick += 1;
    }

    poll();
    const timer = window.setInterval(poll, 3000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [instanceId, running]);

  // RSS includes metaspace and native memory, so it normally sits above -Xmx.
  const heap = stats.memoryLimitMb;
  const ratio = heap > 0 ? stats.memoryUsedMb / heap : 0;
  const memClass = ratio >= 1.75 ? "bad" : ratio >= 1.4 ? "warn" : running ? "ok" : "";
  const memPct =
    heap > 0
      ? Math.min(100, Math.round((stats.memoryUsedMb / (heap * 1.5)) * 100))
      : 0;

  const tps = stats.tps1m;
  const tpsClass =
    tps == null ? "" : tps >= 18 ? "ok" : tps >= 15 ? "warn" : "bad";

  const mspt = stats.msptAvg;
  const msptClass =
    mspt == null ? "" : mspt <= 50 ? "ok" : mspt <= 80 ? "warn" : "bad";

  return (
    <section
      className={`runtime-stats${running ? "" : " is-idle"}`}
      aria-label={t("stats.title")}
    >
      <div className="runtime-stat">
        <div className="runtime-stat-label">{t("stats.memory")}</div>
        <div className={`runtime-stat-value ${memClass}`}>
          {running
            ? t("stats.memoryValue", {
                used: String(stats.memoryUsedMb),
                limit: String(stats.memoryLimitMb || "—"),
              })
            : "—"}
        </div>
        {running && stats.memoryLimitMb > 0 ? (
          <div className="runtime-bar" aria-hidden>
            <div
              className={`runtime-bar-fill ${memClass}`}
              style={{ width: `${memPct}%` }}
            />
          </div>
        ) : null}
        <div className="runtime-stat-hint">
          {running ? t("stats.memoryHint") : t("stats.startHint")}
        </div>
      </div>

      <div className="runtime-stat">
        <div className="runtime-stat-label">{t("stats.tps")}</div>
        <div className={`runtime-stat-value ${tpsClass}`}>
          {running && stats.tpsState === "ok" ? formatNum(stats.tps1m) : "—"}
          {running && stats.tps5m != null && (
            <span className="runtime-stat-sub">
              {" "}
              / {formatNum(stats.tps5m)} / {formatNum(stats.tps15m)}
            </span>
          )}
        </div>
        <div className="runtime-stat-hint">
          {!running
            ? t("stats.startHint")
            : stats.tpsState === "unsupported"
              ? t("stats.tpsUnsupported")
              : stats.tpsState === "pending"
                ? t("stats.tpsPending")
                : stats.tps5m != null
                  ? t("stats.tpsHint")
                  : t("stats.tpsMean")}
        </div>
      </div>

      <div className="runtime-stat">
        <div className="runtime-stat-label">{t("stats.mspt")}</div>
        <div className={`runtime-stat-value ${msptClass}`}>
          {running && mspt != null
            ? t("stats.msptValue", { value: formatNum(mspt) })
            : "—"}
        </div>
        <div className="runtime-stat-hint">
          {!running
            ? t("stats.startHint")
            : stats.tpsState === "unsupported"
              ? t("stats.tpsUnsupported")
              : t("stats.msptHint")}
        </div>
      </div>

      <div className="runtime-stat runtime-stat-players">
        <div className="runtime-stat-label">{t("stats.players")}</div>
        <div className="runtime-stat-value">
          {running
            ? t("stats.playersCount", {
                count: String(stats.playerCount),
                max: stats.maxPlayers != null ? String(stats.maxPlayers) : "?",
              })
            : "—"}
        </div>
        {running && stats.players.length > 0 ? (
          <ul className="player-list">
            {stats.players.map((name) => (
              <li key={name}>{name}</li>
            ))}
          </ul>
        ) : (
          <div className="runtime-stat-hint">
            {running ? t("stats.noPlayers") : t("stats.startHint")}
          </div>
        )}
      </div>
    </section>
  );
}
