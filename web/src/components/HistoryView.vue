<script setup>
import { onMounted, ref, watch } from 'vue';
import * as api from '../api.js';

const props = defineProps({
  username: { type: String, default: '' },
});
const emit = defineEmits(['open-item', 'back']);

const action = ref('');
const records = ref([]);
const total = ref(0);
const limit = 50;
const state = ref('loading');
const error = ref('');

const ACTIONS = [
  ['', '全部动作'],
  ['started', '开始播放'],
  ['progress', '播放进度'],
  ['stopped', '停止播放'],
];
const LABELS = { started: '开始', progress: '进度', stopped: '停止' };

function formatTime(ms) {
  if (!ms) return '—';
  const d = new Date(Number(ms));
  return Number.isNaN(d.getTime()) ? '—' : d.toLocaleString('zh-CN', { hour12: false });
}

function formatPosition(ticks) {
  const seconds = Math.floor((Number(ticks) || 0) / 10000000);
  if (!seconds) return '—';
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = seconds % 60;
  return [h, m, s].filter((v, i) => i === 0 || v || h).map((v) => String(v).padStart(2, '0')).join(':');
}

async function load() {
  state.value = 'loading';
  error.value = '';
  try {
    const data = await api.playbackHistory({ action: action.value || undefined, limit });
    records.value = Array.isArray(data?.Items) ? data.Items : [];
    total.value = Number(data?.TotalRecordCount ?? records.value.length);
    state.value = 'ready';
  } catch (e) {
    error.value = e.message || String(e);
    state.value = 'error';
  }
}

watch(action, load);
onMounted(load);
</script>

<template>
  <div class='view view-history'>
    <div class='page-head'>
      <button class='page-back' type='button' @click='emit("back")'>‹ 返回发现</button>
      <div class='page-head-row'>
        <h1 class='page-title'>观看记录<span class='page-count'>{{ total }} 条</span></h1>
        <div class='filter-pills' role='group' aria-label='动作筛选'>
          <button
            v-for='[key, label] in ACTIONS'
            :key='key'
            class='pill'
            :class='{ active: action === key }'
            type='button'
            @click='action = key'
          >{{ label }}</button>
        </div>
      </div>
      <p class='detail-note'>仅显示当前账号（{{ username || '—' }}）的播放记录；记录上限由服务器 max_playback_history 配置。</p>
    </div>

    <div v-if='state === "loading"' class='empty'>
      <p class='empty-title'>正在读取播放记录…</p>
    </div>
    <div v-else-if='state === "error"' class='empty' role='alert'>
      <p class='empty-title'>读取播放记录失败</p>
      <p class='empty-text'>{{ error }}</p>
      <div class='empty-actions'>
        <button class='btn btn-primary' type='button' @click='load'>重试</button>
      </div>
    </div>
    <div v-else-if='!records.length' class='empty'>
      <div class='empty-mark' aria-hidden='true'>☁</div>
      <p class='empty-title'>暂无播放记录</p>
      <p class='empty-text'>播放任意视频后，当前账号的 started / progress / stopped 事件会记录在这里。</p>
    </div>
    <div v-else class='history-list'>
      <button
        v-for='rec in records'
        :key='rec.id'
        class='history-row'
        type='button'
        @click='emit("open-item", rec.ItemId)'
      >
        <div class='history-main'>
          <span class='history-name'>{{ rec.item_name || rec.ItemName || '已移除的媒体' }}</span>
          <span class='history-meta'>{{ formatTime(rec.at) }} · 进度 {{ formatPosition(rec.position_ticks) }}</span>
        </div>
        <span class='status-tag' :class='rec.action === "started" ? "status-ok" : "status-off"'>
          {{ LABELS[rec.action] || rec.action }}
        </span>
      </button>
    </div>
  </div>
</template>
