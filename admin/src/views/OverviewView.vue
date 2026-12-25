<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { NButton, useMessage } from 'naive-ui';
import { ApiError, request, type DashboardResult, type ItemsResult, type LibraryView, type ScanTask } from '../api';
import BrandMark from '../components/BrandMark.vue';

const props = defineProps<{ allowedLibraries: string[]; isAdmin: boolean }>();
const emit = defineEmits<{ rescan: []; manageLibraries: [] }>();
const message = useMessage();
const dashboard = ref<DashboardResult | null>(null);
const libraries = ref<LibraryView[]>([]);
const lastScan = ref<ScanTask | null>(null);
const error = ref('');
const unauthorized = ref(false);
const busy = ref(false);

async function load(): Promise<void> {
  error.value = '';
  unauthorized.value = false;
  try {
    const [dash, views, scans] = await Promise.all([
      request<DashboardResult>('/System/Dashboard'),
      request<ItemsResult<LibraryView>>('/Library/MediaFolders'),
      request<ItemsResult<ScanTask>>('/System/Scans'),
    ]);
    dashboard.value = dash;
    libraries.value = views.Items ?? [];
    lastScan.value = (scans.Items ?? [])[0] ?? null;
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else error.value = err instanceof Error ? err.message : '无法获取管理信息';
  }
}

async function rescan(): Promise<void> {
  busy.value = true;
  try {
    const result = await request<{ ok: boolean; items: number; task: ScanTask }>('/System/Scan', { method: 'POST' });
    message.success(`扫描完成，共索引 ${result.items} 个媒体条目`);
    await load();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else message.error(err instanceof Error ? err.message : '扫描失败');
  } finally {
    busy.value = false;
  }
}

function formatUptime(ms: number): string {
  const sec = Math.floor(ms / 1000);
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  return `${h} 小时 ${m} 分 ${s} 秒`;
}

function formatTime(ms: number): string {
  return ms ? new Date(ms).toLocaleString('zh-CN') : '—';
}

function resourcePercent(used: number | null | undefined, total: number | null | undefined): string {
  if (used == null || total == null || total <= 0) return '—';
  return Math.round((used / total) * 100) + '%';
}

function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) { value /= 1024; i++; }
  return value.toFixed(i === 0 ? 0 : 1) + ' ' + units[i];
}

function resourceValue(used: number | null | undefined, total: number | null | undefined): string {
  if (used == null || total == null || total <= 0) return '—';
  return formatBytes(used) + ' / ' + formatBytes(total) + '（' + Math.round((used / total) * 100) + '%）';
}

function kindLabel(lib: LibraryView): string {
  return lib.CollectionType === 'tvshows' ? '剧集' : lib.CollectionType === 'mixed' ? '混合' : lib.CollectionType === 'homevideos' ? '家庭视频' : '电影';
}

function actionLabel(action: string): string {
  return action === 'started' ? '开始播放' : action === 'progress' ? '播放进度' : '停止播放';
}

onMounted(load);
</script>

