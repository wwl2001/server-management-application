import { useI18n } from "../i18n/I18nProvider";

interface Props {
  running: boolean;
  installed: boolean;
}

export function StatusBadge({ running, installed }: Props) {
  const { t } = useI18n();
  if (running) {
    return <span className="badge badge-running">{t("status.running")}</span>;
  }
  if (!installed) {
    return <span className="badge badge-pending">{t("status.notInstalled")}</span>;
  }
  return <span className="badge badge-stopped">{t("status.stopped")}</span>;
}
