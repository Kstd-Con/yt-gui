import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DownloadRecord,
  ProbeItem,
  Settings,
  Stats,
  ToolsStatus,
  UpdateInfo,
  VideoMeta,
} from "./types";

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) =>
    invoke<Settings>("save_settings", { settings }),
  detectTools: () => invoke<ToolsStatus>("detect_tools"),
  checkCore: () => invoke<UpdateInfo>("check_core"),
  installCore: (target: "ytdlp" | "ffmpeg" | "all") =>
    invoke<ToolsStatus>("install_core", { target }),
  pickDirectory: () => invoke<string | null>("pick_directory"),
  pickFile: () => invoke<string | null>("pick_file"),
  probeUrls: (urls: string[]) => invoke<ProbeItem[]>("probe_urls", { urls }),
  createDownloads: (items: VideoMeta[]) =>
    invoke<DownloadRecord[]>("create_downloads", { items }),
  listDownloads: () => invoke<DownloadRecord[]>("list_downloads"),
  stats: () => invoke<Stats>("get_stats"),
  retry: (id: string) => invoke<void>("retry_download", { id }),
  cancel: (id: string) => invoke<void>("cancel_download", { id }),
  remove: (id: string, removeFile: boolean) =>
    invoke<void>("delete_download", { id, removeFile }),
  clear: (onlyFinished: boolean) =>
    invoke<void>("clear_records", { onlyFinished }),
  reveal: (path: string) => invoke<void>("reveal_path", { path }),
  openLog: (id: string) => invoke<void>("open_download_log", { id }),
};

/** 解析阶段：每条链接开始解析 */
export function onProbeStart(
  cb: (p: { url: string; index: number; total: number }) => void,
): Promise<UnlistenFn> {
  return listen<{ url: string; index: number; total: number }>("probe://start", (e) =>
    cb(e.payload),
  );
}

/** 解析阶段：某条链接出结果（成功或失败） */
export function onProbeItem(cb: (item: ProbeItem) => void): Promise<UnlistenFn> {
  return listen<ProbeItem>("probe://item", (e) => cb(e.payload));
}

export function splitUrls(text: string): string[] {
  return Array.from(
    new Set(
      text
        .split(/[\n,\s]+/)
        .map((s) => s.trim())
        .filter((s) => /^https?:\/\//i.test(s)),
    ),
  );
}

export function formatBytes(n?: number | null): string {
  if (!n || n <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatDuration(sec?: number | null): string {
  if (!sec || sec <= 0) return "—";
  const s = Math.round(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`
    : `${m}:${String(r).padStart(2, "0")}`;
}

export function formatViews(n?: number | null): string {
  if (!n || n <= 0) return "—";
  if (n >= 1e8) return `${(n / 1e8).toFixed(1)}亿`;
  if (n >= 1e4) return `${(n / 1e4).toFixed(1)}万`;
  return String(n);
}

export function formatDate(ts?: number | null): string {
  if (!ts) return "—";
  const d = new Date(ts * 1000);
  const p = (x: number) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(
    d.getHours(),
  )}:${p(d.getMinutes())}`;
}

/** macOS 没有官方静态 ffmpeg 包，安装按钮只在 Windows/Linux 显示 */
export const IS_MAC =
  typeof navigator !== "undefined" && /mac/i.test(navigator.platform || navigator.userAgent);
