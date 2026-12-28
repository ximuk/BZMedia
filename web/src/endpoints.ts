import { api, apiFetch } from './api';
import type {
  ActivityEvent, Dashboard, DirectoryBrowse, HealthProbe, ItemDto, JobRecord, LibraryDto,
  HomeDto, NotificationDelivery, NotificationDestination, NotificationDestinationInput,
  NotificationProviderDto, NotificationTestResult, Paged, PlaybackRecord, PluginDto,
  PluginHealthResult, PluginInstallRequest, PluginLogsResult, PluginStoreSource,
  PluginUpdateItem, ScheduledTaskPlan, ScanTask, SettingsDto, UserDto, ViewDto,
  SubtitleTrack, TranscodeProfile, TranscodeSession, TranscodeStatus,
} from './types';

const q = (params: Record<string, string | number | undefined | null>) => {
  const sp = new URLSearchParams();
  Object.entries(params).forEach(([k, v]) => { if (v !== undefined && v !== null && v !== '') sp.set(k, String(v)); });
  const s = sp.toString();
  return s ? '?' + s : '';
};

export const endpoints = {
  login: (username: string, password: string) => api.post<{ accessToken: string; user: UserDto }>('/api/v1/auth/login', { username, password }),
  me: () => api.get<UserDto>('/api/v1/auth/me'),
  logout: () => api.post<void>('/api/v1/auth/logout'),

  home: () => api.get<HomeDto>('/api/v1/home'),
  libraries: () => api.get<Paged<ViewDto>>('/api/v1/libraries'),
  libraryItems: (id: string, params: Record<string, string | number | undefined> = {}) => api.get<Paged<ItemDto>>('/api/v1/libraries/' + encodeURIComponent(id) + '/items' + q(params)),
  search: (params: { q?: string; libraryId?: string; type?: string; page?: number; pageSize?: number }) => api.get<Paged<ItemDto>>('/api/v1/search' + q(params)),
  favorites: () => api.get<Paged<ItemDto>>('/api/v1/favorites'),
  item: (id: string) => api.get<ItemDto>('/api/v1/items/' + encodeURIComponent(id)),
  similar: (id: string, pageSize = 12) => api.get<Paged<ItemDto>>('/api/v1/items/' + encodeURIComponent(id) + '/similar' + q({ pageSize })),
  collection: (id: string) => api.get<{ id: string; items: ItemDto[]; total: number }>('/api/v1/collections/' + encodeURIComponent(id)),
  favorite: (id: string, isFavorite = true) => api.put<{ itemId: string; isFavorite: boolean }>('/api/v1/items/' + encodeURIComponent(id) + '/favorite', { isFavorite }),
  unfavorite: (id: string) => api.del<{ itemId: string; isFavorite: boolean }>('/api/v1/items/' + encodeURIComponent(id) + '/favorite'),
  progress: (id: string, positionTicks: number, isPaused = false) => api.post('/api/v1/items/' + encodeURIComponent(id) + '/progress', { positionTicks, isPaused }),
  continueWatching: () => api.get<Paged<ItemDto>>('/api/v1/continue-watching'),
  removeContinueWatching: (id: string) => api.del<void>('/api/v1/continue-watching/' + encodeURIComponent(id)),
  watchHistory: (params: { itemId?: string; action?: string; page?: number; pageSize?: number } = {}) => api.get<Paged<PlaybackRecord>>('/api/v1/watch-history' + q(params)),

  // === 播放弹层：字幕与可选基础转码 ===
  subtitles: (id: string) => api.get<SubtitleTrack[]>('/api/v1/items/' + encodeURIComponent(id) + '/subtitles'),
  subtitleText: (id: string, index: number) => apiFetch<string>('/api/v1/items/' + encodeURIComponent(id) + '/subtitles/' + index),
  transcodeStatus: () => api.get<TranscodeStatus>('/api/v1/transcode/status'),
  startTranscode: (id: string, profile: TranscodeProfile) => api.post<TranscodeSession>('/api/v1/items/' + encodeURIComponent(id) + '/transcode', { profile }),
  stopTranscode: (session: string) => api.del<void>('/api/v1/transcode/' + encodeURIComponent(session)),

  dashboard: () => api.get<Dashboard>('/api/v1/admin/dashboard'),
  healthProbe: () => api.get<HealthProbe>('/api/v1/admin/health'),
  activity: (params: { status?: string; page?: number; pageSize?: number } = {}) => api.get<Paged<{ kind: string; at: number; ok?: boolean; text: string }>>('/api/v1/admin/activity' + q(params)),
  audit: (params: { page?: number; pageSize?: number } = {}) => api.get<Paged<ActivityEvent>>('/api/v1/admin/audit' + q(params)),
  jobs: (params: { status?: string; page?: number; pageSize?: number } = {}) => api.get<Paged<JobRecord>>('/api/v1/admin/jobs' + q(params)),
  job: (id: string) => api.get<JobRecord>('/api/v1/admin/jobs/' + encodeURIComponent(id)),
  cancelJob: (id: string) => api.post<{ job: JobRecord; cancelled: boolean }>('/api/v1/admin/jobs/' + encodeURIComponent(id) + '/cancel'),
  scheduledTasks: () => api.get<{ items: { id: string; name: string; enabled: boolean; schedule: string; intervalMinutes?: number }[]; total: number }>('/api/v1/admin/scheduled-tasks'),
  triggerScan: () => api.post<{ ok: boolean; items: number; task: ScanTask }>('/api/v1/admin/tasks/scan'),
  settings: () => api.get<SettingsDto>('/api/v1/admin/settings'),
  patchSettings: (body: { serverName?: string; scanExtensions?: string[]; metadataLocalNfo?: boolean; metadataTmdbEnabled?: boolean; metadataTmdbApiKey?: string }) => api.patch<SettingsDto>('/api/v1/admin/settings', body),
  scrapeMetadata: (body: { libraryId?: string; force?: boolean; targetIds?: string[] } = {}) => api.post<{ ok: boolean; items: number; metadataItems: number; providers: string[]; job: JobRecord }>('/api/v1/admin/metadata/scrape', body),
  users: (params: { page?: number; pageSize?: number } = {}) => api.get<Paged<UserDto>>('/api/v1/admin/users' + q(params)),
  user: (id: string) => api.get<UserDto>('/api/v1/admin/users/' + encodeURIComponent(id)),
  createUser: (body: { name: string; password?: string; isAdministrator?: boolean; isDisabled?: boolean; libraryIds?: string[] }) => api.post<UserDto>('/api/v1/admin/users', body),
  patchUser: (id: string, body: { name?: string; password?: string; isAdministrator?: boolean; isDisabled?: boolean; libraryIds?: string[] }) => api.patch<UserDto>('/api/v1/admin/users/' + encodeURIComponent(id), body),
  deleteUser: (id: string) => api.del<void>('/api/v1/admin/users/' + encodeURIComponent(id)),
  setUserLibraries: (id: string, libraryIds: string[]) => api.put<UserDto>('/api/v1/admin/users/' + encodeURIComponent(id) + '/libraries', { libraryIds }),
  adminLibraries: (params: { page?: number; pageSize?: number } = {}) => api.get<Paged<LibraryDto>>('/api/v1/admin/libraries' + q(params)),
  createLibrary: (body: { name: string; kind?: string; path?: string; paths?: string[] }) => api.post<Paged<LibraryDto>>('/api/v1/admin/libraries', body),
  patchLibrary: (id: string, body: { name: string; kind?: string; path?: string; paths?: string[] }) => api.patch<Paged<LibraryDto>>('/api/v1/admin/libraries/' + encodeURIComponent(id), body),
  deleteLibrary: (id: string) => api.del<Paged<LibraryDto>>('/api/v1/admin/libraries/' + encodeURIComponent(id)),
  scanLibrary: (id: string) => api.post<{ ok: boolean; items: number; task: ScanTask }>('/api/v1/admin/libraries/' + encodeURIComponent(id) + '/scan'),
  directoryBrowse: (path?: string) => api.get<DirectoryBrowse>('/api/v1/admin/directory-browse' + q({ path })),

  // === 插件系统（契约 3.1） ===
  plugins: (params: { q?: string; page?: number; pageSize?: number } = {}) => api.get<Paged<PluginDto>>('/api/v1/admin/plugins' + q(params)),
  installedPlugins: () => api.get<{ items: PluginDto[]; total: number }>('/api/v1/admin/plugins/installed'),
  notificationProviders: () => api.get<{ items: NotificationProviderDto[]; total: number }>('/api/v1/admin/plugins/notification-providers'),
  pluginStore: () => api.get<PluginStoreSource>('/api/v1/admin/plugin-store'),
  updatePluginStore: (body: { url?: string; enabled?: boolean }) => api.put<PluginStoreSource>('/api/v1/admin/plugin-store', body),
  installPlugin: (body: PluginInstallRequest) => api.post<{ plugin: PluginDto }>('/api/v1/admin/plugins/install', body),
  uninstallPlugin: (id: string) => api.del<{ ok: boolean }>('/api/v1/admin/plugins/' + encodeURIComponent(id)),
  setPluginEnabled: (id: string, enabled: boolean) => api.patch<{ plugin: PluginDto }>('/api/v1/admin/plugins/' + encodeURIComponent(id) + '/enabled', { enabled }),
  putPluginConfig: (id: string, config: Record<string, unknown>) => api.put<{ plugin: PluginDto }>('/api/v1/admin/plugins/' + encodeURIComponent(id) + '/config', { config }),
  pluginLogs: (id: string, limit = 100) => api.get<PluginLogsResult>('/api/v1/admin/plugins/' + encodeURIComponent(id) + '/logs' + q({ limit })),
  checkPluginHealth: (id: string) => api.post<PluginHealthResult>('/api/v1/admin/plugins/' + encodeURIComponent(id) + '/check-health'),
  checkPluginUpdates: () => api.post<{ items: PluginUpdateItem[]; total: number }>('/api/v1/admin/plugins/check-updates'),

  // === 通知（契约 3.2） ===
  notificationDestinations: () => api.get<{ items: NotificationDestination[]; total: number }>('/api/v1/admin/notifications/destinations'),
  createNotificationDestination: (body: NotificationDestinationInput) => api.post<{ destination: NotificationDestination }>('/api/v1/admin/notifications/destinations', body),
  patchNotificationDestination: (id: string, body: Partial<NotificationDestinationInput>) => api.patch<{ destination: NotificationDestination }>('/api/v1/admin/notifications/destinations/' + encodeURIComponent(id), body),
  deleteNotificationDestination: (id: string) => api.del<{ ok: boolean }>('/api/v1/admin/notifications/destinations/' + encodeURIComponent(id)),
  testNotificationDestination: (id: string) => api.post<NotificationTestResult>('/api/v1/admin/notifications/destinations/' + encodeURIComponent(id) + '/test'),
  rotateNotificationSecret: (id: string) => api.post<{ secret: string }>('/api/v1/admin/notifications/destinations/' + encodeURIComponent(id) + '/rotate-secret'),
  notificationDeliveries: (params: { page?: number; pageSize?: number } = {}) => api.get<Paged<NotificationDelivery>>('/api/v1/admin/notifications/deliveries' + q(params)),
  retryNotificationDelivery: (id: string) => api.post<{ delivery: NotificationDelivery }>('/api/v1/admin/notifications/deliveries/' + encodeURIComponent(id) + '/retry'),

  // === 调度与账号自助（契约 3.3） ===
  scheduledTask: (id: string) => api.get<ScheduledTaskPlan>('/api/v1/admin/scheduled-tasks/' + encodeURIComponent(id)),
  updateScheduledTask: (id: string, body: { enabled: boolean; intervalMinutes?: number }) => api.put<ScheduledTaskPlan>('/api/v1/admin/scheduled-tasks/' + encodeURIComponent(id), body),
  changeMyPassword: (body: { oldPassword: string; newPassword: string }) => api.patch<void>('/api/v1/me/password', body),
};
