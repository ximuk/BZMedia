<script setup>
import { NButton, NEmpty, NSelect, NSpin } from 'naive-ui';
const props = defineProps({
  libraries: { type: Array, default: () => [] },
  title: { type: String, default: '全部媒体' },
  items: { type: Array, default: () => [] },
  total: { type: Number, default: 0 },
  sort: { type: String, default: 'name' },
  selectedLib: { type: String, default: '' },
  kind: { type: String, default: '' },
  loading: { type: Boolean, default: false },
  searchTerm: { type: String, default: '' },
  isSearch: { type: Boolean, default: false },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['update:sort', 'select-library', 'select-kind', 'detail', 'clear-search', 'reset-filters', 'rescan', 'back']);
const sortOptions = [{ label: '名称 A–Z', value: 'name' }, { label: '年份（新→旧）', value: 'year' }];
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
    <div class="lib-toolbar">
      <div class="chip-row" role="group" aria-label="切换媒体库">
        <button class="chip" :class="{ active: !selectedLib && !kind }" type="button" @click="emit('reset-filters')">全部媒体</button>
        <button v-for="lib in libraries" :key="lib.Id" class="chip" :class="{ active: selectedLib === lib.Id }" type="button" @click="emit('select-library', lib.Id)">{{ lib.Name }}</button>
        <button class="chip" :class="{ active: kind === 'Movie' }" type="button" @click="emit('select-kind', 'Movie')">电影</button>
        <button class="chip" :class="{ active: kind === 'Episode' }" type="button" @click="emit('select-kind', 'Episode')">剧集</button>
      </div>
      <div class="lib-tools">
        <label class="lib-sort">排序 <n-select :value="sort" :options="sortOptions" size="small" style="width: 140px" @update:value="emit('update:sort', $event)" /></label>
        <button v-if="isSearch" class="btn btn-secondary" type="button" @click="emit('clear-search')">清除搜索</button>
      </div>
    </div>
    <n-spin v-if="loading" />
    <div v-else-if="items.length" class="card-grid">
      <article v-for="it in items" :key="it.Id" class="media-card">
        <button class="mc-link" type="button" @click="emit('detail', it)">
          <span class="mc-poster">
            <img v-if="it.HasPrimaryImage" :src="imageUrl(it.Id)" :alt="it.Name" loading="lazy">
            <span v-else class="mc-fallback"><svg width="48" height="48" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z"/></svg></span>
            <span class="mc-type">{{ it.Type === 'Episode' ? '剧集' : '电影' }}</span>
          </span>
          <span class="mc-meta"><strong class="mc-title">{{ it.Name }}</strong><span class="mc-sub">{{ meta(it) }}</span></span>
        </button>
      </article>
    </div>
    <div v-else class="state-box">
      <div class="state-ornament"><svg width="40" height="40" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z"/></svg></div>
      <h3>没有找到匹配的媒体</h3>
      <p>当前搜索按文件名匹配，可尝试更短的关键词，或先重新扫描媒体库。</p>
      <div class="state-actions">
        <n-button type="primary" :loading="scanBusy" @click="emit('rescan')">重新扫描</n-button>
        <n-button secondary @click="emit('reset-filters')">重置筛选</n-button>
      </div>
    </div>
  </main>
</template>
