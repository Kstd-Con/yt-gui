import type { ReactNode } from "react";
import { IconLogo, IconDownload, IconLibrary, IconSettings } from "./Icons";
import type { TFn } from "../i18n";
import type { ToolsStatus } from "../types";

export type PageKey = "download" | "results" | "settings";

interface Props {
  page: PageKey;
  onChange: (p: PageKey) => void;
  t: TFn;
  tools: ToolsStatus | null;
  activeCount: number;
}

export function Sidebar({ page, onChange, t, tools, activeCount }: Props) {
  const items: { key: PageKey; label: string; icon: ReactNode; badge?: number }[] = [
    { key: "download", label: t("nav.download"), icon: <IconDownload size={16} />, badge: activeCount },
    { key: "results", label: t("nav.results"), icon: <IconLibrary size={16} /> },
    { key: "settings", label: t("nav.settings"), icon: <IconSettings size={16} /> },
  ];

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">
          <IconLogo size={17} />
        </div>
        <div style={{ minWidth: 0 }}>
          <div className="brand-name">{t("app.name")}</div>
          <div className="brand-tag">{t("app.tagline")}</div>
        </div>
      </div>

      <div className="nav-group-label">{t("nav.group")}</div>
      <nav className="nav">
        {items.map((it) => (
          <button
            key={it.key}
            className={`nav-item${page === it.key ? " active" : ""}`}
            onClick={() => onChange(it.key)}
          >
            {it.icon}
            <span>{it.label}</span>
            {!!it.badge && it.badge > 0 && <span className="nav-badge">{it.badge}</span>}
          </button>
        ))}
      </nav>

      <div className="sidebar-foot">
        <div className="tool-dot-row">
          <i className={`dot ${tools?.ytdlp.available ? "ok" : "bad"}`} />
          <span style={{ color: tools?.ytdlp.available ? undefined : "#7a7a8a" }}>
            yt-dlp {tools?.ytdlp.available ? tools.ytdlp.version : "—"}
          </span>
        </div>
        <div className="tool-dot-row">
          <i className={`dot ${tools?.ffmpeg.available ? "ok" : "bad"}`} />
          <span>ffmpeg {tools?.ffmpeg.available ? tools.ffmpeg.version : "—"}</span>
        </div>
      </div>
    </aside>
  );
}
