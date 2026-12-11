import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, formatBytes } from "../api";
import type { ToolsStatus } from "../types";
import type { TFn } from "../i18n";

export type CoreTarget = "ytdlp" | "ffmpeg" | "all";

interface InstallEvent {
  step?: string;
  downloaded?: number;
  total?: number;
  percent?: number;
  done?: boolean;
}

export interface CoreBusy {
  step: string;
  pct: number;
  got: number;
  total: number;
}

/** 一键安装/更新的共用逻辑：监听 tool://install，返回进度与触发函数 */
export function useCoreInstall(
  onDone: (tl: ToolsStatus) => void,
  notify: (msg: string, kind?: "err" | "ok") => void,
  t: TFn,
) {
  const [busy, setBusy] = useState<CoreBusy | null>(null);

  useEffect(() => {
    let alive = true;
    let un: (() => void) | undefined;
    listen<InstallEvent>("tool://install", (e) => {
      if (!alive) return;
      const p = e.payload;
      if (p.done) {
        // 兜底：某一步完成后清掉进度，避免外部触发的安装让进度条停在 100%
        setBusy((prev) => (prev && (prev.step === p.step || prev.step === "all") ? null : prev));
        return;
      }
      setBusy((prev) => ({
        step: p.step ?? prev?.step ?? "ytdlp",
        pct: p.percent ?? 0,
        got: p.downloaded ?? 0,
        total: p.total ?? 0,
      }));
    }).then((fn) => {
      if (alive) un = fn;
      else fn();
    });
    return () => {
      alive = false;
      un?.();
    };
  }, []);

  async function run(target: CoreTarget): Promise<ToolsStatus | null> {
    setBusy({ step: target, pct: 0, got: 0, total: 0 });
    try {
      const tl = await api.installCore(target);
      onDone(tl);
      notify(
        tl.ready ? `${t("status.ready")} · ${t("core.uptodate")}` : t("status.notready"),
        tl.ready ? "ok" : "err",
      );
      return tl;
    } catch (e) {
      notify(String(e), "err");
      return null;
    } finally {
      setBusy(null);
    }
  }

  return { busy, run };
}

/** 下载进度条（安装核心组件时显示） */
export function CoreProgress({ busy, t }: { busy: CoreBusy; t: TFn }) {
  const tool = busy.step === "ffmpeg" ? "ffmpeg" : "yt-dlp";
  const label = busy.step === "all" ? t("core.install") : t("core.progress", { tool });
  return (
    <div className="core-progress">
      <span className="hint">{label}</span>
      <div className="bar" style={{ width: 110 }}>
        <i style={{ width: `${Math.max(busy.pct, 2)}%` }} />
      </div>
      <span className="hint" style={{ minWidth: 96, textAlign: "right" }}>
        {formatBytes(busy.got)} / {formatBytes(busy.total)}
      </span>
    </div>
  );
}
