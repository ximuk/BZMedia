<script setup>
import { computed } from 'vue';
import OrnamentIcon from './OrnamentIcon.vue';
const props = defineProps({
  libraries: { type: Array, default: () => [] },
  title: { type: String, default: '全部媒体' },
  items: { type: Array, default: () => [] },
  total: { type: Number, default: 0 },
  sort: { type: String, default: 'name' },
  selectedLib: { type: String, default: '' },
  kind: { type: String, default: '' },
  loading: { type: Boolean, default: false },
  error: { type: String, default: '' },
  searchTerm: { type: String, default: '' },
  isSearch: { type: Boolean, default: false },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['update:sort', 'select-library', 'select-kind', 'detail', 'clear-search', 'reset-filters', 'rescan', 'back']);
const state = computed(() => props.error ? 'error' : props.loading ? 'loading' : props.items.length ? 'default' : 'empty');
function meta(it) {
  return [it.ProductionYear, it.Type === 'Episode' ? `S${it.ParentIndexNumber || 1}E${it.IndexNumber || 1}` : '电影', it.Container].filter(Boolean).join(' · ');
}
</script>
<template>
  <main class="page">
    <div class="page-head">
      <div class="ph-crumb"><button class="btn-ghost" type="button" @click="emit('back')">首页</button> / {{ title }}</div>
      <h1>{{ title }}</h1>
      <p class="ph-sub">共 {{ total }} 项 · 仅显示当前账号可见媒体库</p>
    </div>
    <div class="lib-toolbar hide-on-error hide-on-empty">
      <div class="chip-row" role="group" aria-label="切换媒体库">
        <button class="chip" :class="{ active: !selectedLib && !kind }" type="button" @click="emit('reset-filters')">全部媒体</button>
        <button v-for="lib in libraries" :key="lib.Id" class="chip" :class="{ active: selectedLib === lib.Id }" type="button" @click="emit('select-library', lib.Id)">{{ lib.Name }}</button>
        <button class="chip" :class="{ active: kind === 'Movie' }" type="button" @click="emit('select-kind', 'Movie')">电影</button>
        <button class="chip" :class="{ active: kind === 'Episode' }" type="button" @click="emit('select-kind', 'Episode')">剧集</button>
      </div>
      <div class="lib-tools">
        <label class="lib-sort">排序 <select :value="sort" aria-label="排序方式" @change="emit('update:sort', $event.target.value)"><option value="name">名称 A–Z</option><option value="year">年份（新→旧）</option></select></label>
        <span class="lib-count">共 {{ total }} 项</span>
        <button v-if="isSearch" class="btn btn-secondary" type="button" @click="emit('clear-search')">清除搜索</button>
      </div>
    </div>
    <div v-if="state === 'loading'" class="skeleton-grid" aria-label="正在加载媒体库" aria-busy="true"><div v-for="n in 8" :key="n" class="skeleton-card"><div class="skeleton-poster"></div><div class="skeleton-line"></div><div class="skeleton-line short"></div></div></div>
    <div v-else-if="state === 'default'">
      <div class="card-grid">
        <article v-for="it in items" :key="it.Id" class="media-card">
          <button class="mc-link" type="button" @click="emit('detail', it)">
            <span class="mc-poster">
              <img v-if="it.HasPrimaryImage" :src="imageUrl(it.Id)" :alt="it.Name" loading="lazy">
              <span v-else class="mc-fallback"><OrnamentIcon :size="48" /></span>
              <span class="mc-type">{{ it.Type === 'Episode' ? '剧集' : '电影' }}</span>
            </span>
            <span class="mc-meta"><strong class="mc-title">{{ it.Name }}</strong><span class="mc-sub">{{ meta(it) }}</span></span>
          </button>
        </article>
      </div>
      <nav class="pager" aria-label="分页"><button class="btn btn-ghost" type="button" disabled>上一页</button><span>第 1 / 1 页</span><button class="btn btn-ghost" type="button" disabled>下一页</button></nav>
    </div>
    <div v-else-if="state === 'error'" class="state-box" role="alert">
      <div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div>
      <div class="state-icon" aria-hidden="true"><svg width="30" height="30" viewBox="0 0 24 24" fill="none"><path d="M12 4 2.5 20h19L12 4Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M12 10v4m0 3h.01" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg></div>
      <h3>媒体库加载失败</h3><p>{{ error || '无法获取该库条目，请检查 BZMedia 服务是否在线后重试。' }}</p>
      <div class="state-actions"><button class="btn btn-primary" type="button" @click="emit('rescan')">重新加载</button><button class="btn btn-secondary" type="button" @click="emit('back')">返回首页</button></div>
    </div>
    <div v-else class="state-box" role="status">
      <div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div>
      <div class="state-icon" aria-hidden="true"><svg width="30" height="30" viewBox="0 0 24 24" fill="none"><rect x="3" y="5" width="18" height="14" rx="2" stroke="currentColor" stroke-width="1.7"/><path d="M3 16l5-4 4 3 3-2 6 4" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/></svg></div>
      <h3>{{ searchTerm ? '没有找到匹配的媒体' : '该媒体库暂无视频' }}</h3>
      <p>{{ searchTerm ? '当前搜索按文件名匹配，可尝试更短的关键词。' : '当前目录未索引到可播放文件。可在「管理」确认库路径，或重新扫描目录。' }}</p>
      <div class="state-actions"><button class="btn btn-primary" type="button" :data-loading="scanBusy ? 'true' : null" @click="emit('rescan')">重新扫描</button><button class="btn btn-secondary" type="button" @click="emit('reset-filters')">重置筛选</button></div>
    </div>
  </main>
</template>