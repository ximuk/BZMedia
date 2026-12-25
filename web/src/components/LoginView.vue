<script setup>
import { ref, watch } from 'vue';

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
const fieldError = ref('');

watch(() => props.users, (list) => {
  if (list.length && !list.some((u) => u.Name === username.value)) {
    username.value = list[0].Name;
  }
}, { immediate: true });

watch(() => props.error, (value) => {
  if (value && /用户不存在|密码|Username|Pw/i.test(value)) fieldError.value = value;
  else fieldError.value = '';
});

function choose(name) {
  username.value = name;
  fieldError.value = '';
}

function submit() {
  fieldError.value = '';
  if (!username.value.trim()) {
    fieldError.value = '请先选择一个账号';
    return;
  }
  emit('login', username.value.trim(), password.value);
}
</script>

<template>
  <div class="login">
    <form class="login-card" @submit.prevent="submit">
      <svg class="brand-mark" width="44" height="44" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z"/></svg>
      <h1 class="login-title">{{ serverName }}</h1>
      <p class="login-sub">轻量级 Emby 兼容媒体服务</p>

      <div v-if="error" class="banner banner-error" role="alert">{{ error }}</div>

      <div class="field">
        <div class="field-label"><span>可用账号</span><span class="field-hint">来自服务器</span></div>
        <div class="user-picker">
          <button
            v-for="user in users"
            :key="user.Id || user.Name"
            type="button"
            class="user-option"
            :class="{ active: username === user.Name }"
            @click="choose(user.Name)"
          >{{ user.Name }}</button>
          <span v-if="!users.length" class="field-hint">正在读取账号列表…</span>
        </div>
      </div>

      <label class="field">
        <span class="field-label"><span>密码</span><span class="field-hint">按账号设置填写</span></span>
        <input
          v-model="password"
          class="field-input"
          type="password"
          autocomplete="current-password"
          placeholder="输入密码"
        />
        <span v-if="fieldError" class="field-error">{{ fieldError }}</span>
      </label>

      <button class="btn btn-primary btn-full" type="submit" :disabled="busy || !username">
        {{ busy ? '登录中…' : '登录' }}
      </button>
      <p class="login-foot">{{ version ? 'v' + version + ' · ' : '' }}Emby API 兼容</p>
    </form>
  </div>
</template>