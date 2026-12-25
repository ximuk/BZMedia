<script setup>
import { computed, ref, watch } from 'vue';
import MarkIcon from './MarkIcon.vue';
const props = defineProps({
  users: { type: Array, default: () => [] },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' },
});
const emit = defineEmits(['login']);
const username = ref('');
const password = ref('');
watch(() => props.users, (users) => { if (users.length && !username.value) username.value = users[0].Name; }, { immediate: true });
const selectedUser = computed(() => props.users.find((u) => u.Name === username.value) || null);
function submit() { emit('login', username.value, password.value); }
</script>
<template>
  <main class="login-stage">
    <div class="login-card surface">
      <div class="login-brand"><span class="brand-mark" aria-hidden="true"><MarkIcon :size="52" /></span><span><strong>BZMedia</strong><small>个人媒体中心</small></span></div>
      <h1>登录媒体服务</h1><p>使用本地账号登录，可见媒体库由管理员分配；扫描历史与播放记录按账号隔离，凭据仅用于调用本地 BZMedia API。</p>
      <div v-if="error" class="notice notice-error" role="alert"><strong>登录失败：</strong>{{ error }}</div>
      <form class="login-form" @submit.prevent="submit">
        <label for="bz-user">用户名</label>
        <select id="bz-user" v-model="username" autocomplete="username">
          <option v-for="u in users" :key="u.Id" :value="u.Name">{{ u.Name }}</option>
        </select>
        <label for="bz-pass">密码</label>
        <input id="bz-pass" v-model="password" type="password" placeholder="如未设置密码可留空" autocomplete="current-password">
        <button class="btn btn-primary" type="submit" :data-loading="busy ? 'true' : null">登录</button>
      </form>
      <div class="login-foot">401 会话失效后在此重新登录<span v-if="selectedUser && selectedUser.IsAdministrator"> · 管理员</span></div>
    </div>
  </main>
</template>