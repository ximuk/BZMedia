<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { NButton, NDataTable, NSelect, NTag, type DataTableColumns } from 'naive-ui';
import { h } from 'vue';
import { ApiError, request, type ItemsResult, type PlaybackRecord, type SystemInfo } from '../api';
import BrandMark from '../components/BrandMark.vue';

const rows = ref<PlaybackRecord[]>([]);
const total = ref(0);
const maxHistory = ref<number | null>(null);
const loading = ref(false);
const error = ref('');
const unauthorized = ref(false);
const action = ref<string>('');
const page = ref(1);
const pageSize = 15;

const actionOptions = [
  { label: '全部动作', value: '' },
  { label: '开始播放', value: 'started' },
  { label: '播放进度', value: 'progress' },
  { label: '停止播放', value: 'stopped' },
];

const columns: DataTableColumns<PlaybackRecord> = [
  { title: '时间', key: 'at', width: 180, render: (row) => new Date(row.at).toLocaleString('zh-CN') },
  { title: '动作', key: 'action', width: 110, render: (row) => {
    const type = row.action === 'started' ? 'info' : row.action === 'stopped' ? 'warning' : 'default';
    const label = row.action === 'started' ? '开始' : row.action === 'stopped' ? '停止' : '进度';
    return h(NTag, { type, size: 'small' }, { default: () => label });
  } },
  { title: '媒体名称', key: 'item_name', ellipsis: { tooltip: true } },
  { title: '条目 ID', key: 'item_id', width: 140, ellipsis: { tooltip: true } },
  { title: '播放进度', key: 'position_ticks', width: 120, render: (row) => `${(row.position_ticks / 10_000_000).toFixed(1)} s` },
];

const startIndex = computed(() => (page.value - 1) * pageSize);

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  unauthorized.value = false;
  try {
    const params = new URLSearchParams({ StartIndex: String(startIndex.value), Limit: String(pageSize) });
    if (action.value) params.set('Action', action.value);
    const [result, sys] = await Promise.all([
      request<ItemsResult<PlaybackRecord>>('/System/PlaybackHistory?' + params.toString()),
      request<SystemInfo>('/System/Info'),
    ]);
    rows.value = result.Items ?? [];
    total.value = result.TotalRecordCount ?? 0;
    maxHistory.value = sys.SystemInfo?.MaxPlaybackHistory ?? null;
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else error.value = err instanceof Error ? err.message : '加载播放记录失败';
  } finally {
    loading.value = false;
  }
}

watch(action, () => { page.value = 1; void load(); });

onMounted(load);
</script>

<template>
  <div v-if="unauthorized" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div><h3>登录状态已失效</h3><p>请重新登录以查询播放记录。</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else-if="error" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div><h3>无法获取播放记录</h3><p>{{ error }}</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else>
    <div class="panel-toolbar">
      <div class="section-sub">仅显示当前账号的播放记录：{{ total }} 条（保留上限 {{ maxHistory ?? '按服务器配置' }} 条，Sessions/Playing* 上报时持久化）</div>
      <div class="panel-filters">
        <n-select v-model:value="action" :options="actionOptions" size="small" style="width: 148px;" />
        <n-button secondary @click="load" :loading="loading">刷新</n-button>
      </div>
    </div>
    <div class="surface" style="padding: 12px;">
      <n-data-table
        :columns="columns"
        :data="rows"
        :loading="loading"
        :bordered="false"
        :pagination="{ page, pageSize, itemCount: total, onUpdatePage: (p: number) => { page = p; void load(); } }"
        :row-key="(row: PlaybackRecord) => row.id"
      />
    </div>
    <div class="notice" style="margin-top: 16px;"><strong>说明：</strong>播放记录来自 BZMedia 兼容端点 Sessions/Playing、Progress、Stopped 的上报，按当前账号隔离、时间倒序展示，不包含宿主机路径。</div>
  </div>
</template>
