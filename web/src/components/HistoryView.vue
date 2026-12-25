<script setup>
import { NButton, NEmpty, NSelect, NSpin } from 'naive-ui';
import { onMounted, ref } from 'vue';
import * as api from '../api.js';
const emit = defineEmits(['open-item', 'back']);
const records = ref([]);
const action = ref('');
const loading = ref(false);
const error = ref('');
const LABELS = { started: '开始播放', progress: '播放进度', stopped: '停止播放' };
const options = [
  { label: '全部动作', value: '' },
  { label: '开始播放', value: 'started' },
  { label: '播放进度', value: 'progress' },
  { label: '停止播放', value: 'stopped' },
];
function formatTime(ms) {
  if (!ms) return '—';
  return new Date(Number(ms)).toLocaleString('zh-CN', { hour12: false });
}
function formatPosition(ticks) {
  const sec = Math.floor((Number(ticks) || 0) / 10000000);
  if (!sec) return '00:00';
  return `${String(Math.floor(sec / 60)).padStart(2, '0')}:${String(sec % 60).padStart(2, '0')}`;
}
async function load() {
  loading.value = true; error.value = '';
  try {
    const data = await api.playbackHistory({ action: action.value || undefined, limit: 50 });
    records.value = data.Items || [];
  } catch (e) { error.value = e.message || String(e); }
  loading.value = false;
}
onMounted(load);
</script>
<template>
  <main class="page">
    <div class="page-head">
      <div class="ph-crumb">BZMedia / 观看记录</div>
      <h1>观看记录</h1>
      <p class="ph-sub">播放记录来自本地服务上报，按当前账号隔离</p>
    </div>
    <div class="lib-toolbar">
      <n-select :value="action" :options="options" size="small" style="width: 160px" @update:value="v => { action = v; load(); }" />
      <n-button secondary size="small" @click="emit('back')">返回</n-button>
    </div>
    <div v-if="error" class="state-box"><p>{{ error }}</p><n-button type="primary" @click="load">重试</n-button></div>
    <n-spin v-else-if="loading" />
    <div v-else-if="records.length" class="history-list">
      <button v-for="rec in records" :key="rec.id || rec.Id" class="history-row" type="button" @click="emit('open-item', rec.ItemId || rec.item_id)">
        <span><span class="history-name">{{ rec.ItemName || rec.item_name || '未命名媒体' }}</span><span class="history-meta">{{ LABELS[rec.Action || rec.action] || (rec.Action || rec.action) }} · 进度 {{ formatPosition(rec.PositionTicks ?? rec.position_ticks) }}</span></span>
        <span class="history-meta">{{ formatTime(rec.At ?? rec.at) }}</span>
      </button>
    </div>
    <n-empty v-else description="暂无观看记录" />
  </main>
</template>
