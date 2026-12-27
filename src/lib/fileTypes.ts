import type { FileTypeKey } from "../types/vault";

export interface FileTypeSpec {
  id: FileTypeKey;
  label: string;
  icon: string;
  color: string;
}

export const FILE_TYPES: FileTypeSpec[] = [
  { id: "image", label: "图片", icon: "photos", color: "#ec4899" },
  { id: "video", label: "视频", icon: "playBox", color: "#60a5fa" },
  { id: "doc", label: "文档", icon: "tray", color: "#f472b6" },
  { id: "model3d", label: "3D 模型", icon: "cube3d", color: "#22d3ee" },
  { id: "project", label: "工程", icon: "layers", color: "#a78bfa" },
  { id: "audio", label: "音频", icon: "audio", color: "#f59e0b" },
];

export const FORMAT_ACCENT: Record<string, string> = {
  PNG: "#ec4899",
  JPG: "#ec4899",
  WEBP: "#ec4899",
  GIF: "#f472b6",
  RAW: "#10b981",
  DNG: "#10b981",
  SVG: "#06b6d4",
  TIFF: "#f59e0b",
  MP4: "#60a5fa",
  MOV: "#818cf8",
  MKV: "#60a5fa",
  WEBM: "#38bdf8",
  DOCX: "#60a5fa", DOC: "#60a5fa", ODS: "#10b981", RTF: "#93c5fd",
  XML: "#fbbf24", YAML: "#a78bfa", YML: "#a78bfa", LOG: "#94a3b8", INI: "#94a3b8", TOML: "#94a3b8",
  PDF: "#f43f5e",
  XLSX: "#10b981",
  XLS: "#10b981",
  CSV: "#34d399",
  PPTX: "#f97316",
  PPT: "#f97316",
  TXT: "#f472b6",
  MD: "#94a3b8",
  JSON: "#a78bfa",
  BLEND: "#22d3ee",
  GLB: "#06b6d4",
  FBX: "#22d3ee",
  OBJ: "#38bdf8",
  PSD: "#6366f1",
  AEP: "#a855f7",
  FIG: "#ec4899",
  AI: "#f97316",
  WAV: "#f59e0b",
  MP3: "#fbbf24",
  FLAC: "#f59e0b",
};

export const FILTER_FORMATS = [
  "PNG",
  "JPG",
  "RAW",
  "MOV",
  "MP4",
  "PDF", "DOCX", "DOC", "XLS", "ODS", "CSV", "PPT", "MD", "JSON",
  "YAML", "YML", "XML", "LOG", "INI", "TOML", "RTF",
  "XLSX",
  "PPTX",
  "TXT",
  "BLEND",
  "WAV",
  "PSD",
];

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatDuration(sec?: number | null): string {
  if (sec == null || Number.isNaN(sec)) return "";
  const total = Math.max(0, Math.round(sec));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}
