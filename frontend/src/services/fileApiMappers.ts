import type {
  FileContentResponse,
  FileEntry,
  FileFavorite,
  FileListResponse,
  FileRecycleEntry,
  FileRoot,
  FileSearchMatch,
} from "@/types/api";

/* Raw DTOs mirroring apps/control-plane/src/api/files.rs and crates/file-manager. */

export interface BackendFileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  is_symlink: boolean;
  protected: boolean;
  permissions: string;
  owner: string;
  group: string;
  size: number | null;
  modified: string | null;
}

export interface BackendDirListing {
  path: string;
  parent: string | null;
  entries: BackendFileEntry[];
  total_dirs: number;
  total_files: number;
  page: number;
  per_page: number;
  total: number;
}

export interface BackendDirSize {
  path: string;
  size: number;
  files: number;
  dirs: number;
  truncated: boolean;
}

export interface BackendFilePreview {
  path: string;
  size: number;
  content: string | null;
  is_binary: boolean;
  truncated: boolean;
}

export interface BackendSearchMatch {
  path: string;
  line_number: number;
  line: string;
}

export interface BackendContentSearchResult {
  matches: BackendSearchMatch[];
  scanned_files: number;
  truncated: boolean;
}

export interface BackendNameSearchResult {
  entries: BackendFileEntry[];
  scanned_entries: number;
  truncated: boolean;
}

export interface BackendRecycleItem {
  id: string;
  name: string;
  original_path: string;
  root: string;
  size: number;
  is_dir: boolean;
  deleted_at: string;
}

export interface BackendRecycleBinResponse {
  items: BackendRecycleItem[];
}

export interface BackendFavoriteRecord {
  id: string;
  path: string;
  name: string;
  created_at: string;
}

export interface BackendFileFavoritesResponse {
  favorites: BackendFavoriteRecord[];
}

export interface BackendFileFavoriteResponse {
  favorite: BackendFavoriteRecord;
}

export interface BackendRootsResponse {
  roots: string[];
}

export interface BackendUploadResponse {
  path: string;
  filename: string;
  size: number;
  message: string;
}

export interface BackendOperationResponse {
  node_id?: string;
  execution_target?: string;
  job_id?: string | null;
  queued?: boolean;
  summary?: string;
  output?: string | null;
}

export interface BackendDeleteFilesResponse {
  results: BackendOperationResponse[];
}

function cleanRootPath(path: string): string {
  const trimmed = path.trim();
  if (!trimmed) return "/";
  const normalized = trimmed.replace(/\/+$/, "");
  return normalized || "/";
}

function rootLabel(path: string): string {
  const clean = cleanRootPath(path);
  if (clean === "/") return "Ubuntu root";
  if (clean === "/www") return "WWW root";
  if (clean === "/www/server") return "Server root";
  if (clean === "/var/www/red-union") return "Red Union web";
  if (clean === "/var/www") return "Web root";
  if (clean === "/etc") return "System config";
  if (clean === "/opt/red-union") return "Panel runtime";
  if (clean === "/home") return "Home";
  if (clean === "/root") return "Root home";
  if (clean === "/var/log") return "System logs";
  if (clean === "/tmp") return "Temp";
  const base = clean.split("/").filter(Boolean).pop();
  if (!base) return clean;
  if (base === "www" || base === "wwwroot") return "Web root";
  return base;
}

export function mapFileRoots(roots: string[]): FileRoot[] {
  const seen = new Set<string>();
  const mapped: FileRoot[] = [];
  for (const raw of roots) {
    const path = cleanRootPath(raw);
    if (seen.has(path)) continue;
    seen.add(path);
    mapped.push({ id: path, label: `${rootLabel(path)} (${path})`, path });
  }
  return mapped;
}

export function mapFileEntry(entry: BackendFileEntry): FileEntry {
  return {
    name: entry.name,
    path: entry.path,
    entry_type: entry.is_dir ? "dir" : "file",
    protected: entry.protected,
    mode: entry.permissions,
    owner: entry.owner,
    group: entry.group,
    size_bytes: entry.size,
    modified_at: entry.modified ?? "",
    is_symlink: entry.is_symlink,
  };
}

export function mapDirListing(listing: BackendDirListing, nodeId: string): FileListResponse {
  return {
    node_id: nodeId,
    path: listing.path,
    parent_path: listing.parent,
    entries: listing.entries.map(mapFileEntry),
    total_directories: listing.total_dirs,
    total_files: listing.total_files,
    total_size_bytes: null,
  };
}

export function mapNameSearchResult(
  result: BackendNameSearchResult,
  searchPath: string,
  nodeId: string,
): FileListResponse {
  const entries = result.entries.map(mapFileEntry);
  return {
    node_id: nodeId,
    path: searchPath,
    parent_path: null,
    entries,
    total_directories: entries.filter((e) => e.entry_type === "dir").length,
    total_files: entries.filter((e) => e.entry_type === "file").length,
    total_size_bytes: null,
  };
}

export function mapDirSize(result: BackendDirSize): { path: string; size_bytes: number } {
  return { path: result.path, size_bytes: result.size };
}

export function mapFilePreview(preview: BackendFilePreview): FileContentResponse {
  return {
    path: preview.path,
    content: preview.content ?? "",
    truncated: preview.truncated,
    size_bytes: preview.size,
    is_binary: preview.is_binary,
  };
}

export function mapContentSearchMatches(
  result: BackendContentSearchResult,
  suffixes?: string,
): { matches: FileSearchMatch[]; truncated: boolean } {
  const suffixList = (suffixes ?? "")
    .split(",")
    .map((s) => s.trim().replace(/^\./, "").toLowerCase())
    .filter(Boolean);
  const matches: FileSearchMatch[] = [];
  for (const match of result.matches) {
    if (suffixList.length > 0) {
      const file = match.path.split("/").pop() ?? "";
      const dot = file.lastIndexOf(".");
      const ext = dot >= 0 ? file.slice(dot + 1).toLowerCase() : "";
      if (!suffixList.includes(ext)) continue;
    }
    matches.push({
      path: match.path,
      name: match.path.split("/").pop() ?? match.path,
      line_number: match.line_number,
      preview: match.line,
    });
  }
  return { matches, truncated: result.truncated };
}

export function mapRecycleItem(item: BackendRecycleItem): FileRecycleEntry {
  return {
    id: item.id,
    original_path: item.original_path,
    name: item.name,
    entry_type: item.is_dir ? "dir" : "file",
    size_bytes: item.size,
    deleted_at: item.deleted_at,
  };
}

export function mapFavorite(record: BackendFavoriteRecord): FileFavorite {
  return { id: record.id, path: record.path, label: record.name };
}

export function mapFavorites(records: BackendFavoriteRecord[]): FileFavorite[] {
  return records.map(mapFavorite);
}

export function fileNameFromPath(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  const base = trimmed.split("/").pop();
  return base || trimmed || "/";
}

export function joinRemotePathClient(base: string, child: string): string {
  if (child.startsWith("/")) return child;
  const trimmedBase = base.replace(/\/+$/, "");
  return `${trimmedBase}/${child.replace(/^\/+/, "")}`;
}

export function filenameFromUrl(rawUrl: string): string {
  try {
    const url = new URL(rawUrl);
    const last = url.pathname.split("/").filter(Boolean).pop();
    if (last) return decodeURIComponent(last);
  } catch {
    // Fall through to a deterministic fallback name.
  }
  return "download.bin";
}

export async function fileToBase64(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x4000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}
