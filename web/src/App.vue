<script setup>
import { computed, defineAsyncComponent, onMounted, ref, watch } from 'vue';
import * as api from './api.js';
import { appearance, applyTheme } from './theme.js';
import LoginView from './components/LoginView.vue';
import TopBar from './components/TopBar.vue';
const HomeView = defineAsyncComponent(() => import('./components/HomeView.vue'));
const LibraryView = defineAsyncComponent(() => import('./components/LibraryView.vue'));
const DetailView = defineAsyncComponent(() => import('./components/DetailView.vue'));
const PlayerView = defineAsyncComponent(() => import('./components/PlayerView.vue'));
const HistoryView = defineAsyncComponent(() => import('./components/HistoryView.vue'));
const AdminView = defineAsyncComponent(() => import('./components/AdminView.vue'));

const loggedIn = ref(Boolean(api.getToken()));
const serverName = ref('BZMedia');
const version = ref('');
const publicUsers = ref([]);
const currentUser = ref('');
const isAdmin = ref(false);
const libraries = ref([]);
const selectedLib = ref('');
const search = ref('');
const kind = ref('');
const sort = ref('name');
const list = ref([]);
const total = ref(0);
const view = ref('home');
const prevView = ref('home');
const detailItem = ref(null);
const playingItem = ref(null);
const adminTab = ref('library');
const loginBusy = ref(false);
const scanBusy = ref(false);
const loading = ref(false);
const error = ref('');
const notice = ref('');
let historyFrom = 'home';
let noticeTimer = null;
let searchTimer = null;
const theme = computed(() => appearance.theme);

const isSearch = computed(() => Boolean(search.value.trim()));
const hasFilter = computed(() => isSearch.value || Boolean(kind.value));
const sortedList = computed(() => {
  const items = [...list.value];
  if (sort.value === 'year') {
    return items.sort((a, b) => (b.ProductionYear || 0) - (a.ProductionYear || 0) || String(a.Name).localeCompare(String(b.Name), 'zh-CN'));
  }
  return items.sort((a, b) => String(a.Name).localeCompare(String(b.Name), 'zh-CN', { numeric: true }));
});
const libraryTitle = computed(() => {
  if (isSearch.value) return '搜索：' + search.value.trim();
  if (kind.value) return kind.value === 'Movie' ? '全部电影' : '全部剧集';
  const lib = libraries.value.find((l) => l.Id === selectedLib.value);
  return lib ? lib.Name : '全部媒体';
});

function showNotice(text) {
  notice.value = text;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { notice.value = ''; }, 4000);
}

function resetBrowseState() {
  list.value = [];
  total.value = 0;
}

async function guard(fn) {
  error.value = '';
  try {
    await fn();
  } catch (e) {
    error.value = e.message || String(e);
    if (e.status === 401 || !api.getToken()) {
      loggedIn.value = false;
      resetBrowseState();
      libraries.value = [];
      detailItem.value = null;
      playingItem.value = null;
      view.value = 'home';
      await loadPublicUsers();
    }
  }
}

async function loadPublicUsers() {
  await guard(async () => {
    const data = await api.publicUsers();
    publicUsers.value = Array.isArray(data) ? data : (data.Items || []);
  });
}

async function loadItems() {
  loading.value = true;
  await guard(async () => {
    const data = await api.items({ parentId: selectedLib.value, search: search.value, kind: kind.value, limit: 500 });
    list.value = data.Items || [];
    total.value = data.TotalRecordCount ?? list.value.length;
  });
  loading.value = false;
}

async function loadAll() {
  loading.value = true;
  await guard(async () => {
    const [info, folders, users] = await Promise.all([
      api.systemInfo(), api.views(), api.publicUsers().catch(() => null),
    ]);
    serverName.value = info.ServerName || 'BZMedia';
    version.value = info.Version || '';
    libraries.value = folders.Items || [];
    if (users) {
      publicUsers.value = Array.isArray(users) ? users : (users.Items || []);
      const me = publicUsers.value.find((u) => u.Id === api.getUserId());
      if (me) {
        currentUser.value = me.Name;
        isAdmin.value = Boolean(me.IsAdministrator);
      }
    }
    if (view.value === 'home') await loadItems();
    else if (view.value === 'library') await loadItems();
  });
  loading.value = false;
}

