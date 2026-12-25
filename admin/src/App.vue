<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import {
  NButton,
  NConfigProvider,
  NDialogProvider,
  NMessageProvider,
  NAvatar,
  darkTheme,
  type GlobalThemeOverrides,
} from 'naive-ui';
import { ApiError, clearSession, getSavedUser, getToken, request, setSession, type AuthenticateResult } from './api';
import { theme } from './theme';
import BrandMark from './components/BrandMark.vue';
import ThemeSwitcher from './components/ThemeSwitcher.vue';


type PageKey = 'overview' | 'scans' | 'playback' | 'users';

const NAV = [
  { key: 'overview' as const, label: '管理概览', section: '系统' },
  { key: 'scans' as const, label: '扫描任务历史', section: '维护' },
  { key: 'playback' as const, label: '播放记录查询', section: '维护' },
  { key: 'users' as const, label: '用户管理', section: '账号' },
];

const page = ref<PageKey>('overview');
const views: Record<PageKey, () => Promise<any>> = {
  overview: () => import('./views/OverviewView.vue'),
  scans: () => import('./views/ScansView.vue'),
  playback: () => import('./views/PlaybackView.vue'),
  users: () => import('./views/UsersView.vue'),
};
const currentView = computed(() => views[page.value]);
const authed = ref(false);
const loading = ref(true);
const username = ref('');
const password = ref('');
const loggingIn = ref(false);
const loginError = ref('');
const isAdmin = ref(false);
const allowedLibraries = ref<string[]>([]);

const currentNav = computed(() => NAV.find((item) => item.key === page.value) ?? NAV[0]);
const naiveTheme = computed(() => (theme.value === 'plain' ? null : darkTheme));
const themeOverrides = computed<GlobalThemeOverrides>(() => {
  const isNight = theme.value === 'night';
  const accent = isNight ? '#d9c396' : theme.value === 'star' ? '#38d6e8' : '#1d6a62';
  return {
    common: {
      primaryColor: accent,
      primaryColorHover: accent,
      primaryColorPressed: accent,
      primaryColorSuppl: accent,
      bodyColor: 'transparent',
      cardColor: 'var(--surface-1)',
      textColorBase: 'var(--text-primary)',
      borderColor: 'var(--line)',
      borderRadius: '8px',
      fontFamily: 'var(--font-sans)',
    },
  };
});
const navLinks = computed(() =>
  NAV.filter((item) => item.key !== 'users' || isAdmin.value)
    .map((item) => ({ ...item, href: '#/admin/' + item.key })),
);

function syncRoute(): void {
  const hash = location.hash.replace(/^#\/?admin\/?/, '').split('?')[0];
  if (NAV.some((item) => item.key === hash)) page.value = hash as PageKey;
}

function go(key: PageKey): void {
  page.value = key;
  location.hash = '#/admin/' + key;
}

async function login(): Promise<void> {
  loginError.value = '';
  loggingIn.value = true;
  try {
    const result = await request<AuthenticateResult>('/Users/AuthenticateByName', {
      method: 'POST',
      body: {
        Username: username.value.trim(),
        Pw: password.value,
      },
      token: '',
    });
    if (!result.AccessToken) throw new ApiError(401, '登录未返回 AccessToken');
    setSession(result.AccessToken, result.User.Name, result.User.Id);
    isAdmin.value = result.User.IsAdministrator;
    allowedLibraries.value = result.User.LibraryIds ?? [];
    authed.value = true;
    password.value = '';
    if (page.value === 'users' && !isAdmin.value) go('overview');
  } catch (err) {
    loginError.value = err instanceof Error ? err.message : '登录失败';
  } finally {
    loggingIn.value = false;
  }
}

function logout(): void {
  clearSession();
  authed.value = false;
  isAdmin.value = false;
  allowedLibraries.value = [];
}

onMounted(async () => {
  syncRoute();
  window.addEventListener('hashchange', syncRoute);
  const token = getToken();
  if (!token) {
    username.value = getSavedUser();
    loading.value = false;
    return;
  }
  try {
    const result = await request<AuthenticateResult>('/Users/AuthenticateByName', {
      method: 'POST',
      body: { Username: getSavedUser() },
      token,
    });
    isAdmin.value = result.User.IsAdministrator;
    allowedLibraries.value = result.User.LibraryIds ?? [];
    if (page.value === 'users' && !isAdmin.value) go('overview');
    authed.value = true;
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) {
      username.value = getSavedUser();
    }
  } finally {
    loading.value = false;
  }
});
</script>

<template>
  <n-config-provider :theme="naiveTheme" :theme-overrides="themeOverrides">
    <n-message-provider>
      <n-dialog-provider>
        <div class="app-shell">
          <ThemeSwitcher />
          <div v-if="loading" class="page">
            <div class="state-box"><div class="state-ornament"><BrandMark :size="40" /></div><h3>正在连接服务</h3><p>读取 BZMedia 服务状态…</p></div>
          </div>
          <div v-else-if="!authed" class="login-page">
            <form class="surface login-card" @submit.prevent="login">
              <div class="login-brand">
                <BrandMark :size="52" />
                <div><h1>BZMedia</h1><p>BZMedia 管理端 · 本地媒体服务</p></div>
              </div>
              <div class="notice notice-error" v-if="loginError" role="alert"><strong>登录失败：</strong>{{ loginError }}</div>
              <div style="display: grid; gap: 12px; margin-top: 16px;">
                <label>
                  <span class="muted-text">用户名</span>
                  <n-input v-model:value="username" placeholder="config.toml 中的用户名" autocomplete="username" />
                </label>
                <label>
                  <span class="muted-text">密码</span>
                  <n-input v-model:value="password" type="password" show-password-on="click" placeholder="留空表示无密码" autocomplete="current-password" @keyup.enter="login" />
                </label>
              </div>
              <div class="login-actions">
                <n-button type="primary" :loading="loggingIn" attr-type="submit">登录</n-button>
              </div>
            </form>
          </div>
          <div v-else class="app-main">
            <header class="shell-topbar" style="display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 0 32px; min-height: 64px; border-bottom: 1px solid var(--line); background: var(--surface-glass);">
              <a href="#/admin/overview" style="display: inline-flex; align-items: center; gap: 10px; text-decoration: none; color: var(--accent); font-weight: 600;">
                <BrandMark :size="24" /><span style="color: var(--text-primary);">BZMedia</span><span class="muted-text">/ 管理</span>
              </a>
              <nav class="admin-nav" aria-label="管理导航">
                <a v-for="item in navLinks" :key="item.key" :href="item.href" :class="{ active: page === item.key }">{{ item.label }}</a>
              </nav>
              <div style="display: flex; align-items: center; gap: 10px;">
                <n-avatar round size="small" style="background: var(--accent); color: var(--accent-ink);">{{ (getSavedUser() || 'A').slice(0, 1).toUpperCase() }}</n-avatar>
                <n-button size="small" quaternary @click="logout">退出</n-button>
              </div>
            </header>
            <div class="page">
              <div style="display: flex; align-items: baseline; justify-content: space-between; gap: 16px; margin-bottom: 24px;">
                <div><div class="admin-kicker">{{ currentNav.section }}</div><h1 style="margin: 0; font-size: var(--text-xl);">{{ currentNav.label }}</h1></div>
              </div>
              <component :is="currentView" :allowed-libraries="allowedLibraries" @rescan="go('scans')" />
            </div>
          </div>
        </div>
      </n-dialog-provider>
    </n-message-provider>
  </n-config-provider>
</template>