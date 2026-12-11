import { useEffect, useMemo, useRef, useState } from "react";
import { IS_MAC, api, splitUrls, formatDuration, formatViews, onProbeItem, onProbeStart } from "../api";
import type { DownloadRecord, ProbeItem, Settings, ToolsStatus, VideoMeta } from "../types";
import { CoreProgress, useCoreInstall } from "../components/CoreInstall";
import type { TFn } from "../i18n";
import {
  IconBolt,
  IconCheck,
  IconDownload,
  IconLink,
  IconPlus,
  IconX,
} from "../components/Icons";

interface Props {
  t: TFn;
  settings: Settings | null;
  tools: ToolsStatus | null;
  records: DownloadRecord[];
  onGoSettings: () => void;
  onQueued: (recs: DownloadRecord[]) => void;
  onToolsUpdate: (tl: ToolsStatus) => void;
  notify: (msg: string, kind?: "err" | "ok") => void;
}

const ST_MAP: Record<string, string> = {
  done: "st.done",
  downloading: "st.downloading",
  queued: "st.queued",
  failed: "st.failed",
  canceled: "st.canceled",
};

function Badge({ t, status }: { t: TFn; status: string }) {
  return (
    <span className={`badge ${status}`}>
      <i className="dot" />
      {t(ST_MAP[status] ?? "st.queued")}
    </span>
  );
}

function upsert(list: ProbeItem[], item: ProbeItem): ProbeItem[] {
  const i = list.findIndex((p) => p.url === item.url);
  if (i === -1) return [...list, item];
  const next = list.slice();
  next[i] = item;
  return next;
}