async function login(username, password) {
  loginBusy.value = true;
  await guard(async () => {
    const user = await api.login(username, password);
    currentUser.value = user.Name || username;
    isAdmin.value = Boolean(user.IsAdministrator);
    loggedIn.value = true;
    view.value = 'home';
    await loadAll();
  });
  loginBusy.value = false;
}

async function logout() {
  await guard(async () => {
    await api.logout();
    loggedIn.value = false;
    currentUser.value = '';
    isAdmin.value = false;
    resetBrowseState();
    libraries.value = [];
    detailItem.value = null;
    playingItem.value = null;
    view.value = 'home';
    await loadPublicUsers();
  });
}

async function rescan() {
  scanBusy.value = true;
  await guard(async () => {
    await api.rescan();
    showNotice('扫描完成，媒体索引已更新');
    await loadAll();
  });
  scanBusy.value = false;
}

function goHome() {
  selectedLib.value = '';
  search.value = '';
  kind.value = '';
  view.value = 'home';
  loadItems();
}
function openLibrary(id) {
  selectedLib.value = id;
  search.value = '';
  kind.value = '';
  view.value = 'library';
  loadItems();
}
function selectKind(value) {
  kind.value = value;
  view.value = 'library';
  loadItems();
}
function clearSearch() {
  search.value = '';
  if (selectedLib.value || kind.value) { view.value = 'library'; loadItems(); }
  else { view.value = 'home'; loadItems(); }
}
function resetFilters() {
  selectedLib.value = '';
  search.value = '';
  kind.value = '';
  view.value = 'home';
  loadItems();
}
function openSearch() {
  view.value = 'search';
}
function openHistory() {
  historyFrom = view.value === 'admin' ? prevView.value : view.value;
  prevView.value = view.value;
  view.value = 'history';
}
function openAdmin(tab) {
  prevView.value = view.value;
  adminTab.value = tab;
  view.value = 'admin';
}
function openDetail(item) {
  prevView.value = view.value;
  detailItem.value = item;
  view.value = 'detail';
}
function openHistoryItem(id) {
  const found = list.value.find((it) => it.Id === id);
  if (found) { openDetail(found); return; }
  guard(async () => {
    const data = await api.items({ limit: 500 });
    list.value = data.Items || [];
    const hit = list.value.find((it) => it.Id === id);
    if (hit) openDetail(hit);
    else error.value = '该媒体不在当前账号的可见库中，或已被移除。';
  });
}
function play(item) {
  prevView.value = 'detail';
  detailItem.value = item;
  playingItem.value = item;
  view.value = 'player';
}
function goBack() {
  if (view.value === 'player') { playingItem.value = null; view.value = prevView.value === 'player' ? 'detail' : prevView.value; }
  else if (view.value === 'detail') { detailItem.value = null; view.value = prevView.value === 'detail' ? 'home' : prevView.value; }
  else if (view.value === 'admin') { view.value = prevView.value; }
  else if (view.value === 'history' || view.value === 'search') { view.value = historyFrom || 'home'; }
  else { resetFilters(); }
}

watch(search, () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    if (!loggedIn.value || view.value === 'admin' || view.value === 'history') return;
    if (search.value.trim()) { view.value = 'library'; loadItems(); }
    else if (view.value === 'library') {
      if (selectedLib.value || kind.value) loadItems();
      else { view.value = 'home'; loadItems(); }
    }
  }, 250);
});

onMounted(async () => {
  await loadPublicUsers();
  if (loggedIn.value) await loadAll();
});
</script>