<template>
  <div v-if="unauthorized" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div>
    <h3>登录状态已失效</h3><p>管理接口返回 401，请重新登录以继续维护。</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else-if="error" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div>
    <h3>无法获取管理信息</h3><p>{{ error }}</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else>
    <div class="dash-head surface">
      <div class="dash-title">
        <BrandMark :size="34" />
        <div><h1>BZMedia 控制台</h1><p>本地媒体索引 · 服务管理</p></div>
      </div>
      <div class="dash-meta">
        <span class="tag-ok"><i class="dot-ok" />在线</span>
        <span>版本 {{ dashboard?.server.version ?? '0.1.0' }}</span>
        <span>运行时长 {{ formatUptime(dashboard?.server.uptime_ms ?? 0) }}</span>
      </div>
    </div>
    <div class="stat-grid dash-stats">
      <div class="surface stat-card"><span class="stat-label">可见媒体库</span><strong class="stat-value">{{ dashboard?.stats.libraries ?? 0 }}</strong><span class="stat-foot">{{ libraries.map((l) => l.Name).join(' · ') || '未分配媒体库' }}</span></div>
      <div class="surface stat-card"><span class="stat-label">电影条目</span><strong class="stat-value">{{ dashboard?.stats.movies ?? 0 }}</strong><span class="stat-foot">仅统计已索引可见库</span></div>
      <div class="surface stat-card"><span class="stat-label">剧集条目</span><strong class="stat-value">{{ dashboard?.stats.episodes ?? 0 }}</strong><span class="stat-foot">仅统计已索引可见库</span></div>
      <div class="surface stat-card"><span class="stat-label">本地账号</span><strong class="stat-value">{{ dashboard?.stats.users ?? 0 }}</strong><span class="stat-foot">所有账号按库隔离</span></div>
      <div class="surface stat-card"><span class="stat-label">扫描历史上限</span><strong class="stat-value">{{ dashboard?.stats.max_scan_history ?? 200 }}</strong><span class="stat-foot">每账号可配置 1..=10000</span></div>
      <div class="surface stat-card"><span class="stat-label">播放记录上限</span><strong class="stat-value">{{ dashboard?.stats.max_playback_history ?? 1000 }}</strong><span class="stat-foot">每账号可配置 1..=10000</span></div>
    </div>
    <div class="stat-grid dash-stats">
      <div class="surface stat-card"><span class="stat-label">CPU 占用</span><strong class="stat-value">{{ dashboard?.resources.cpu_percent == null ? '—' : dashboard.resources.cpu_percent.toFixed(1) + '%' }}</strong><span class="stat-foot">主机处理器实时负载</span></div>
      <div class="surface stat-card"><span class="stat-label">内存占用</span><strong class="stat-value">{{ dashboard?.resources.memory_used_bytes == null ? '—' : resourcePercent(dashboard.resources.memory_used_bytes, dashboard.resources.memory_total_bytes) }}</strong><span class="stat-foot">{{ resourceValue(dashboard?.resources.memory_used_bytes, dashboard?.resources.memory_total_bytes) }}</span></div>
      <div class="surface stat-card"><span class="stat-label">磁盘占用</span><strong class="stat-value">{{ dashboard?.resources.disk_used_bytes == null ? '—' : resourcePercent(dashboard.resources.disk_used_bytes, dashboard.resources.disk_total_bytes) }}</strong><span class="stat-foot">{{ resourceValue(dashboard?.resources.disk_used_bytes, dashboard?.resources.disk_total_bytes) }}</span></div>
    </div>
    <section class="admin-section" aria-labelledby="dash-play-title">
      <div class="section-head"><div><h2 id="dash-play-title">最近播放</h2><span class="section-sub">来自当前账号的播放上报记录</span></div><n-button secondary @click="emit('manageLibraries')">媒体库管理</n-button></div>
      <div class="surface dash-list">
        <div v-for="item in dashboard?.now_playing ?? []" :key="item.id" class="dash-row"><span class="dash-row-main">{{ item.item_name }}</span><span class="muted-text">{{ actionLabel(item.action) }} · {{ formatTime(item.at) }}</span></div>
        <div v-if="!(dashboard?.now_playing ?? []).length" class="dash-row muted-text">当前账号暂无播放记录</div>
      </div>
    </section>
    <section class="admin-section" aria-labelledby="dash-act-title">
      <div class="section-head"><div><h2 id="dash-act-title">活跃状况</h2><span class="section-sub">扫描与播放动态（按当前账号隔离）</span></div><n-button type="primary" :loading="busy" @click="rescan">重新扫描</n-button></div>
      <div class="surface dash-list">
        <div v-for="(item, idx) in dashboard?.activity ?? []" :key="idx" class="dash-row"><span class="dash-row-main">{{ item.text }}</span><span class="muted-text">{{ formatTime(item.at) }}</span></div>
        <div v-if="!(dashboard?.activity ?? []).length" class="dash-row muted-text">暂无扫描或播放动态，点击「重新扫描」开始索引可见媒体库</div>
      </div>
    </section>
    <section class="admin-section" aria-labelledby="dash-lib-title">
      <div class="section-head"><div><h2 id="dash-lib-title">当前账号媒体库</h2><span class="section-sub">{{ props.isAdmin ? '管理员可在「媒体库管理」增删改目录' : '仅显示管理员分配的媒体库' }}</span></div></div>
      <div class="surface lib-table">
        <div class="lib-row lib-row-head"><span>库名称</span><span>类型</span><span>条目数</span><span>状态</span></div>
        <div v-for="lib in libraries" :key="lib.Id" class="lib-row">
          <span class="lib-name">{{ lib.Name }}</span>
          <span>{{ kindLabel(lib) }}</span>
          <span class="num">{{ lib.ChildCount ?? 0 }}</span>
          <span class="tag-ok">已索引</span>
        </div>
        <div v-if="!libraries.length" class="lib-row"><span class="muted-text">当前账号暂无可见媒体库</span></div>
      </div>
    </section>
  </div>
</template>