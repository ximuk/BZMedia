<script setup>
import { NButton, NInput } from 'naive-ui';
const props = defineProps({
  theme: { type: String, default: 'plain' },
  active: { type: String, default: 'home' },
  search: { type: String, default: '' },
  username: { type: String, default: '' },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['update:search', 'home', 'library', 'search-page', 'history', 'admin', 'rescan', 'logout']);
const nav = [
  ['home', '首页', 'home'],
  ['library', '媒体库', 'library'],
  ['search', '搜索', 'search-page'],
  ['history', '历史', 'history'],
  ['admin', '管理', 'admin'],
];
</script>
<template>
  <header class="shell-topbar">
    <button class="tb-brand" type="button" @click="emit('home')" aria-label="BZMedia 首页">
      <span class="tb-mark" aria-hidden="true"><svg width="22" height="22" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z"/></svg></span>
      <span class="tb-name">BZMedia</span>
    </button>
    <nav class="tb-nav" aria-label="主导航">
      <button v-for="n in nav" :key="n[0]" class="tb-link" :class="{ active: active === n[0] }" type="button" @click="emit(n[2])">{{ n[1] }}</button>
    </nav>
    <div class="tb-actions">
      <n-input
        :value="search"
        placeholder="搜索片名、剧集…"
        size="small"
        clearable
        style="min-width: 200px"
        @update:value="emit('update:search', $event)"
      />
      <n-button class="tb-rescan" size="small" secondary :loading="scanBusy" @click="emit('rescan')">
        <span>重新扫描</span>
      </n-button>
      <button class="tb-user" type="button" title="退出当前账号" @click="emit('logout')">
        <span class="tb-avatar">{{ (username || 'A').slice(0, 1).toUpperCase() }}</span>
        <span>{{ username || 'admin' }}</span>
      </button>
    </div>
  </header>
</template>
