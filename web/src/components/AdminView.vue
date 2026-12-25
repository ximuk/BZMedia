<script setup>
import { onMounted, ref, watch } from 'vue';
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
const users = ref([]);
const usersState = ref('idle');

watch(() => props.initialTab, (v) => { tab.value = v; });

async function loadUsers() {
  usersState.value = 'loading';
  try {
    users.value = await api.allUsers();
    usersState.value = 'ready';
  } catch {
    usersState.value = 'unsupported';
  }
}
watch(tab, (v) => { if (v === 'users') loadUsers(); });
onMounted(() => { if (tab.value === 'users') loadUsers(); });

const tabs = [
  ['library', '媒体库与扫描'],
  ['metadata', '在线刮削'],
  ['transcode', '转码设置'],
  ['users', '用户管理'],
];
</script>

<template>
  <div>
    <div class="section-head">
      <h2 class="section-title">管理<span class="section-count">{{ username }}</span></h2>
      <button class="btn" type="button" @click="emit('close')">返回媒体库</button>
    </div>
    <div v-if="error" class="banner banner-error" role="alert">{{ error }}</div>
    <div class="admin-tabs">
      <button
        v-for="[key, label] in tabs"
        :key="key"
        class="admin-tab"
        :class="{ active: tab === key }"
        type="button"
        @click="tab = key"
      >{{ label }}</button>
    </div>

    <div class="admin-panel">
      <template v-if="tab === 'library'">
        <div class="admin-card">
          <h3>媒体库与扫描</h3>
          <p class="admin-desc">扫描会重建内存索引；扫描期间现有列表保持可用。封面与命名规则见项目 README。</p>
          <button class="btn btn-primary" type="button" :disabled="scanBusy" @click="emit('rescan')">
            {{ scanBusy ? '扫描中…' : '重新扫描全部媒体库' }}
          </button>
        </div>
        <div class="admin-card">
          <h3>已配置媒体库</h3>
          <div v-for="lib in libraries" :key="lib.Id" class="admin-row">
            <span class="admin-value">{{ lib.Name }}</span>
            <span class="admin-key">{{ lib.CollectionType || (lib.Id ? '媒体库' : '') }} · {{ lib.ChildCount ?? 0 }} 项</span>
          </div>
          <p v-if="!libraries.length" class="admin-desc" style="margin:12px 0 0">尚未读取到媒体库。</p>
        </div>
      </template>

      <template v-else-if="tab === 'metadata'">
        <div class="admin-card">
          <div style="display:flex;align-items:center;gap:10px;margin-bottom:12px">
            <h3 style="margin:0">在线刮削</h3>
            <span class="status-tag status-wait">待后端支持</span>
          </div>
          <p class="admin-desc">规划能力：配置外部元数据数据源与 API Key，支持单条目刷新、全库刮削与任务进度反馈；扫描与刮削相互独立，刮削失败不影响播放。</p>
          <div class="admin-row"><span class="admin-key">刷新范围</span><span class="admin-value">单条目 / 全库</span></div>
          <div class="admin-row"><span class="admin-key">任务状态</span><span class="admin-value">排队 · 进行中 · 成功 · 部分失败</span></div>
        </div>
      </template>

      <template v-else-if="tab === 'transcode'">
        <div class="admin-card">
          <div style="display:flex;align-items:center;gap:10px;margin-bottom:12px">
            <h3 style="margin:0">转码设置</h3>
            <span class="status-tag status-wait">待后端支持</span>
          </div>
          <p class="admin-desc">规划能力：检测 ffmpeg 可用性，提供 720p / 480p 档位与并发上限；原画直连仍为默认播放方式，转码失败时回退原画。</p>
          <div class="admin-row"><span class="admin-key">当前播放模式</span><span class="admin-value">原画直连（HTTP Range）</span></div>
          <div class="admin-row"><span class="admin-key">转码档位</span><span class="admin-value">720p / 480p（未启用）</span></div>
        </div>
      </template>

      <template v-else>
        <div class="admin-card">
          <div style="display:flex;align-items:center;gap:10px;margin-bottom:12px">
            <h3 style="margin:0">用户管理</h3>
            <span class="status-tag" :class="usersState === 'ready' ? 'status-ok' : 'status-wait'">
              {{ usersState === 'ready' ? '已启用' : '待后端支持' }}
            </span>
          </div>
          <p class="admin-desc">规划能力：管理员可新建、禁用与删除用户并分配策略；登录依旧走 Emby 认证接口，前端不保存明文凭据。</p>
          <template v-if="usersState === 'ready'">
            <div v-for="u in users" :key="u.Id" class="admin-row">
              <span class="admin-value">{{ u.Name }}</span>
              <span class="admin-key">{{ u.Id }}</span>
            </div>
          </template>
          <p v-else class="admin-desc" style="margin:0">{{ usersState === 'loading' ? '正在读取用户列表…' : '后端尚未提供多用户管理接口（GET /Users）。' }}</p>
        </div>
      </template>
    </div>
  </div>
</template>
