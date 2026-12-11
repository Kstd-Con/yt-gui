import { useEffect, useState } from "react";
import { api, IS_MAC } from "../api";
import type { Settings, ToolsStatus, UpdateInfo } from "../types";
import type { TFn } from "../i18n";
import { CoreProgress, useCoreInstall } from "../components/CoreInstall";
import {
  IconAlert,
  IconBolt,
  IconCheck,
  IconDownload,
  IconFolder,
  IconRefresh,
} from "../components/Icons";

interface Props {
  t: TFn;
  settings: Settings;
  tools: ToolsStatus | null;
  update: UpdateInfo | null;
  onSaved: (s: Settings) => void;
  onRefreshTools: () => Promise<void>;
  onToolsUpdate: (tl: ToolsStatus) => void;
  onCheckUpdate: () => Promise<void>;
  notify: (msg: string, kind?: "err" | "ok") => void;
}

const BROWSERS = ["chrome", "safari", "edge", "firefox", "brave", "chromium", "opera", "vivaldi"];

function ToolStatus({ ok, hint, path }: { ok: boolean; hint: string; path: string }) {
  return (
    <div>
      <div className="tool-name">
        <i className={`dot ${ok ? "ok" : "bad"}`} />
        {hint}
      </div>
      {path && <div className="tool-path">{path}</div>}
    </div>
  );
}

