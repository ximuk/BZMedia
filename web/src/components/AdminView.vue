<script setup>
import { computed, onMounted, ref, watch } from 'vue';
import OrnamentIcon from './OrnamentIcon.vue';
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
const localError = ref('');
watch(() => props.initialTab, (v) => { tab.value = v; });
async function load() {
  loading.value = true; localError.value = '';
  try {
    const [i, s, p, u] = await Promise.all([
      api.systemInfo().catch(() => null), api.scans().catch(() => null),
      api.playbackHistory({ limit: 50 }).catch(() => null), api.allUsers().catch(() => null),
    ]);
    info.value = i; scans.value = s?.Items || []; playbacks.value = p?.Items || []; users.value = Array.isArray(u) ? u : (u?.Items || []);
  } catch (e) { localError.value = e.message || String(e); }
  loading.value = false;
}
onMounted(load);
const isAdmin = computed(() => users.value.some((u) => u.Name === props.username && u.IsAdministrator));
const totalItems = computed(() => props.libraries.reduce((sum, l) => sum + (l.ChildCount || 0), 0));
function fmt(ms) { return ms ? new Date(Number(ms)).toLocaleString('zh-CN', { hour12: false }) : '—'; }
function fmtPos(ticks) { const sec = Math.floor((Number(ticks) || 0) / 10000000); return sec ? `${String(Math.floor(sec / 60)).padStart(2, '0')}:${String(sec % 60).padStart(2, '0')}` : '00:00'; }
</script>
<template>
  <main class="page">
    <div class="page-head"><div class="ph-crumb">BZMedia / 管理</div><h1>管理</h1><p class="ph-sub">当前账号 {{ username }} · 服务版本 {{ info?.Version || '0.1.0' }} · 记录上限 {{ info?.MaxScanHistory ?? 200 }} / {{ info?.MaxPlaybackHistory ?? 1000 }}</p></div>
    <div v-if="error || localError" class="state-box" role="alert"><div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div><h3>无法获取管理信息</h3><p>{{ error || localError }}</p><div class="state-actions"><button class="btn btn-primary" type="button" @click="load">重新加载</button><button class="btn btn-secondary" type="button" @click="emit('close')">返回首页</button></div></div>
    <div v-else>
      <div class="admin-hero surface"><div><div class="admin-kicker">服务状态</div><h2>本地媒体索引</h2><p>仅显示当前账号可见的媒体库；重新扫描会重建内存索引，不影响媒体文件，任务历史按账号隔离。</p></div><button class="btn btn-primary" type="button" :data-loading="scanBusy ? 'true' : null" @click="emit('rescan')">重新扫描</button></div>
      <div class="stat-grid"><div class="surface stat-card"><span class="stat-label">可见媒体库</span><strong class="stat-value">{{ libraries.length }}</strong><span class="stat-foot">按账号分配</span></div><div class="surface stat-card"><span class="stat-label">已索引媒体</span><strong class="stat-value">{{ totalItems }}</strong><span class="stat-foot">可见库条目合计</span></div><div class="surface stat-card"><span class="stat-label">服务版本</span><strong class="stat-value">{{ info?.Version || '0.1.0' }}</strong><span class="stat-foot">BZMedia API 核心子集</span></div></div>
      <div class="chip-row" style="margin-bottom: var(--space-5)" role="group" aria-label="管理视图"><button v-for="t in [['library','当前账号可见媒体库'],['scans','扫描任务历史'],['playback','播放记录'],['users','账号']]" :key="t[0]" class="chip" :class="{ active: tab === t[0] }" type="button" @click="tab = t[0]">{{ t[1] }}</button><button class="btn btn-ghost" type="button" @click="emit('close')">返回</button></div>
      <section v-if="tab === 'library'" class="admin-section" aria-labelledby="admin-lib-title"><div class="section-head"><div><h2 id="admin-lib-title">当前账号可见媒体库</h2><span class="section-sub">路径仅用于服务器扫描，前端不显示宿主机目录</span></div></div><div class="surface lib-table"><div class="lib-row lib-row-head"><span>库名称</span><span>类型</span><span>条目数</span><span>状态</span></div><div v-for="lib in libraries" :key="lib.Id" class="lib-row"><span class="lib-name">{{ lib.Name }}</span><span>{{ lib.CollectionType === 'tv' ? '剧集' : '电影' }}</span><span class="num">{{ lib.ChildCount || 0 }}</span><span class="tag-ok">已索引</span></div></div></section>
      <section v-else-if="tab === 'scans'" class="admin-section"><div class="section-head"><div><h2>扫描任务历史</h2><span class="section-sub">仅当前账号记录，最多保留 {{ info?.MaxScanHistory ?? 200 }} 条</span></div></div><div class="surface lib-table"><div class="lib-row lib-row-head"><span>开始时间</span><span>条目数</span><span>媒体库</span><span>结果</span></div><div v-for="s in scans" :key="s.id || s.Id" class="lib-row"><span class="num">{{ fmt(s.started_at ?? s.StartedAt) }}</span><span class="num">{{ s.items ?? s.Items }}</span><span class="num">{{ s.libraries ?? s.Libraries }}</span><span :class="(s.ok ?? s.Ok) ? 'tag-ok' : ''">{{ (s.ok ?? s.Ok) ? '成功' : '失败' }}</span></div></div></section>
      <section v-else-if="tab === 'playback'" class="admin-section"><div class="section-head"><div><h2>播放记录</h2><span class="section-sub">仅当前账号记录，最多保留 {{ info?.MaxPlaybackHistory ?? 1000 }} 条</span></div></div><div class="surface lib-table"><div class="lib-row lib-row-head"><span>媒体</span><span>动作</span><span>进度</span><span>时间</span></div><div v-for="p in playbacks" :key="p.id || p.Id" class="lib-row"><span class="lib-name">{{ p.item_name ?? p.ItemName }}</span><span>{{ p.action ?? p.Action }}</span><span class="num">{{ fmtPos(p.position_ticks ?? p.PositionTicks) }}</span><span class="num">{{ fmt(p.at ?? p.At) }}</span></div></div></section>
      <section v-else class="admin-section"><div class="section-head"><div><h2>账号</h2><span class="section-sub">{{ isAdmin ? '管理员可按账号分配可见媒体库' : '仅显示当前账号' }}</span></div></div><div class="surface lib-table"><div class="lib-row lib-row-head"><span>账号</span><span>管理员</span><span>可见媒体库</span><span>状态</span></div><div v-for="u in users" :key="u.Id" class="lib-row"><span class="lib-name">{{ u.Name }}</span><span>{{ u.IsAdministrator ? '是' : '否' }}</span><span class="num">{{ (u.LibraryIds || []).length }}</span><span :class="u.IsDisabled ? '' : 'tag-ok'">{{ u.IsDisabled ? '禁用' : '启用' }}</span></div></div></section>
      <section class="admin-section"><div class="section-head"><div><h2 id="admin-act-title">维护操作</h2><span class="section-sub">仅提供当前后端已支持的能力</span></div></div><div class="surface act-list"><div class="act-row"><div><strong>重建媒体索引</strong><span>调用 POST /emby/System/Scan，重新读取已配置目录</span></div><button class="btn btn-secondary" type="button" :data-loading="scanBusy ? 'true' : null" @click="emit('rescan')">立即扫描</button></div><div class="act-row"><div><strong>查看服务健康检查</strong><span>GET /health 返回服务在线状态</span></div><button class="btn btn-ghost" type="button" @click="load">检查</button></div><div class="act-row"><div><strong>扫描历史与播放记录</strong><span>按账号隔离，上限由 max_scan_history（{{ info?.MaxScanHistory ?? 200 }}）与 max_playback_history（{{ info?.MaxPlaybackHistory ?? 1000 }}）配置</span></div><button class="btn btn-ghost" type="button" @click="tab = 'scans'">查看记录</button></div></div></section>
    </div>
  </main>
</template>