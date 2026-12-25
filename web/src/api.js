const BASE = '/emby';
const TOKEN_KEY = 'bzmedia.token';
const USER_KEY = 'bzmedia.user';
const DEVICE_KEY = 'bzmedia.device';

function deviceId() {
  let value = localStorage.getItem(DEVICE_KEY);
  if (!value) {
    value = crypto.randomUUID?.() ?? String(Date.now()) + Math.random().toString(16).slice(2);
    localStorage.setItem(DEVICE_KEY, value);
  }
  return value;
}

export function getToken() {
  return localStorage.getItem(TOKEN_KEY) || '';
}

export function getUserId() {
  return localStorage.getItem(USER_KEY) || '';
}

export function getDeviceId() {
  return deviceId();
}

export function clearAuth() {
  localStorage.removeItem(TOKEN_KEY);
  localStorage.removeItem(USER_KEY);
}

function authHeader() {
  const authorization = [
    'Emby Client="BZMedia Web"',
    'Device="Browser"',
    `DeviceId="${deviceId()}"`,
    'Version="0.1.0"'
  ].join(', ');
  return { Authorization: authorization };
}

async function request(path, options = {}) {
  const headers = { ...authHeader(), ...(options.headers || {}) };
  const token = getToken();
  if (token) headers['X-Emby-Token'] = token;
  const res = await fetch(BASE + path, { ...options, headers });
  if (res.status === 401) clearAuth();
  if (!res.ok) {
    let msg = `请求失败 (${res.status})`;
    try {
      const data = await res.json();
      if (data.error || data.Message) msg = data.error || data.Message;
    } catch { /* 忽略非 JSON 响应 */ }
    const err = new Error(msg);
    err.status = res.status;
    throw err;
  }
  if (res.status === 204) return null;
  return res.json();
}

export async function publicUsers() {
  return request('/Users/Public');
}

export async function login(username, password) {
  const users = await publicUsers();
  const user = users.find((u) => u.Name.toLowerCase() === username.trim().toLowerCase());
  if (!user) {
    const err = new Error('用户不存在，请从列表中选择可用账号');
    err.status = 404;
    throw err;
  }
  const data = await request('/Users/AuthenticateByName', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ Username: user.Name, Pw: password }),
  });
  localStorage.setItem(TOKEN_KEY, data.AccessToken);
  localStorage.setItem(USER_KEY, data.User.Id);
  return data.User;
}

export async function logout() {
  try { await request('/Sessions/Logout', { method: 'POST' }); } finally { clearAuth(); }
}

export function systemInfo() { return request('/System/Info/Public'); }
export function views() { return request(`/Users/${getUserId()}/Views`); }
export function items(params = {}) {
  const query = new URLSearchParams();
  if (params.parentId) query.set('ParentId', params.parentId);
  if (params.search) query.set('SearchTerm', params.search);
  if (params.kind) query.set('IncludeItemTypes', params.kind);
  query.set('StartIndex', String(params.startIndex ?? 0));
  query.set('Limit', String(params.limit ?? 120));
  return request(`/Users/${getUserId()}/Items?${query.toString()}`);
}
export function rescan() { return request('/System/Scan', { method: 'POST' }); }
export function scans(params = {}) {
  const query = new URLSearchParams();
  if (params.limit) query.set('Limit', String(params.limit));
  return request('/System/Scans?' + query.toString());
}

// 以下接口属于转码 / 在线刮削 / 多用户扩展范围；后端尚未实现时会返回 404。
export function refreshItem(id) {
  return request(`/Items/${id}/Refresh?MetadataRefreshMode=FullRefresh&ImageRefreshMode=FullRefresh&ReplaceAllMetadata=true`, {
    method: 'POST',
  });
}
export function allUsers() { return request('/Users'); }
export function transcodeUrl(id, height) {
  const width = height === 480 ? 854 : 1280;
  const bitrate = height === 480 ? 1200000 : 2800000;
  return `${BASE}/Videos/${id}/stream?Static=false&VideoCodec=h264&AudioCodec=aac&MaxWidth=${width}&VideoBitrate=${bitrate}&api_key=${encodeURIComponent(getToken())}`;
}

export function imageUrl(id) {
  return `${BASE}/Items/${id}/Images/Primary?api_key=${encodeURIComponent(getToken())}`;
}

export function streamUrl(id) {
  return `${BASE}/Videos/${id}/stream?api_key=${encodeURIComponent(getToken())}`;
}
export function reportPlayback(action, itemId, positionTicks = 0) {
  const path = action === 'started' ? '/Sessions/Playing'
    : action === 'stopped' ? '/Sessions/Playing/Stopped'
    : '/Sessions/Playing/Progress';
  return request(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ItemId: itemId, PositionTicks: positionTicks, IsPaused: action === 'stopped' }),
  });
}
export function playbackHistory(params = {}) {
  const query = new URLSearchParams();
  if (params.itemId) query.set('ItemId', params.itemId);
  if (params.action) query.set('Action', params.action);
  query.set('StartIndex', String(params.startIndex ?? 0));
  query.set('Limit', String(params.limit ?? 50));
  return request('/System/PlaybackHistory?' + query.toString());
}
