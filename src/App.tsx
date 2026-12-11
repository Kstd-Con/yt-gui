import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { makeT, resolveLang } from "./i18n";
import type { DownloadRecord, Settings, ToolsStatus, UpdateInfo } from "./types";
import { Sidebar, type PageKey } from "./components/Sidebar";
import { DownloadPage } from "./pages/DownloadPage";
import { ResultsPage } from "./pages/ResultsPage";
import { SettingsPage } from "./pages/SettingsPage";
import "./styles.css";

export default function App() {
  const [page, setPage] = useState<PageKey>("download");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [tools, setTools] = useState<ToolsStatus | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [records, setRecords] = useState<DownloadRecord[]>([]);
  const [toast, setToast] = useState<{ msg: string; kind: "ok" | "err" } | null>(null);
  const toastTimer = useRef<number | null>(null);

  const lang = resolveLang(settings?.language ?? "system");
  const t = useMemo(() => makeT(lang), [lang]);

  const notify = useCallback((msg: string, kind: "ok" | "err" = "ok") => {
    setToast({ msg, kind });
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const reloadTools = useCallback(async () => {
    const tl = await api.detectTools();
    setTools(tl);
  }, []);

  const checkUpdate = useCallback(async () => {
    try {
      setUpdate(await api.checkCore());
    } catch {
      /* 网络异常时静默，不打扰用户 */
    }
  }, []);

  const reloadRecords = useCallback(async () => {
    const recs = await api.listDownloads();
    setRecords(recs);
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const [s, tl, recs] = await Promise.all([
          api.getSettings(),
          api.detectTools(),
          api.listDownloads(),
        ]);
        setSettings(s);
        setTools(tl);
        setRecords(recs);
        if (tl.ytdlp.available) void checkUpdate();
      } catch (e) {
        notify(String(e), "err");
      }
    })();
  }, [notify, checkUpdate]);

  useEffect(() => {
    let un: (() => void) | undefined;
    let alive = true;
    listen<DownloadRecord>("download://update", (e) => {
      const rec = e.payload;
      setRecords((prev) => {
        const i = prev.findIndex((r) => r.id === rec.id);
        if (i === -1) return [rec, ...prev];
        const next = prev.slice();
        next[i] = rec;
        return next;
      });
    }).then((fn) => {
      if (alive) un = fn;
      else fn();
    });
    return () => {
      alive = false;
      un?.();
    };
  }, []);

  const activeCount = records.filter(
    (r) => r.status === "downloading" || r.status === "queued",
  ).length;

  const pageLabel =
    page === "download"
      ? t("nav.download")
      : page === "results"
        ? t("nav.results")
        : t("nav.settings");

  return (
    <div className="shell">
      <Sidebar page={page} onChange={setPage} t={t} tools={tools} activeCount={activeCount} />

      <div className="main">
        <header className="topbar">
          <div className="crumb">
            {t("nav.group")} <span style={{ opacity: 0.4, margin: "0 6px" }}>/</span>{" "}
            <b>{pageLabel}</b>
          </div>
          <div className="topbar-right">
            <span className="topbar-chip">
              <i className={`dot ${tools?.ready ? "ok" : "bad"}`} />
              {tools ? (tools.ready ? t("status.ready") : t("status.notready")) : t("status.checking")}
            </span>
            {update?.hasUpdate && (
              <button
                className="topbar-chip"
                style={{ color: "#ffd479", borderColor: "rgba(255,212,121,0.35)" }}
                onClick={() => setPage("settings")}
                title={t("core.check")}
              >
                {t("core.hasupdate")} {update.latest}
              </button>
            )}
            {activeCount > 0 && (
              <span className="topbar-chip" style={{ color: "#a8b0ff" }}>
                {t("dl.queue.active", { n: activeCount })}
              </span>
            )}
          </div>
        </header>

        <main className="content">
          {settings && page === "download" && (
            <DownloadPage
              t={t}
              settings={settings}
              tools={tools}
              records={records}
              onGoSettings={() => setPage("settings")}
              onToolsUpdate={setTools}
              onQueued={(recs) =>
                setRecords((prev) => {
                  const ids = new Set(recs.map((r) => r.id));
                  return [...recs, ...prev.filter((r) => !ids.has(r.id))];
                })
              }
              notify={notify}
            />
          )}
          {page === "results" && (
            <ResultsPage t={t} records={records} onReload={reloadRecords} notify={notify} />
          )}
          {settings && page === "settings" && (
            <SettingsPage
              t={t}
              settings={settings}
              tools={tools}
              update={update}
              onSaved={(s) => setSettings(s)}
              onRefreshTools={reloadTools}
              onToolsUpdate={setTools}
              onCheckUpdate={checkUpdate}
              notify={notify}
            />
          )}
        </main>
      </div>

      {toast && <div className={`toast${toast.kind === "err" ? " err" : ""}`}>{toast.msg}</div>}
    </div>
  );
}
