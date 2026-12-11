export interface VideoMeta {
  url: string;
  title: string;
  author?: string | null;
  description?: string | null;
  uploadDate?: string | null;
  thumbnail?: string | null;
  duration?: number | null;
  viewCount?: number | null;
  webpageUrl?: string | null;
  extractor?: string | null;
  resolution?: string | null;
}

export type DownloadStatus =
  | "queued"
  | "downloading"
  | "done"
  | "failed"
  | "canceled";

export interface DownloadRecord {
  id: string;
  url: string;
  title?: string | null;
  author?: string | null;
  description?: string | null;
  uploadDate?: string | null;
  thumbnail?: string | null;
  duration?: number | null;
  webpageUrl?: string | null;
  extractor?: string | null;
  viewCount?: number | null;
  resolution?: string | null;
  filePath?: string | null;
  fileSize?: number | null;
  status: DownloadStatus;
  progress: number;
  speed?: string | null;
  eta?: string | null;
  error?: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface Settings {
  downloadDir: string;
  ytdlpPath: string;
  ffmpegPath: string;
  prefer: "best" | "2160" | "1080" | "720";
  concurrency: number;
  cookieMode: "none" | "browser" | "file";
  cookieBrowser: string;
  cookieFile: string;
  language: "system" | "zh" | "en";
  extraArgs: string;
  writeInfoJson: boolean;
}

export interface ToolInfo {
  available: boolean;
  path: string;
  version: string;
  source: string;
  hint: string;
}

export interface ToolsStatus {
  ytdlp: ToolInfo;
  ffmpeg: ToolInfo;
  ready: boolean;
}

export interface ProbeItem {
  url: string;
  ok: boolean;
  meta: VideoMeta | null;
  error: string | null;
}

export interface Stats {
  total: number;
  done: number;
  bytes: number;
}

export interface UpdateInfo {
  current: string;
  latest: string | null;
  hasUpdate: boolean;
  error: string | null;
}
