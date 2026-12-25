<script setup>
import { NAlert, NButton, NCard, NDataTable, NTag } from 'naive-ui';
import { computed, h, onMounted, ref } from 'vue';
import * as api from '../api.js';
const props = defineProps({
  initialTab: { type: String, default: 'library' },
  libraries: { type: Array, default: () => [] },
  scanBusy: { type: Boolean, default: false },
  error: { type: String, default: '' },
  username: { type: String, default: '' },
});
const emit = defineEmits(['rescan', 'close']);
const tab = ref(props.initialTab);
const info = ref(null);
const scans = ref([]);
const playbacks = ref([]);
const users = ref([]);
const loading = ref(false);
async function load() {
  loading.value = true;
  try {
    const [i, s, p, u] = await Promise.all([
      api.systemInfo().catch(() => null),
      api.scans().catch(() => null),
      api.playbackHistory({ limit: 50 }).catch(() => null),
      api.allUsers().catch(() => null),
    ]);
    info.value = i; scans.value = s?.Items || []; playbacks.value = p?.Items || []; users.value = Array.isArray(u) ? u : (u?.Items || []);
  } finally { loading.value = false; }
}
onMounted(load);
const libraryColumns = computed(() => [
  { title: '媒体库', key: 'Name' },
  { title: '类型', key: 'CollectionType', render: (r) => h(NTag, { size: 'small' }, () => r.CollectionType || '媒体') },
  { title: '条目数', key: 'ChildCount' },
]);
const scanColumns = [
  { title: '开始时间', key: 'started_at', render: (r) => new Date(r.started_at).toLocaleString('zh-CN', { hour12: false }) },
  { title: '条目数', key: 'items' },
  { title: '结果', key: 'ok', render: (r) => h(NTag, { type: r.ok ? 'success' : 'error', size: 'small' }, () => r.ok ? '成功' : '失败') },
];
const playbackColumns = [
  { title: '媒体', key: 'item_name' },
  { title: '动作', key: 'action' },
  { title: '时间', key: 'at', render: (r) => new Date(r.at).toLocaleString('zh-CN', { hour12: false }) },
];
const userColumns = [
  { title: '账号', key: 'Name' },
  { title: '管理员', key: 'IsAdministrator', render: (r) => h(NTag, { size: 'small' }, () => r.IsAdministrator ? '是' : '否') },
  { title: '可见媒体库', key: 'LibraryIds', render: (r) => (r.LibraryIds || []).length },
];
</script>
<template>
  <main class="page">
    <div class="page-head">
      <div class="ph-crumb">BZMedia / 管理</div>
      <h1>管理概览</h1>
      <p class="ph-sub">当前账号 {{ username }} · 服务版本 {{ info?.Version || '0.1.0' }} · 扫描上限 {{ info?.MaxScanHistory ?? 200 }} · 播放上限 {{ info?.MaxPlaybackHistory ?? 1000 }}</p>
    </div>
    <n-alert v-if="error || props.error" type="error" style="margin-bottom: 16px">{{ error || props.error }}</n-alert>
    <div class="chip-row" style="margin-bottom: 16px">
      <button v-for="t in [['library','当前账号可见媒体库'],['scans','扫描任务历史'],['playback','播放记录'],['users','账号']]" :key="t[0]" class="chip" :class="{ active: tab === t[0] }" type="button" @click="tab = t[0]">{{ t[1] }}</button>
      <n-button size="small" secondary @click="emit('close')">返回</n-button>
    </div>
    <n-card v-if="tab === 'library'">
      <div class="section-head"><h2>可见媒体库</h2><n-button type="primary" size="small" :loading="scanBusy" @click="emit('rescan')">立即扫描</n-button></div>
      <n-data-table :columns="libraryColumns" :data="libraries" :loading="loading" size="small" />
    </n-card>
    <n-card v-else-if="tab === 'scans'"><n-data-table :columns="scanColumns" :data="scans" :loading="loading" size="small" /></n-card>
    <n-card v-else-if="tab === 'playback'"><n-data-table :columns="playbackColumns" :data="playbacks" :loading="loading" size="small" /></n-card>
    <n-card v-else><n-data-table :columns="userColumns" :data="users" :loading="loading" size="small" /></n-card>
  </main>
</template>
