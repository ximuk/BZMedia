<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { NButton, useMessage } from 'naive-ui';
import { ApiError, request, type ItemsResult, type LibraryView, type ScanTask, type SystemInfo } from '../api';
import BrandMark from '../components/BrandMark.vue';

const props = defineProps<{ allowedLibraries: string[]; isAdmin: boolean }>();
const emit = defineEmits<{ rescan: []; manageLibraries: [] }>();
const message = useMessage();
const info = ref<SystemInfo | null>(null);
const libraries = ref<LibraryView[]>([]);
const lastScan = ref<ScanTask | null>(null);
const error = ref('');
const unauthorized = ref(false);
const busy = ref(false);

async function load(): Promise<void> {
  error.value = '';
  unauthorized.value = false;
  try {
    const [sys, views, scans] = await Promise.all([
      request<SystemInfo>('/System/Info'),
      request<ItemsResult<LibraryView>>('/Library/MediaFolders'),
      request<ItemsResult<ScanTask>>('/System/Scans'),
    ]);
    info.value = sys;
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
    <div class="admin-hero surface">
      <div>
        <div class="admin-kicker">服务状态 · 当前账号可见范围{{ props.isAdmin ? ' · 管理员' : '' }}</div>
        <h2>本地媒体索引</h2>
        <p v-if="props.isAdmin">新增、编辑或删除媒体库目录请前往「媒体库管理」；重新扫描只重建可见库索引，不影响媒体文件。</p>
        <p v-else>仅显示当前账号分配的媒体库；重新扫描只重建可见库的索引，不影响媒体文件。</p>
        <p v-if="lastScan" class="muted-text">最近扫描：{{ lastScan.ok ? '成功' : '失败' }} · {{ lastScan.items }} 个条目 · {{ new Date(lastScan.finished_at ?? lastScan.started_at).toLocaleString('zh-CN') }}</p>
      </div>
      <div style="display: flex; gap: 8px; flex-wrap: wrap;"><n-button v-if="props.isAdmin" secondary @click="emit('manageLibraries')">媒体库管理</n-button><n-button type="primary" :loading="busy" @click="rescan">重新扫描</n-button></div>
    </div>
    <div class="stat-grid">
      <div class="surface stat-card"><span class="stat-label">可见媒体库</span><strong class="stat-value">{{ libraries.length }}</strong><span class="stat-foot">{{ libraries.map((l) => l.Name).join(' · ') || '当前账号未分配媒体库' }}</span></div>
      <div class="surface stat-card"><span class="stat-label">已索引媒体</span><strong class="stat-value">{{ info?.SystemInfo?.ItemCount ?? 0 }}</strong><span class="stat-foot">仅统计可见媒体库</span></div>
      <div class="surface stat-card"><span class="stat-label">服务版本</span><strong class="stat-value">{{ info?.Version ?? '0.1.0' }}</strong><span class="stat-foot">{{ info?.ProductName ?? 'BZMedia' }} · BZMedia API 核心子集</span></div>
    </div>
    <section class="admin-section" aria-labelledby="admin-lib-title">
      <div class="section-head"><div><h2 id="admin-lib-title">当前账号媒体库</h2><span class="section-sub">{{ props.isAdmin ? '管理员可在「媒体库管理」增删改目录；' : '路径仅用于服务器扫描；' }}共分配 {{ props.allowedLibraries.length }} 个库</span></div></div>
      <div class="surface lib-table">
        <div class="lib-row lib-row-head"><span>库名称</span><span>类型</span><span>条目数</span><span>状态</span></div>
        <div v-for="lib in libraries" :key="lib.Id" class="lib-row">
          <span class="lib-name">{{ lib.Name }}</span>
          <span>{{ lib.CollectionType === 'tvshows' ? '剧集' : '电影' }}</span>
          <span class="num">{{ lib.ChildCount ?? 0 }}</span>
          <span class="tag-ok">已索引</span>
        </div>
        <div v-if="!libraries.length" class="lib-row"><span class="muted-text" colspan="4">当前账号暂无可见媒体库（可在「媒体库管理」添加目录并分配）</span></div>
      </div>
    </section>
    <section class="admin-section" aria-labelledby="admin-act-title">
      <div class="section-head"><div><h2 id="admin-act-title">维护操作</h2><span class="section-sub">仅提供当前后端已支持的能力</span></div></div>
      <div class="surface act-list">
        <div class="act-row"><div><strong>重建媒体索引</strong><span>调用 POST /emby/System/Scan，只重建当前账号可见库</span></div><n-button secondary @click="rescan">立即扫描</n-button></div>
        <div class="act-row"><div><strong>扫描任务历史</strong><span>查看当前账号的扫描时间与结果</span></div><n-button quaternary @click="emit('rescan')">查看历史</n-button></div>
        <div class="act-row"><div><strong>服务健康检查</strong><span>GET /health 返回服务在线状态</span></div><a class="btn btn-ghost" href="/health" target="_blank" rel="noopener">检查</a></div>
      </div>
    </section>
  </div>
</template>