export function DownloadPage({
  t,
  settings,
  tools,
  records,
  onGoSettings,
  onQueued,
  onToolsUpdate,
  notify,
}: Props) {
  const [text, setText] = useState("");
  const [parsing, setParsing] = useState(false);
  const [pending, setPending] = useState<string[]>([]);
  const [elapsed, setElapsed] = useState(0);
  const [results, setResults] = useState<ProbeItem[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const parseStart = useRef(0);
  const core = useCoreInstall(onToolsUpdate, notify, t);

  // 后端逐条推送解析结果，边解析边出卡片
  useEffect(() => {
    let alive = true;
    const uns: (() => void)[] = [];
    const keep = (p: Promise<() => void>) =>
      p.then((fn) => (alive ? uns.push(fn) : fn()));

    keep(
      onProbeStart(({ url }) =>
        setPending((prev) => (prev.includes(url) ? prev : [...prev, url])),
      ),
    );
    keep(
      onProbeItem((item) => {
        setResults((prev) => upsert(prev, item));
        setPending((prev) => prev.filter((u) => u !== item.url));
        if (item.ok) {
          setSelected((prev) => {
            const next = new Set(prev);
            next.add(item.url);
            return next;
          });
        }
      }),
    );

    return () => {
      alive = false;
      uns.forEach((f) => f());
    };
  }, []);

  // 解析期间显示已用时间，让人知道程序在干活
  useEffect(() => {
    if (!parsing) return;
    const id = window.setInterval(
      () => setElapsed(Math.round((Date.now() - parseStart.current) / 1000)),
      300,
    );
    return () => window.clearInterval(id);
  }, [parsing]);

  const active = useMemo(
    () => records.filter((r) => r.status === "queued" || r.status === "downloading").slice(0, 12),
    [records],
  );

  const ready = !!tools?.ytdlp.available;

  function parse() {
    const urls = splitUrls(text);
    if (!urls.length) {
      notify(t("dl.noValid"), "err");
      return;
    }
    if (!ready) {
      onGoSettings();
      return;
    }
    void runParse(urls);
  }

  async function runParse(urls: string[]) {
    parseStart.current = Date.now();
    setElapsed(0);
    setParsing(true);
    setPending(urls);
    try {
      const res = await api.probeUrls(urls);
      setResults((prev) => res.reduce(upsert, prev));
      setSelected((prev) => {
        const next = new Set(prev);
        for (const r of res) if (r.ok) next.add(r.url);
        return next;
      });
      const bad = res.filter((r) => !r.ok).length;
      if (bad) notify(`${bad} ${t("dl.failed")}`, "err");
      else notify(`${res.length} ${t("dl.preview")}`, "ok");
    } catch (e) {
      notify(String(e), "err");
    } finally {
      setParsing(false);
      setPending([]);
    }
  }

  async function queue() {
    const items: VideoMeta[] = results
      .filter((r) => r.ok && r.meta && selected.has(r.url))
      .map((r) => r.meta as VideoMeta);
    if (!items.length) {
      notify(t("dl.noValid"), "err");
      return;
    }
    try {
      const recs = await api.createDownloads(items);
      onQueued(recs);
      setResults((prev) => prev.filter((r) => !selected.has(r.url)));
      setSelected(new Set());
      notify(`${recs.length} → ${t("dl.queue")}`, "ok");
    } catch (e) {
      notify(String(e), "err");
    }
  }

  function toggle(url: string) {
    setSelected((prev) => {
      const next = new Set(prev);
      next.has(url) ? next.delete(url) : next.add(url);
      return next;
    });
  }

  const okCount = results.filter((r) => r.ok).length;
  const selCount = results.filter((r) => r.ok && selected.has(r.url)).length;

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">{t("dl.title")}</h1>
          <p className="page-sub">{t("dl.subtitle")}</p>
        </div>
        <div className="page-head-actions">
          {settings && (
            <span className="topbar-chip">
              <IconBolt size={13} />
              {settings.prefer === "best"
                ? t("set.quality.best")
                : `${settings.prefer === "2160" ? "4K" : settings.prefer + "P"}`}
              <span style={{ color: "#3a3a48" }}>·</span>
              {settings.concurrency}×
            </span>
          )}
        </div>
      </div>

      {!ready && tools && (
        <div className="card" style={{ marginBottom: 14, borderColor: "rgba(91,108,255,0.35)" }}>
          <div className="card-head">
            <div style={{ flex: 1, minWidth: 0 }}>
              <div className="card-title">
                {tools.ytdlp.available ? t("core.missing.ffmpeg") : t("core.title")}
              </div>
              <div className="card-desc">{t("core.desc")}</div>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flex: "0 0 auto" }}>
              {core.busy ? (
                <CoreProgress busy={core.busy} t={t} />
              ) : (
                <>
                  {!(IS_MAC && tools.ytdlp.available) && (
                    <button
                      className="btn primary"
                      onClick={() => core.run(tools.ytdlp.available ? "ffmpeg" : "all")}
                    >
                      <IconBolt size={14} />
                      {t("core.install")}
                    </button>
                  )}
                  <button className="btn ghost sm" onClick={onGoSettings}>
                    {t("nav.settings")}
                  </button>
                </>
              )}
            </div>
          </div>
        </div>
      )}

      <div className="card">
        <div className="card-head">
          <div>
            <div className="card-title">{t("dl.input.label")}</div>
            <div className="card-desc">{t("dl.input.hint")}</div>
          </div>
          <div className="card-head-right">
            <span className="tag">{splitUrls(text).length} URL</span>
          </div>
        </div>

        <textarea
          className="textarea"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder={t("dl.input.placeholder")}
          spellCheck={false}
        />

        <div className="row" style={{ marginTop: 12 }}>
          <button className="btn primary" onClick={parse} disabled={parsing}>
            {parsing ? <IconBolt size={14} className="spin" /> : <IconLink size={14} />}
            {parsing ? `${t("dl.parsing")} ${elapsed}s` : t("dl.parse")}
          </button>
          <button
            className="btn ghost"
            onClick={() => {
              setText("");
              setResults([]);
              setSelected(new Set());
            }}
          >
            {t("dl.clear")}
          </button>
          <div style={{ marginLeft: "auto", display: "flex", alignItems: "center", gap: 10 }}>
            {okCount > 0 && (
              <span className="hint">
                {t("dl.selected", { n: selCount })} / {okCount}
              </span>
            )}
            <button className="btn" onClick={queue} disabled={!selCount}>
              <IconPlus size={14} />
              {t("dl.addSelected")}
              {selCount > 0 && <span style={{ opacity: 0.7 }}>({selCount})</span>}
            </button>
          </div>
        </div>

        {(results.length > 0 || pending.length > 0) && (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--line-soft)", paddingTop: 12 }}>
            <div className="card-head" style={{ marginBottom: 2 }}>
              <div className="card-title" style={{ fontSize: 12.5 }}>
                {t("dl.preview")}
                {pending.length > 0 && (
                  <span style={{ color: "var(--muted)", fontWeight: 400, marginLeft: 8, fontSize: 11.5 }}>
                    {pending.length} {t("dl.pending")}
                  </span>
                )}
              </div>
              <div className="card-head-right">
                <button className="btn ghost sm" onClick={queue} disabled={!selCount}>
                  {t("dl.addAll")}
                </button>
              </div>
            </div>
            <div className="parse-list">
              {pending.map((url) => (
                <div key={url} className="parse-item pending">
                  <div className="check" />
                  <div className="thumb-wrap">
                    <div className="thumb skeleton" />
                  </div>
                  <div className="parse-body">
                    <div className="line-1 sk-line skeleton" />
                    <div className="line-2" style={{ opacity: 0.5 }}>
                      {url}
                    </div>
                  </div>
                </div>
              ))}
              {results.map((r) => (
                <div
                  key={r.url}
                  className={`parse-item${r.ok ? (selected.has(r.url) ? " sel" : "") : " bad"}`}
                  onClick={() => r.ok && toggle(r.url)}
                >
                  {r.ok ? (
                    <div className={`check${selected.has(r.url) ? " on" : ""}`}>
                      {selected.has(r.url) && <IconCheck size={11} />}
                    </div>
                  ) : (
                    <div className="check" style={{ borderColor: "#5a2a2a" }}>
                      <IconX size={10} color="#ff8080" />
                    </div>
                  )}
                  <div className="thumb-wrap">
                    {r.meta?.thumbnail ? (
                      <img
                        className="thumb"
                        src={r.meta.thumbnail}
                        referrerPolicy="no-referrer"
                        loading="lazy"
                        alt=""
                        onError={(e) => {
                          (e.currentTarget as HTMLImageElement).style.visibility = "hidden";
                        }}
                      />
                    ) : (
                      <div className="thumb" />
                    )}
                    {!!r.meta?.duration && (
                      <span className="thumb-dur">{formatDuration(r.meta.duration)}</span>
                    )}
                  </div>
                  <div className="parse-body">
                    <div className="line-1">{r.meta?.title ?? r.url}</div>
                    <div className="line-2">
                      {r.ok ? (
                        <>
                          {r.meta?.author || "—"} · {r.meta?.uploadDate || "—"} ·{" "}
                          {formatViews(r.meta?.viewCount)}
                        </>
                      ) : (
                        <span style={{ color: "#ff9d9d" }}>{r.error}</span>
                      )}
                    </div>
                    {r.ok && (
                      <div className="row" style={{ gap: 6, marginTop: 3 }}>
                        {r.meta?.resolution && <span className="tag accent">{r.meta.resolution}</span>}
                        {r.meta?.extractor && <span className="tag">{r.meta.extractor}</span>}
                      </div>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-head">
          <div>
            <div className="card-title">
              {t("dl.queue")}
              {active.length > 0 && (
                <span style={{ color: "var(--muted)", fontWeight: 400, marginLeft: 8, fontSize: 11.5 }}>
                  {t("dl.queue.active", { n: active.length })}
                </span>
              )}
            </div>
            <div className="card-desc">{t("dl.queue.hint")}</div>
          </div>
        </div>

        {active.length === 0 ? (
          <div className="empty" style={{ padding: "26px 10px" }}>
            <div className="empty-icon">
              <IconDownload size={20} />
            </div>
            <div className="empty-desc">{t("dl.queue.empty")}</div>
          </div>
        ) : (
          active.map((r) => (
            <div key={r.id} className="queue-item">
              <div className="q-top">
                <Badge t={t} status={r.status} />
                <div className="q-title">{r.title || r.url}</div>
                <div className="q-meta">
                  {r.status === "downloading"
                    ? `${r.progress.toFixed(1)}% · ${r.speed ?? "—"} · ETA ${r.eta ?? "—"}`
                    : t("st.queued")}
                </div>
                <button
                  className="btn ghost sm"
                  title={t("common.cancel")}
                  onClick={() => api.cancel(r.id)}
                >
                  <IconX size={12} />
                </button>
              </div>
              <div className={`bar${r.status === "downloading" ? "" : " warn"}`}>
                <i style={{ width: `${r.status === "downloading" ? Math.max(r.progress, 1) : 4}%` }} />
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