export function SettingsPage({
  t,
  settings,
  tools,
  update,
  onSaved,
  onRefreshTools,
  onToolsUpdate,
  onCheckUpdate,
  notify,
}: Props) {
  const [draft, setDraft] = useState<Settings>(settings);
  const [saving, setSaving] = useState(false);
  const core = useCoreInstall(onToolsUpdate, notify, t);

  useEffect(() => setDraft(settings), [settings]);

  function patch(p: Partial<Settings>) {
    setDraft((d) => ({ ...d, ...p }));
  }

  async function save(next?: Partial<Settings>) {
    const payload = { ...draft, ...next };
    setSaving(true);
    try {
      const saved = await api.saveSettings(payload);
      setDraft(saved);
      onSaved(saved);
      notify(t("common.saved"), "ok");
    } catch (e) {
      notify(String(e), "err");
    } finally {
      setSaving(false);
    }
  }

  const yt = tools?.ytdlp;
  const ff = tools?.ffmpeg;

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">{t("set.title")}</h1>
          <p className="page-sub">{t("set.subtitle")}</p>
        </div>
        <div className="page-head-actions">
          <button className="btn ghost" onClick={() => onCheckUpdate()}>
            <IconDownload size={13} />
            {t("core.check")}
          </button>
          <button className="btn ghost" onClick={() => onRefreshTools()}>
            <IconRefresh size={13} />
            {t("set.detect")}
          </button>
          <button className="btn primary" onClick={() => save()} disabled={saving}>
            <IconCheck size={14} />
            {saving ? t("common.saving") : t("common.save")}
          </button>
        </div>
      </div>

      <div className="card">
        <div className="card-head">
          <div>
            <div className="card-title">{t("set.core")}</div>
            <div className="card-desc">{t("set.core.desc")}</div>
          </div>
        </div>

        <div className="tool-row">
          <ToolStatus
            ok={!!yt?.available}
            hint={
              yt?.available
                ? `yt-dlp ${yt.version}${
                    update?.hasUpdate && update.latest ? ` → ${update.latest}` : ""
                  }`
                : `yt-dlp · ${t("set.notfound")}`
            }
            path={yt?.path || yt?.hint || ""}
          />
          <div className="tool-actions">
            {core.busy && core.busy.step !== "ffmpeg" ? (
              <CoreProgress busy={core.busy} t={t} />
            ) : (
              <>
                {(!yt?.available || (update?.hasUpdate && update.latest)) && (
                  <button
                    className="btn sm primary"
                    onClick={() => core.run(!yt?.available ? "all" : "ytdlp")}
                  >
                    {yt?.available ? <IconDownload size={12} /> : <IconBolt size={12} />}
                    {yt?.available && update?.latest
                      ? t("core.update", { v: update.latest })
                      : t("core.install")}
                  </button>
                )}
                {yt?.available && (
                  <button
                    className="btn sm"
                    title={t("core.reinstall")}
                    onClick={() => core.run("ytdlp")}
                  >
                    <IconRefresh size={12} />
                  </button>
                )}
                <button
                  className="btn sm"
                  onClick={async () => {
                    const p = await api.pickFile();
                    if (p) {
                      patch({ ytdlpPath: p });
                      await save({ ytdlpPath: p });
                      await onRefreshTools();
                    }
                  }}
                >
                  {t("set.manual")}
                </button>
              </>
            )}
          </div>
        </div>

        <div className="tool-row">
          <ToolStatus
            ok={!!ff?.available}
            hint={ff?.available ? `ffmpeg ${ff.version}` : `ffmpeg · ${t("set.notfound")}`}
            path={ff?.path || ff?.hint || ""}
          />
          <div className="tool-actions">
            {core.busy && core.busy.step === "ffmpeg" ? (
              <CoreProgress busy={core.busy} t={t} />
            ) : (
              <>
                {!ff?.available && !IS_MAC && (
                  <button className="btn sm primary" onClick={() => core.run("ffmpeg")}>
                    <IconBolt size={12} />
                    {t("core.install")}
                  </button>
                )}
                {ff?.available && !IS_MAC && (
                  <button
                    className="btn sm"
                    title={t("core.reinstall")}
                    onClick={() => core.run("ffmpeg")}
                  >
                    <IconRefresh size={12} />
                  </button>
                )}
                <button
                  className="btn sm"
                  onClick={async () => {
                    const p = await api.pickFile();
                    if (p) {
                      patch({ ffmpegPath: p });
                      await save({ ffmpegPath: p });
                      await onRefreshTools();
                    }
                  }}
                >
                  {t("set.manual")}
                </button>
              </>
            )}
          </div>
        </div>

        <div className="hint" style={{ marginTop: 2 }}>
          {update?.latest
            ? `${update.hasUpdate ? t("core.hasupdate") : t("core.uptodate")} · ${update.latest}`
            : update?.error
              ? `${t("set.detect")}: ${update.error}`
              : ""}
        </div>

        {!ff?.available && (
          <div className="notice warn" style={{ marginTop: 10 }}>
            <IconAlert size={14} style={{ flex: "0 0 auto", marginTop: 1 }} />
            <span>{t("core.macffmpeg")}</span>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-head">
          <div className="card-title">{t("set.pref")}</div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.dir")}</div>
          <div className="setting-ctrl">
            <div className="row">
              <input
                className="input"
                value={draft.downloadDir}
                onChange={(e) => patch({ downloadDir: e.target.value })}
                spellCheck={false}
              />
              <button
                className="btn"
                onClick={async () => {
                  const p = await api.pickDirectory();
                  if (p) patch({ downloadDir: p });
                }}
              >
                <IconFolder size={13} />
                {t("common.choose")}
              </button>
            </div>
            <div className="hint">{t("set.dir.hint")}</div>
          </div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.quality")}</div>
          <div className="setting-ctrl">
            <div className="segmented">
              {[
                { k: "best", l: t("set.quality.best") },
                { k: "2160", l: "4K" },
                { k: "1080", l: "1080P" },
                { k: "720", l: "720P" },
              ].map((o) => (
                <button
                  key={o.k}
                  className={draft.prefer === o.k ? "on" : ""}
                  onClick={() => patch({ prefer: o.k as Settings["prefer"] })}
                >
                  {o.l}
                </button>
              ))}
            </div>
            <div className="hint">{t("set.quality.hint")}</div>
          </div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.concurrency")}</div>
          <div className="setting-ctrl">
            <div className="segmented">
              {[1, 2, 3, 4].map((n) => (
                <button
                  key={n}
                  className={draft.concurrency === n ? "on" : ""}
                  onClick={() => patch({ concurrency: n })}
                >
                  {n}
                </button>
              ))}
            </div>
            <div className="hint">{t("set.concurrency.hint")}</div>
          </div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.infoJson")}</div>
          <div className="setting-ctrl">
            <label className="row" style={{ gap: 8, cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={draft.writeInfoJson}
                onChange={(e) => patch({ writeInfoJson: e.target.checked })}
                style={{ width: 15, height: 15, accentColor: "#5b6cff" }}
              />
              <span className="hint">.info.json</span>
            </label>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-head">
          <div>
            <div className="card-title">{t("set.cookie")}</div>
            <div className="card-desc">{t("set.cookie.desc")}</div>
          </div>
        </div>

        <div className="setting-row">
          <div className="setting-label">Mode</div>
          <div className="setting-ctrl">
            <div className="segmented">
              {[
                { k: "none", l: t("set.cookie.none") },
                { k: "browser", l: t("set.cookie.browser") },
                { k: "file", l: t("set.cookie.file") },
              ].map((o) => (
                <button
                  key={o.k}
                  className={draft.cookieMode === o.k ? "on" : ""}
                  onClick={() => patch({ cookieMode: o.k as Settings["cookieMode"] })}
                >
                  {o.l}
                </button>
              ))}
            </div>
          </div>
        </div>

        {draft.cookieMode === "browser" && (
          <div className="setting-row">
            <div className="setting-label">{t("set.cookie.browser.label")}</div>
            <div className="setting-ctrl">
              <select
                className="select"
                value={draft.cookieBrowser}
                onChange={(e) => patch({ cookieBrowser: e.target.value })}
                style={{ maxWidth: 220 }}
              >
                {BROWSERS.map((b) => (
                  <option key={b} value={b} style={{ background: "#17171d" }}>
                    {b}
                  </option>
                ))}
              </select>
              <div className="hint">从本机浏览器读取登录态，Safari 需允许访问系统钥匙串。</div>
            </div>
          </div>
        )}

        {draft.cookieMode === "file" && (
          <div className="setting-row">
            <div className="setting-label">{t("set.cookie.file.label")}</div>
            <div className="setting-ctrl">
              <div className="row">
                <input
                  className="input"
                  value={draft.cookieFile}
                  onChange={(e) => patch({ cookieFile: e.target.value })}
                  placeholder="~/Downloads/cookies.txt"
                  spellCheck={false}
                />
                <button
                  className="btn"
                  onClick={async () => {
                    const p = await api.pickFile();
                    if (p) patch({ cookieFile: p });
                  }}
                >
                  {t("common.choose")}
                </button>
              </div>
              <div className="hint">{t("set.cookie.file.hint")}</div>
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-head">
          <div className="card-title">{t("set.lang")}</div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.lang")}</div>
          <div className="setting-ctrl">
            <div className="segmented">
              {[
                { k: "system", l: t("set.lang.system") },
                { k: "zh", l: "中文" },
                { k: "en", l: "English" },
              ].map((o) => (
                <button
                  key={o.k}
                  className={draft.language === o.k ? "on" : ""}
                  onClick={() => {
                    patch({ language: o.k as Settings["language"] });
                    save({ language: o.k as Settings["language"] });
                  }}
                >
                  {o.l}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="setting-row">
          <div className="setting-label">{t("set.extra")}</div>
          <div className="setting-ctrl">
            <input
              className="input"
              value={draft.extraArgs}
              onChange={(e) => patch({ extraArgs: e.target.value })}
              placeholder="--proxy http://127.0.0.1:7890"
              spellCheck={false}
            />
            <div className="hint">{t("set.extra.hint")}</div>
          </div>
        </div>
      </div>

      <div className="row" style={{ marginTop: 14, justifyContent: "flex-end" }}>
        <button className="btn" onClick={() => setDraft(settings)} disabled={saving}>
          {t("common.cancel")}
        </button>
        <button className="btn primary" onClick={() => save()} disabled={saving}>
          <IconCheck size={14} />
          {saving ? t("common.saving") : t("common.save")}
        </button>
      </div>
    </div>
  );
}
