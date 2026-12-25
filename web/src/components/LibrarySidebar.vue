<script setup>
defineProps({
  serverName: { type: String, default: 'BZMedia' },
  version: { type: String, default: '' },
  libraries: { type: Array, default: () => [] },
  selectedLib: { type: String, default: '' },
  activeView: { type: String, default: 'browse' },
  username: { type: String, default: '' },
});
const emit = defineEmits(['select-library', 'open-admin', 'browse', 'logout']);
</script>

<template>
  <aside class="sidebar">
    <div class="side-brand">
      <svg class="brand-mark" width="24" height="24" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z"/></svg>
      <div class="side-name">{{ serverName }}</div>
      <div class="side-version">v{{ version || '0.1.0' }} · Emby API 兼容</div>
    </div>

    <div class="side-section">媒体库</div>
    <button class="nav-item" :class="{ active: activeView === 'browse' && !selectedLib }" @click="emit('select-library', '')">
      全部媒体
    </button>
    <button
      v-for="lib in libraries"
      :key="lib.Id"
      class="nav-item"
      :class="{ active: activeView === 'browse' && selectedLib === lib.Id }"
      @click="emit('select-library', lib.Id)"
    >
      <span>{{ lib.Name }}</span>
      <span class="nav-count">{{ lib.ChildCount ?? '' }}</span>
    </button>

    <div class="side-section">管理</div>
    <button class="nav-item" :class="{ active: activeView === 'admin' }" @click="emit('open-admin', 'library')">
      媒体库与扫描
    </button>
    <button class="nav-item" @click="emit('open-admin', 'metadata')">在线刮削</button>
    <button class="nav-item" @click="emit('open-admin', 'transcode')">转码设置</button>
    <button class="nav-item" @click="emit('open-admin', 'users')">用户管理</button>

    <div class="side-foot">
      <div class="side-user">当前登录账号：{{ username || '—' }}</div>
      <button class="nav-item" @click="emit('logout')">退出登录</button>
    </div>
  </aside>
</template>