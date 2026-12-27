export interface UserDto {
  id: string;
  name: string;
  hasPassword: boolean;
  isAdministrator: boolean;
  isDisabled: boolean;
  libraryIds: string[];
  createdAt: number;
}

export interface ItemDto {
  id: string;
  serverId: string;
  type: 'Movie' | 'Episode';
  name: string;
  mediaType: string;
  isFolder: boolean;
  size: number;
  container: string;
  libraryId: string;
  parentId: string;
  hasPrimaryImage: boolean;
  isFavorite: boolean;
  streamUrl: string;
  imageUrl?: string;
  imageTags?: { Primary: string };
  primaryImageTag?: string;
  productionYear?: number;
  seriesName?: string;
  parentIndexNumber?: number;
  indexNumber?: number;
  positionTicks?: number;
  updatedAt?: number;
  playbackProgress?: { positionTicks: number; isPaused: boolean; updatedAt: number };
  overview?: string;
  metadataSource?: string;
  tmdbId?: number;
  runTimeTicks?: number;
  resolution?: string;
}

export interface SeriesGroupDto {
  id: string;
  groupId: string;
  type: 'Series' | 'Movie';
  name: string;
  libraryId: string;
  libraryName: string;
  childCount: number;
  size: number;
  hasPrimaryImage: boolean;
  imageUrl?: string;
  productionYear?: number;
  overview?: string;
  metadataSource?: string;
  tmdbId?: number;
  resolution?: string;
  runTimeTicks?: number;
}

export interface HomeDto {
  libraries: ViewDto[];
  recentlyAdded: ItemDto[];
  series: SeriesGroupDto[];
  favorites: ItemDto[];
}

export interface ViewDto {
  id: string;
  serverId: string;
  name: string;
  kind: string;
  collectionType: string;
  isFolder: boolean;
  childCount: number;
  itemCount: number;
}

export interface LibraryDto {
  id: string;
  name: string;
  kind: string;
  collectionType: string;
  path: string;
  paths: string[];
  itemCount: number;
}

export interface Paged<T> { items: T[]; total: number; page: number; pageSize: number }

export interface PlaybackRecord {
  id: string; user_id: string; user_name: string; item_id: string; item_name: string;
  action: string; position_ticks: number; is_paused: boolean; at: number;
}

export interface ActivityEvent {
  id: string; kind: string; at: number; user_id: string; user_name: string;
  item_id?: string; item_name?: string; ok?: boolean; message: string;
}

export interface ScanTask {
  id: string; user_id: string; started_at: number; finished_at: number;
  items: number; libraries: number; ok: boolean; message: string;
}

export interface JobRecord {
  id: string; job_type: string; status: string; started_at: number; finished_at: number;
  library_ids: string[]; processed: number; total: number; message: string;
}

export interface Resources {
  cpu_percent: number | null;
  memory_used_bytes: number | null;
  memory_total_bytes: number | null;
  disk_used_bytes: number | null;
  disk_total_bytes: number | null;
}

export interface Dashboard {
  server: { name: string; version: string; online: boolean; uptime_ms: number; address: string };
  stats: { libraries: number; movies: number; episodes: number; items: number; users: number; max_scan_history: number; max_playback_history: number };
  health: { ok: boolean; item_count: number };
  resources: Resources;
  now_playing: PlaybackRecord[];
  activity: { kind: string; at: number; ok?: boolean; text: string }[];
}

export interface HealthProbe {
  ok: boolean; dataDir: string; stateReadable: boolean; indexedItems: number; uptimeMs: number; resources: Resources;
}

export interface SettingsDto {
  serverName: string; host: string; port: number; dataDir: string;
  scanExtensions: string[]; maxScanHistory: number; maxPlaybackHistory: number;
  metadataLocalNfo: boolean; metadataTmdbEnabled: boolean; metadataTmdbConfigured: boolean;
  metadataTmdbLanguage: string; metadataProviders: string[];
}

export interface DirectoryBrowse {
  path: string; parent: string | null; directories: { name: string; path: string }[];
}