<template>
  <LoginView
    v-if="!loggedIn"
    :server-name="serverName"
    :version="version"
    :users="publicUsers"
    :busy="loginBusy"
    :error="error"
    @login="login"
  />

  <div v-else class="app-shell">
    <TopBar
      :active="view === 'library' ? 'library' : view === 'history' ? 'history' : view === 'search' ? 'search' : view === 'admin' ? 'admin' : 'home'"
      :search="search"
      :username="currentUser"
      :scan-busy="scanBusy"
      @update:search="search = $event"
      @home="goHome"
      @library="openLibrary('')"
      @search-page="openSearch"
      @history="openHistory"
      @admin="openAdmin('library')"
      @rescan="rescan"
      @logout="logout"
    />

    <div v-if="error && view !== 'detail'" class="state-box" role="alert">
      <div>{{ error }}</div>
      <div class="state-actions"><button class="btn btn-primary" type="button" @click="loadAll">重新加载</button></div>
    </div>
    <div v-else-if="notice" class="toast" role="status">{{ notice }}</div>

    <HomeView
      v-if="view === 'home'"
      :libraries="libraries"
      :items="sortedList"
      :loading="loading"
      :image-url="api.imageUrl"
      :scan-busy="scanBusy"
      :is-admin="isAdmin"
      @open-library="openLibrary"
      @detail="openDetail"
      @play="play"
      @history="openHistory"
      @search="openSearch"
      @rescan="rescan"
      @admin="openAdmin"
    />
    <LibraryView
      v-else-if="view === 'library'"
      :libraries="libraries"
      :title="libraryTitle"
      :items="sortedList"
      :total="total"
      :sort="sort"
      :selected-lib="selectedLib"
      :kind="kind"
      :loading="loading"
      :search-term="search.trim()"
      :is-search="isSearch"
      :image-url="api.imageUrl"
      :scan-busy="scanBusy"
      @update:sort="sort = $event"
      @select-library="openLibrary"
      @select-kind="selectKind"
      @detail="openDetail"
      @clear-search="clearSearch"
      @reset-filters="resetFilters"
      @rescan="rescan"
      @back="goHome"
    />
    <DetailView
      v-else-if="view === 'detail'"
      :item="detailItem"
      :image-url="api.imageUrl"
      @back="goBack"
      @play="play"
    />
    <PlayerView
      v-else-if="view === 'player'"
      :item="playingItem"
      @back="goBack"
    />
    <HistoryView
      v-else-if="view === 'history'"
      :username="currentUser"
      @open-item="openHistoryItem"
      @back="goBack"
    />
    <AdminView
      v-else-if="view === 'admin'"
      :initial-tab="adminTab"
      :libraries="libraries"
      :scan-busy="scanBusy"
      :error="error && view === 'admin' ? error : ''"
      :username="currentUser"
      @rescan="rescan"
      @close="goBack"
    />
    <LibraryView
      v-else-if="view === 'search'"
      :libraries="libraries"
      :title="isSearch ? '搜索：' + search.trim() : '搜索媒体'"
      :items="sortedList"
      :total="total"
      :sort="sort"
      :selected-lib="selectedLib"
      :kind="kind"
      :loading="loading"
      :search-term="search.trim()"
      :is-search="isSearch"
      :image-url="api.imageUrl"
      :scan-busy="scanBusy"
      @update:sort="sort = $event"
      @select-library="openLibrary"
      @select-kind="selectKind"
      @detail="openDetail"
      @clear-search="clearSearch"
      @reset-filters="resetFilters"
      @rescan="rescan"
      @back="goHome"
    />
  </div>

  <aside class="theme-switcher" role="group" aria-label="外观切换">
    <span class="ts-label">外观</span>
    <button v-for="t in [['star','星图'],['night','夜卷'],['plain','素宣']]" :key="t[0]" class="ts-btn" type="button" :aria-pressed="theme === t[0]" @click="applyTheme(t[0])">{{ t[1] }}</button>
  </aside>
</template>