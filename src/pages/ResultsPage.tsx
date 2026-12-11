import { useMemo, useState } from "react";
import { api, formatBytes, formatDate, formatDuration, formatViews } from "../api";
import type { DownloadRecord } from "../types";
import type { TFn } from "../i18n";
import {
  IconAlert,
  IconFolder,
  IconLibrary,
  IconLink,
  IconPlay,
  IconRefresh,
  IconTrash,
} from "../components/Icons";

interface Props {
  t: TFn;
  records: DownloadRecord[];
  onReload: () => Promise<void>;
  notify: (msg: string, kind?: "err" | "ok") => void;
}

const ST_MAP: Record<string, string> = {
  done: "st.done",
  downloading: "st.downloading",
  queued: "st.queued",
  failed: "st.failed",
  canceled: "st.canceled",
};

type Filter = "all" | "active" | "done" | "failed";

export function ResultsPage({ t, records, onReload, notify }: Props) {
  const [filter, setFilter] = useState<Filter>("all");
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [confirmDel, setConfirmDel] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const stats = useMemo(() => {
    const done = records.filter((r) => r.status === "done");
    return {
      total: records.length,
      done: done.length,
      bytes: done.reduce((s, r) => s + (r.fileSize ?? 0), 0),
    };
  }, [records]);

  const list = useMemo(() => {
    switch (filter) {
      case "active":
        return records.filter((r) => r.status === "downloading" || r.status === "queued");
      case "done":
        return records.filter((r) => r.status === "done");
      case "failed":
        return records.filter((r) => r.status === "failed" || r.status === "canceled");
      default:
        return records;
    }
  }, [records, filter]);

  const filters: { key: Filter; label: string; count: number }[] = [
    { key: "all", label: t("res.filter.all"), count: records.length },
    {
      key: "active",
      label: t("res.filter.active"),
      count: records.filter((r) => r.status === "downloading" || r.status === "queued").length,
    },
    { key: "done", label: t("res.filter.done"), count: stats.done },
    {
      key: "failed",
      label: t("res.filter.failed"),
      count: records.filter((r) => r.status === "failed" || r.status === "canceled").length,
    },
  ];

  async function del(id: string, removeFile: boolean) {
    setBusy(id);
    try {
      await api.remove(id, removeFile);
      await onReload();
      setConfirmDel(null);
      notify(t("common.saved"), "ok");
    } catch (e) {
      notify(String(e), "err");
    } finally {
      setBusy(null);
    }
  }

  async function retry(id: string) {
    setBusy(id);
    try {
      await api.retry(id);
      await onReload();
    } catch (e) {
      notify(String(e), "err");
    } finally {
      setBusy(null);
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      notify(t("common.copied"), "ok");
    } catch {
      notify(text, "ok");
    }
  }

  const statCards = [
    { label: t("res.stat.total"), value: String(stats.total), sub: t("res.filter.all") },
    { label: t("res.stat.done"), value: String(stats.done), sub: `${stats.total ? Math.round((stats.done / stats.total) * 100) : 0}%` },
    { label: t("res.stat.bytes"), value: formatBytes(stats.bytes), sub: "SQLite" },
  ];

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">{t("res.title")}</h1>
          <p className="page-sub">{t("res.subtitle")}</p>
        </div>
        <div className="page-head-actions">
          <button
            className="btn ghost"
            onClick={async () => {
              await api.clear(true);
              await onReload();
            }}
            disabled={!records.some((r) => r.status === "done" || r.status === "failed")}
          >
            <IconTrash size={13} />
            {t("res.action.clearFinished")}
          </button>
        </div>
      </div>

      <div className="grid-3" style={{ marginBottom: 14 }}>
        {statCards.map((s) => (
          <div className="card" key={s.label} style={{ padding: "14px 16px" }}>
            <div className="hint" style={{ marginBottom: 6 }}>
              {s.label}
            </div>
            <div style={{ display: "flex", alignItems: "baseline", gap: 8 }}>
              <div style={{ fontSize: 22, fontWeight: 650, letterSpacing: "-0.4px" }}>{s.value}</div>
              <div className="hint">{s.sub}</div>
            </div>
          </div>
        ))}
      </div>

      <div className="card" style={{ padding: 0 }}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            padding: "12px 16px",
            borderBottom: "1px solid var(--line-soft)",
          }}
        >
          <div className="segmented">
            {filters.map((f) => (
              <button
                key={f.key}
                className={filter === f.key ? "on" : ""}
                onClick={() => setFilter(f.key)}
              >
                {f.label}
                {f.count > 0 && (
                  <span style={{ color: "var(--muted)", marginLeft: 5, fontSize: 11 }}>{f.count}</span>
                )}
              </button>
            ))}
          </div>
          <div style={{ marginLeft: "auto" }} className="hint">
            {list.length} / {records.length}
          </div>
        </div>

        {list.length === 0 ? (
          <div className="empty">
            <div className="empty-icon">
              <IconLibrary size={20} />
            </div>
            <div className="empty-title">{t("res.empty.title")}</div>
            <div className="empty-desc">{t("res.empty.desc")}</div>
          </div>
        ) : (
          <div style={{ padding: 10, display: "flex", flexDirection: "column", gap: 8 }}>
            {list.map((r) => {
              const isOpen = expanded.has(r.id);
              const delPending = confirmDel === r.id;
              return (
                <div key={r.id} className="res-item">
                  <div className="thumb-wrap" style={{ flex: "0 0 auto" }}>
                    {r.thumbnail ? (
                      <img
                        className="res-cover"
                        src={r.thumbnail}
                        referrerPolicy="no-referrer"
                        loading="lazy"
                        alt=""
                        style={{ width: 148, height: 84 }}
                        onError={(e) => {
                          (e.currentTarget as HTMLImageElement).style.visibility = "hidden";
                        }}
                      />
                    ) : (
                      <div className="res-cover" />
                    )}
                    {!!r.duration && <span className="thumb-dur">{formatDuration(r.duration)}</span>}
                  </div>

                  <div className="res-body">
                    <div className="row" style={{ gap: 8, alignItems: "flex-start" }}>
                      <div className="res-title" style={{ flex: 1 }} title={r.title ?? ""}>
                        {r.title || r.url}
                      </div>
                      <span className={`badge ${r.status}`} style={{ flex: "0 0 auto" }}>
                        <i className="dot" />
                        {t(ST_MAP[r.status] ?? "st.queued")}
                      </span>
                    </div>

                    <div className="res-metaline">
                      <span>
                        {t("res.meta.author")} <b>{r.author || "—"}</b>
                      </span>
                      <span>
                        {t("res.meta.date")} <b>{r.uploadDate || "—"}</b>
                      </span>
                      {r.resolution && (
                        <span>
                          {t("res.meta.resolution")} <b>{r.resolution}</b>
                        </span>
                      )}
                      {!!r.fileSize && (
                        <span>
                          {t("res.meta.size")} <b>{formatBytes(r.fileSize)}</b>
                        </span>
                      )}
                      {r.extractor && (
                        <span>
                          {t("res.meta.source")} <b>{r.extractor}</b>
                        </span>
                      )}
                      {!!r.viewCount && (
                        <span>
                          {t("res.meta.views")} <b>{formatViews(r.viewCount)}</b>
                        </span>
                      )}
                      <span>
                        {formatDate(r.createdAt)}
                      </span>
                    </div>

                    {r.description && (
                      <>
                        <div className={`res-desc${isOpen ? " open" : ""}`}>{r.description}</div>
                        <button
                          className="btn ghost sm"
                          style={{ alignSelf: "flex-start", height: 20, padding: "0 2px", color: "#7f8cff" }}
                          onClick={() =>
                            setExpanded((prev) => {
                              const n = new Set(prev);
                              n.has(r.id) ? n.delete(r.id) : n.add(r.id);
                              return n;
                            })
                          }
                        >
                          {isOpen ? t("res.action.collapse") : t("res.action.expand")}
                        </button>
                      </>
                    )}

                    {r.thumbnail && (
                      <div
                        className="res-coverlink"
                        title={r.thumbnail}
                        onClick={() => copy(r.thumbnail!)}
                      >
                        <IconLink size={11} style={{ verticalAlign: -1, marginRight: 4 }} />
                        {r.thumbnail}
                      </div>
                    )}

                    {r.status === "downloading" && (
                      <div className="row" style={{ gap: 8, marginTop: 2 }}>
                        <div className="bar" style={{ flex: 1 }}>
                          <i style={{ width: `${Math.max(r.progress, 1)}%` }} />
                        </div>
                        <span className="hint" style={{ minWidth: 108, textAlign: "right" }}>
                          {r.progress.toFixed(1)}% · {r.speed ?? "—"} · {r.eta ?? "—"}
                        </span>
                      </div>
                    )}

                    {r.status === "failed" && r.error && (
                      <div className="notice err" style={{ padding: "6px 9px", marginTop: 2 }}>
                        <IconAlert size={13} style={{ flex: "0 0 auto", marginTop: 1 }} />
                        <span className="ellipsis" title={r.error}>
                          {r.error}
                        </span>
                      </div>
                    )}

                    {r.status === "done" && r.filePath && (
                      <div className="hint ellipsis" title={r.filePath}>
                        <IconPlay size={11} style={{ verticalAlign: -1, marginRight: 4 }} />
                        {r.filePath}
                      </div>
                    )}
                  </div>

                  <div className="res-actions">
                    {r.status === "done" && r.filePath && (
                      <button className="btn sm" onClick={() => api.reveal(r.filePath!)}>
                        <IconFolder size={12} />
                        {t("res.action.reveal")}
                      </button>
                    )}
                    {(r.status === "failed" || r.status === "canceled") && (
                      <button className="btn sm" onClick={() => retry(r.id)} disabled={busy === r.id}>
                        <IconRefresh size={12} />
                        {t("common.retry")}
                      </button>
                    )}
                    {r.status === "failed" && (
                      <button
                        className="btn sm"
                        onClick={() =>
                          api.openLog(r.id).catch(() => notify(t("res.log.none"), "err"))
                        }
                      >
                        {t("res.action.log")}
                      </button>
                    )}
                    {r.status === "downloading" || r.status === "queued" ? (
                      <button className="btn sm" onClick={() => api.cancel(r.id)}>
                        {t("common.cancel")}
                      </button>
                    ) : delPending ? (
                      <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                        <button
                          className="btn sm danger"
                          onClick={() => del(r.id, true)}
                          disabled={busy === r.id}
                        >
                          {t("res.action.deleteFile")}
                        </button>
                        <button className="btn sm" onClick={() => setConfirmDel(null)}>
                          {t("common.cancel")}
                        </button>
                      </div>
                    ) : (
                      <button className="btn sm danger" onClick={() => setConfirmDel(r.id)}>
                        <IconTrash size={12} />
                        {t("res.action.delete")}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
