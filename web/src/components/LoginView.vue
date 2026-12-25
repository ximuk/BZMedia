<script setup>
import { NAlert, NButton, NInput, NSelect } from 'naive-ui';
import { computed, onMounted, ref } from 'vue';
const props = defineProps({
  serverName: { type: String, default: 'BZMedia' },
  version: { type: String, default: '' },
  users: { type: Array, default: () => [] },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' },
});
const emit = defineEmits(['login']);
const username = ref('');
const password = ref('');
const options = computed(() => props.users.map((u) => ({ label: u.Name, value: u.Name })));
onMounted(() => { if (props.users.length && !username.value) username.value = props.users[0].Name; });
function submit() { emit('login', username.value, password.value); }
</script>
<template>
  <div class="login-wrap">
    <div class="login-card">
      <div class="login-mark"><svg width="52" height="52" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z"/></svg></div>
      <h1>BZMedia</h1>
      <p class="login-sub">轻量级个人媒体服务</p>
      <n-alert v-if="error" type="error" style="margin-bottom: 16px">{{ error }}</n-alert>
      <form class="login-form" @submit.prevent="submit">
        <n-select v-model:value="username" :options="options" placeholder="选择账号" filterable />
        <n-input v-model:value="password" type="password" show-password-on="click" placeholder="密码" @keyup.enter="submit" />
        <n-button type="primary" block :loading="busy" @click="submit">登录</n-button>
      </form>
      <p class="login-foot">{{ version ? 'v' + version + ' · ' : '' }}可见媒体库由管理员分配，历史按账号隔离</p>
    </div>
  </div>
</template>
