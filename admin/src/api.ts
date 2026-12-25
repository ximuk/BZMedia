export const TOKEN_KEY = 'bzmedia-token';
export const USER_KEY = 'bzmedia-user';
export const USER_ID_KEY = 'bzmedia-user-id';

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

export function getToken(): string {
  try {
    return localStorage.getItem(TOKEN_KEY) ?? '';
  } catch {
    return '';
  }
}

export function setSession(token: string, user: string, userId: string): void {
  try {
    localStorage.setItem(TOKEN_KEY, token);
    localStorage.setItem(USER_KEY, user);
    localStorage.setItem(USER_ID_KEY, userId);
  } catch {
    /* 忽略本地存储错误 */
  }
}

export function clearSession(): void {
  try {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(USER_KEY);
    localStorage.removeItem(USER_ID_KEY);
  } catch {
    /* 忽略本地存储错误 */
  }
}

export function getSavedUser(): string {
  try {
    return localStorage.getItem(USER_KEY) ?? '';
  } catch {
    return '';
  }
}

export function getSavedUserId(): string {
  try {
    return localStorage.getItem(USER_ID_KEY) ?? '';
  } catch {
    return '';
  }
}

export async function request<T>(
  path: string,
  options: { method?: string; body?: unknown; token?: string } = {},
): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' };
  const token = options.token ?? getToken();
  if (token) headers['X-Emby-Token'] = token;
  if (options.body !== undefined) headers['Content-Type'] = 'application/json';
  let response: Response;
  try {
    response = await fetch('/emby' + path, {
      method: options.method ?? 'GET',
      headers,
      body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
    });
  } catch {
    throw new ApiError(0, '无法连接 BZMedia 服务，请确认进程正在运行。');
  }
  if (response.status === 401) {
    clearSession();
    throw new ApiError(401, '登录状态已失效，请重新登录。');
  }
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  let data: unknown = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = text;
    }
  }
  if (!response.ok) {
    const error = data && typeof data === 'object' && 'error' in data
      ? String((data as { error: unknown }).error)
      : `请求失败（HTTP ${response.status}）`;
    throw new ApiError(response.status, error);
  }
  return data as T;
}

export interface SystemInfo {
  Id: string;
  ServerName: string;
  ProductName: string;
  Version: string;
  LocalAddress: string;
  OperatingSystem?: string;
  SystemInfo?: { ItemCount?: number; MaxScanHistory?: number; MaxPlaybackHistory?: number };
}

export interface DashboardResult {
  server: { name: string; version: string; online: boolean; uptime_ms: number; address: string };
  stats: { libraries: number; movies: number; episodes: number; items: number; users: number; max_scan_history: number; max_playback_history: number };
  health: { ok: boolean; item_count: number };
  resources: { cpu_percent: number | null; memory_used_bytes: number | null; memory_total_bytes: number | null; disk_used_bytes: number | null; disk_total_bytes: number | null };
  now_playing: PlaybackRecord[];
  activity: { kind: 'scan' | 'playback'; at: number; ok?: boolean; text: string }[];
}

export interface DirectoryBrowseResult {
  path: string;
  parent: string | null;
  directories: { name: string; path: string }[];
}

export interface LibraryView {
  Id: string;
  Name: string;
  Kind?: string;
  CollectionType?: string;
  ChildCount?: number;
}

export interface ItemsResult<T> {
  Items: T[];
  TotalRecordCount: number;
  StartingIndex?: number;
}

export interface ScanTask {
  id: string;
  user_id: string;
  started_at: number;
  finished_at: number | null;
  items: number;
  libraries: number;
  ok: boolean;
  message: string;
}

export interface PlaybackRecord {
  id: string;
  user_id: string;
  user_name: string;
  item_id: string;
  item_name: string;
  action: string;
  position_ticks: number;
  is_paused: boolean;
  at: number;
}

export interface LocalUser {
  Id: string;
  Name: string;
  HasPassword: boolean;
  IsAdministrator: boolean;
  IsDisabled: boolean;
  LibraryIds: string[];
}

export interface AuthenticateResult {
  User: LocalUser;
  AccessToken: string;
  SessionInfo: { Id: string; Client: string; DeviceId: string };
}