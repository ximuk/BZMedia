<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { NButton, NDataTable, NTag, useMessage, type DataTableColumns } from 'naive-ui';
import { h } from 'vue';
import { ApiError, request, type ItemsResult, type ScanTask } from '../api';
import BrandMark from '../components/BrandMark.vue';

const message = useMessage();
const rows = ref<ScanTask[]>([]);
const maxHistory = ref<number | null>(null);
const loading = ref(false);
const error = ref('');
const unauthorized = ref(false);
const busy = ref(false);

const columns: DataTableColumns<ScanTask> = [
  { title: '任务 ID', key: 'id', ellipsis: { tooltip: true }, width: 180 },
  {
    title: '开始时间',
    key: 'started_at',
    width: 190,
    render: (row) => new Date(row.started_at).toLocaleString('zh-CN'),
  },
  {
    title: '耗时',
    key: 'duration',
    width: 100,
    render: (row) => `${((row.finished_at ?? row.started_at) - row.started_at)} ms`,
  },
  { title: '媒体库数', key: 'libraries', width: 100 },
  { title: '索引条目', key: 'items', width: 100 },
  {
    title: '结果',
    key: 'ok',
    width: 110,
    render: (row) => row.ok ? h(NTag, { type: 'success', size: 'small' }, { default: () => '成功' }) : h(NTag, { type: 'error', size: 'small' }, { default: () => '失败' }),
  },
  { title: '说明', key: 'message', ellipsis: { tooltip: true } },
];

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  unauthorized.value = false;
  try {
    const [result, sys] = await Promise.all([
      request<ItemsResult<ScanTask>>('/System/Scans'),
      request<{ SystemInfo?: { MaxScanHistory?: number } }>('/System/Info'),
    ]);
    rows.value = result.Items ?? [];
    maxHistory.value = sys.SystemInfo?.MaxScanHistory ?? null;
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else error.value = err instanceof Error ? err.message : '加载扫描历史失败';
  } finally {
    loading.value = false;
  }
}

async function rescan(): Promise<void> {
  busy.value = true;
  try {
    const result = await request<{ ok: boolean; items: number }>('/System/Scan', { method: 'POST' });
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
    <div class="state-ornament"><BrandMark :size="40" /></div><h3>登录状态已失效</h3><p>请重新登录以查看扫描任务历史。</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else-if="error" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div><h3>无法获取扫描任务历史</h3><p>{{ error }}</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else>
    <div class="panel-toolbar">
      <div><div class="section-sub">仅显示当前账号的扫描记录：{{ rows.length }} 条（保留上限 {{ maxHistory ?? '按服务器配置' }} 条，持久化于 data/state.json）</div></div>
      <div class="panel-filters"><n-button secondary @click="load" :loading="loading">刷新</n-button><n-button type="primary" :loading="busy" @click="rescan">立即扫描</n-button></div>
    </div>
    <div class="surface" style="padding: 12px;">
      <n-data-table :columns="columns" :data="rows" :loading="loading" :bordered="false" :pagination="{ pageSize: 12 }" :row-key="(row: ScanTask) => row.id" />
    </div>
  </div>
</template>
