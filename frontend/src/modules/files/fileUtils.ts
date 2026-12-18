import type { FileEntry } from "@/types/api";

export type FileDialogKind =
  | "new-dir"
  | "new-file"
  | "rename"
  | "permissions"
  | "copy"
  | "move"
  | "delete"
  | "remote-download"
  | "view"
  | "search-content"
  | "favorites"
  | "recycle-bin"
  | "backup";

export interface FileDialogRequest {
  kind: FileDialogKind;
  entry?: FileEntry | null;
  paths?: string[];
}

export type FileFormPayload =
  | { kind: "new-dir"; name: string }
  | { kind: "new-file"; name: string }
  | { kind: "rename"; name: string }
  | { kind: "permissions"; mode: string; protect: boolean }
  | { kind: "copy"; targetDir: string }
  | { kind: "move"; targetDir: string }
  | { kind: "delete"; permanent: boolean }
  | { kind: "remote-download"; url: string; targetDir: string; filename: string };

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || Number.isNaN(bytes)) return "-";
  if (bytes < 1024) return `${bytes.toFixed(2)} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value.toFixed(2)} ${units[unitIndex]}`;
}

export function formatTimestamp(value: string | null | undefined): string {
  if (!value) return "-";
  return value.replace("T", " ").slice(0, 19);
}

export function validateEntryName(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return "Name is required.";
  if (trimmed === "." || trimmed === "..") return "Name cannot be '.' or '..'.";
  if (/[\\/]/.test(trimmed)) return "Name cannot contain path separators.";
  if (trimmed.includes("\0")) return "Name contains invalid characters.";
  if (trimmed.length > 255) return "Name is too long.";
  return null;
}

export function validateMode(mode: string): string | null {
  const trimmed = mode.trim();
  if (!/^[0-7]{3,4}$/.test(trimmed)) {
    return "Use a 3 or 4 digit octal permission, e.g. 755 or 0644.";
  }
  return null;
}

export function joinRemotePath(base: string, name: string): string {
  const cleanBase = base.endsWith("/") ? base.slice(0, -1) : base;
  const cleanName = name.replace(/^\/+/, "");
  return `${cleanBase}/${cleanName}` || "/";
}

export function splitPathSegments(path: string): Array<{ label: string; path: string }> {
  const segments: Array<{ label: string; path: string }> = [];
  let acc = "";
  for (const part of path.split("/").filter(Boolean)) {
    acc += `/${part}`;
    segments.push({ label: part, path: acc });
  }
  return segments;
}

export function describeFileError(err: unknown, fallback: string): string {
  if (err instanceof Error && err.message) return err.message;
  return fallback;
}
