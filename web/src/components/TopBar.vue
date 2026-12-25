<script setup>
import { computed } from 'vue';
import MarkIcon from './MarkIcon.vue';
const props = defineProps({
  active: { type: String, default: 'home' },
  search: { type: String, default: '' },
  username: { type: String, default: '' },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['update:search', 'home', 'library', 'search-page', 'history', 'admin', 'rescan', 'logout']);
const nav = [
  ['home', '首页', 'home'],
  ['library', '媒体库', 'library'],
  ['favorites', '收藏', 'search-page'],
  ['history', '历史', 'history'],
  ['search', '搜索', 'search-page'],
  ['admin', '管理', 'admin'],
];
const initial = computed(() => (props.username || 'A').slice(0, 1).toUpperCase());
</script>
<template>
  <header class="shell-topbar">
    <button class="tb-brand" type="button" aria-label="BZMedia 首页" @click="emit('home')">
      <span class="tb-mark" aria-hidden="true"><MarkIcon :size="22" /></span><span class="tb-name">BZMedia</span>
    </button>
    <nav class="tb-nav" aria-label="主导航" :data-active="active">
      <button v-for="n in nav" :key="n[0]" class="tb-link" :data-nav="n[0]" type="button" @click="emit(n[2])">{{ n[1] }}</button>
    </nav>
    <div class="tb-actions">
      <label class="tb-search" aria-label="搜索媒体">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="10.5" cy="10.5" r="6.5" stroke="currentColor" stroke-width="1.7"/><path d="m15.5 15.5 5 5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>
        <input :value="search" type="search" placeholder="搜索片名、剧集…" @input="emit('update:search', $event.target.value)" @keyup.enter="emit('search-page')">
        <kbd>/</kbd>
      </label>
      <button class="btn btn-secondary tb-rescan" type="button" :data-loading="scanBusy ? 'true' : null" @click="emit('rescan')"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg><span>重新扫描</span></button>
      <button class="tb-user" type="button" title="退出当前账号" @click="emit('logout')"><span class="tb-avatar">{{ initial }}</span><span>{{ username || 'admin' }}</span></button>
    </div>
  </header>
</template>