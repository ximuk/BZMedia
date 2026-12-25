<script setup>
import { onMounted, ref } from 'vue';
import OrnamentIcon from './OrnamentIcon.vue';
import * as api from '../api.js';
const props = defineProps({ username: { type: String, default: '' } });
const emit = defineEmits(['open-item', 'back']);
const records = ref([]);
const action = ref('');
const loading = ref(false);
const error = ref('');
const LABELS = { started: '开始播放', progress: '播放进度', stopped: '停止播放' };
function formatTime(ms) { if (!ms) return '—'; return new Date(Number(ms)).toLocaleString('zh-CN', { hour12: false }); }
function formatPosition(ticks) {
  const sec = Math.floor((Number(ticks) || 0) / 10000000);
  return sec ? `${String(Math.floor(sec / 60)).padStart(2, '0')}:${String(sec % 60).padStart(2, '0')}` : '00:00';
}
async function load() {
  loading.value = true; error.value = '';
  try { const data = await api.playbackHistory({ action: action.value || undefined, limit: 50 }); records.value = data.Items || []; }
  catch (e) { error.value = e.message || String(e); }
  loading.value = false;
}
onMounted(load);
</script>
<template>
  <main class="page">
    <div class="section-head" style="margin-top: var(--space-6)"><div><h2>最近播放</h2><span class="section-sub">{{ records.length }} 条记录 · 按播放时间倒序</span></div><button class="btn btn-ghost" type="button" @click="emit('back')">返回</button></div>
    <div class="lib-toolbar">
      <div class="chip-row" role="group" aria-label="动作筛选">
        <button v-for="o in [['','全部动作'],['started','开始播放'],['progress','播放进度'],['stopped','停止播放']]" :key="o[0]" class="chip" :class="{ active: action === o[0] }" type="button" @click="action = o[0]; load()">{{ o[1] }}</button>
      </div>
    </div>
    <div v-if="error" class="state-box" role="alert"><div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div><h3>播放记录加载失败</h3><p>{{ error }}</p><div class="state-actions"><button class="btn btn-primary" type="button" @click="load">重新加载</button><button class="btn btn-secondary" type="button" @click="emit('back')">返回首页</button></div></div>
    <div v-else-if="loading" class="skeleton-grid" aria-busy="true"><div v-for="n in 4" :key="n" class="skeleton-card"><div class="skeleton-poster"></div><div class="skeleton-line"></div></div></div>
    <div v-else-if="records.length" class="card-grid">
      <article v-for="rec in records" :key="rec.id || rec.Id" class="media-card">
        <button class="mc-link" type="button" @click="emit('open-item', rec.ItemId || rec.item_id)">
          <span class="mc-poster"><span class="mc-fallback"><OrnamentIcon :size="48" /></span><span class="mc-type">{{ LABELS[rec.Action || rec.action] || (rec.Action || rec.action) }}</span></span>
          <span class="mc-meta"><strong class="mc-title">{{ rec.ItemName || rec.item_name || '未命名媒体' }}</strong><span class="mc-sub">进度 {{ formatPosition(rec.PositionTicks ?? rec.position_ticks) }} · {{ formatTime(rec.At ?? rec.at) }}</span></span>
        </button>
      </article>
    </div>
    <div v-else class="state-box" role="status"><div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div><div class="state-icon" aria-hidden="true"><svg width="30" height="30" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.7"/><path d="M12 7v5l3 2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg></div><h3>还没有播放记录</h3><p>从发现首页或媒体库打开影片开始播放后，这里会按时间倒序显示最近看过的条目。</p><div class="state-actions"><button class="btn btn-primary" type="button" @click="emit('back')">去发现首页</button></div></div>
    <div class="fav-note" style="margin-top: var(--space-6)"><div class="notice"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.7"/><path d="M12 11v5m0-8h.01" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg><div><strong>记录说明：</strong>播放记录来自本地服务上报，按当前账号隔离；上限由 max_playback_history 配置，仅当前账号可见。</div></div></div>
  </main>
</template>