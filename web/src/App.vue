<script setup>
import { computed, onMounted, ref, watch } from 'vue';
import * as api from './api.js';
import LoginView from './components/LoginView.vue';
import LibrarySidebar from './components/LibrarySidebar.vue';
import DiscoverView from './components/DiscoverView.vue';
import LibraryView from './components/LibraryView.vue';
import MediaDetailView from './components/MediaDetailView.vue';
import PlayerView from './components/PlayerView.vue';
import AdminView from './components/AdminView.vue';
import HistoryView from './components/HistoryView.vue';

const loggedIn = ref(Boolean(api.getToken()));
const serverName = ref('BZMedia');
const version = ref('');
const publicUsers = ref([]);
const currentUser = ref('');
const libraries = ref([]);
const selectedLib = ref('');
const search = ref('');
const kind = ref('');
const sort = ref('name');
const list = ref([]);
const total = ref(0);
const sections = ref([]);
const heroPool = ref([]);
const view = ref('discover');
const prevView = ref('discover');
const detailItem = ref(null);
const playingItem = ref(null);
const adminTab = ref('library');
const loginBusy = ref(false);
const scanBusy = ref(false);
const refreshBusy = ref(false);
const error = ref('');
const notice = ref('');
const mobileFilterOpen = ref(false);
const searchEl = ref(null);
let searchTimer = null;
const THEME_KEY = 'bzmedia-theme';
const THEMES = ['plain', 'star', 'night'];
const theme = ref('plain');
function applyTheme(name) {
  if (!THEMES.includes(name)) return;
  theme.value = name;
  document.documentElement.dataset.theme = name;
  try { localStorage.setItem(THEME_KEY, name); } catch { /* 忽略本地存储错误 */ }
}
try {
  const saved = localStorage.getItem(THEME_KEY);
  applyTheme(THEMES.includes(saved) ? saved : 'plain');
} catch { applyTheme('plain'); }
let historyFrom = 'discover';
let noticeTimer = null;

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

const detailLibraryName = computed(() => {
  if (!detailItem.value) return '';
  for (const sec of sections.value) {
    if (sec.items.some((it) => it.Id === detailItem.value.Id)) return sec.name;
  }
  if (selectedLib.value) {
    const lib = libraries.value.find((l) => l.Id === selectedLib.value);
    if (lib) return lib.Name;
  }
  return '';
});

function showNotice(text) {
  notice.value = text;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { notice.value = ''; }, 4000);
}

function shuffle(items) {
  const arr = [...items];
  for (let i = arr.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [arr[i], arr[j]] = [arr[j], arr[i]];
  }
  return arr;
}

function resetBrowseState() {
  list.value = [];
  sections.value = [];
  heroPool.value = [];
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
      view.value = 'discover';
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

async function loadSections() {
  await guard(async () => {
    const targets = selectedLib.value
      ? libraries.value.filter((l) => l.Id === selectedLib.value)
      : libraries.value;
    const groups = await Promise.all(targets.map(async (lib) => {
      const data = await api.items({ parentId: lib.Id, limit: 120 });
      return {
        id: lib.Id,
        name: lib.Name,
        collectionType: lib.CollectionType || '',
        items: data.Items || [],
      };
    }));
    sections.value = groups;
    list.value = groups.flatMap((g) => g.items);
    total.value = groups.reduce((sum, g) => sum + (Number(g.items.length) || 0), 0);
    const pool = groups.flatMap((g) => g.items.map((it) => ({ ...it, _libraryName: g.name })));
    const shuffled = shuffle(pool);
    heroPool.value = [...shuffled.filter((it) => it.HasPrimaryImage), ...shuffled.filter((it) => !it.HasPrimaryImage)].slice(0, 6);
  });
}

async function loadItems() {
  await guard(async () => {
    const data = await api.items({ parentId: selectedLib.value, search: search.value, kind: kind.value });
    list.value = data.Items || [];
    total.value = data.TotalRecordCount ?? list.value.length;
    sections.value = [];
    heroPool.value = [];
  });
}

async function loadAll() {
  await guard(async () => {
    const [info, folders, users] = await Promise.all([
      api.systemInfo(),
      api.views(),
      api.publicUsers().catch(() => null),
    ]);
    serverName.value = info.ServerName || 'BZMedia';
    version.value = info.Version || '';
    libraries.value = folders.Items || [];
    if (users) {
      publicUsers.value = Array.isArray(users) ? users : (users.Items || []);
      const me = publicUsers.value.find((u) => u.Id === api.getUserId());
      if (me) currentUser.value = me.Name;
    }
    if (view.value === 'discover') await loadSections();
    else if (view.value === 'library') await loadItems();
  });
}

async function login(username, password) {
  loginBusy.value = true;
  await guard(async () => {
    const user = await api.login(username, password);
    currentUser.value = user.Name || username;
    loggedIn.value = true;
    view.value = 'discover';
    await loadAll();
  });
  loginBusy.value = false;
}

async function logout() {
  await guard(async () => {
    await api.logout();
    loggedIn.value = false;
    currentUser.value = '';
    resetBrowseState();
    libraries.value = [];
    detailItem.value = null;
    playingItem.value = null;
    view.value = 'discover';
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

async function refreshMetadata(item) {
  refreshBusy.value = true;
  await guard(async () => {
    try {
      await api.refreshItem(item.Id);
      showNotice('元数据刷新请求已提交');
      await loadSections();
    } catch (e) {
      if (e.status === 404 || e.status === 501) {
        error.value = '在线刮削尚未在后端实现（缺少 /Items/{Id}/Refresh），当前仅支持文件名解析与本地封面。';
      } else {
        throw e;
      }
    }
  });
  refreshBusy.value = false;
}

function goDiscover() {
  selectedLib.value = '';
  search.value = '';
  kind.value = '';
  view.value = 'discover';
  loadSections();
}

function selectLibrary(id) {
  selectedLib.value = id;
  search.value = '';
  kind.value = '';
  mobileFilterOpen.value = false;
  view.value = id ? 'library' : 'discover';
  if (id) loadItems(); else loadSections();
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
  mobileFilterOpen.value = false;
  view.value = 'library';
  loadItems();
}

function clearSearch() {
  search.value = '';
  if (selectedLib.value) { view.value = 'library'; loadItems(); }
  else { view.value = 'discover'; loadSections(); }
}

function resetFilters() {
  selectedLib.value = '';
  search.value = '';
  kind.value = '';
  view.value = 'discover';
  loadSections();
}

function openHistory() {
  historyFrom = view.value === 'admin' ? prevView.value : view.value;
  prevView.value = view.value;
  view.value = 'history';
}

function openHistoryItem(id) {
  const found = list.value.find((it) => it.Id === id);
  if (found) {
    openDetail(found);
    return;
  }
  guard(async () => {
    const data = await api.items({ limit: 500 });
    list.value = data.Items || [];
    const hit = list.value.find((it) => it.Id === id);
    if (hit) openDetail(hit);
    else error.value = '该媒体不在当前账号的可见库中，或已被移除。';
  });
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

function play(item) {
  prevView.value = 'detail';
  detailItem.value = item;
  playingItem.value = item;
  view.value = 'player';
}

function goBack() {
  if (view.value === 'player') { playingItem.value = null; view.value = prevView.value === 'player' ? 'detail' : prevView.value; }
  else if (view.value === 'detail') { detailItem.value = null; view.value = prevView.value === 'detail' ? 'discover' : prevView.value; }
  else if (view.value === 'admin') { view.value = prevView.value; }
  else if (view.value === 'history') { view.value = historyFrom; }
  else { resetFilters(); }
}

function mobileBrowse() {
  if (view.value === 'admin') goBack();
  window.scrollTo({ top: 0, behavior: 'smooth' });
}

function mobileSearch() {
  if (view.value === 'admin') view.value = prevView.value;
  setTimeout(() => searchEl.value?.focus(), 0);
}

watch(search, () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    if (!loggedIn.value || view.value === 'admin' || view.value === 'history') return;
    if (search.value.trim()) { view.value = 'library'; loadItems(); }
    else if (view.value === 'library') {
      if (selectedLib.value || kind.value) loadItems();
      else { view.value = 'discover'; loadSections(); }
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
    v-if='!loggedIn'
    :server-name='serverName'
    :version='version'
    :users='publicUsers'
    :busy='loginBusy'
    :error='error'
    @login='login'
  />

  <div v-else class='app-shell'>
    <LibrarySidebar
      server-name='BZMedia'
      :version='version'
      :libraries='libraries'
      :selected-lib='selectedLib'
      :active-view="view === 'admin' ? 'admin' : 'browse'"
      :username='currentUser'
      @select-library='selectLibrary'
      @open-admin='openAdmin'
      @logout='logout'
    />

    <div class='main'>
      <header class='mobile-top'>
        <span class='side-name'>BZMedia</span>
        <div style='display:flex;gap:8px'>
          <button class='icon-btn' type='button' @click='mobileFilterOpen = !mobileFilterOpen'>筛选</button>
          <button class='icon-btn' type='button' :disabled='scanBusy' @click='rescan'>{{ scanBusy ? '扫描中' : '重扫' }}</button>
        </div>
      </header>
      <nav class='mobile-libs' aria-label='媒体库'>
        <button class='mobile-lib' :class='{ active: !selectedLib && view !== "admin" }' type='button' @click='goDiscover'>全部媒体</button>
        <button
          v-for='lib in libraries'
          :key='lib.Id'
          class='mobile-lib'
          :class='{ active: selectedLib === lib.Id && view !== "admin" }'
          type='button'
          @click='selectLibrary(lib.Id)'
        >{{ lib.Name }}</button>
      </nav>

      <div class='topbar'>
        <div class='search-wrap'>
          <input
            ref='searchEl'
            v-model='search'
            class='search-input'
            type='search'
            placeholder='搜索片名或文件名…'
            aria-label='搜索媒体'
          />
          <button v-if='search' class='search-clear' type='button' aria-label='清除搜索' @click='clearSearch'>×</button>
        </div>
        <div class='filter-pills' :class='{ "mobile-open": mobileFilterOpen }' role='group' aria-label='类型筛选'>
          <button class='pill' :class='{ active: !kind }' type='button' @click='selectKind("")'>全部</button>
          <button class='pill' :class='{ active: kind === "Movie" }' type='button' @click='selectKind("Movie")'>电影</button>
          <button class='pill' :class='{ active: kind === "Episode" }' type='button' @click='selectKind("Episode")'>剧集</button>
        </div>
        <div class='top-actions'>
          <button class='btn' type='button' :class='{ active: view === "history" }' @click='openHistory'>观看记录</button>
          <button class='btn' type='button' :disabled='scanBusy' @click='rescan'>
            {{ scanBusy ? '扫描中…' : '重新扫描' }}
          </button>
        </div>
      </div>

      <div v-if='error && view !== "detail"' class='banner banner-error' role='alert'>
        <span>{{ error }}</span>
        <button class='btn' type='button' @click='loadAll()'>重试</button>
      </div>
      <div v-else-if='notice' class='banner banner-info' role='status'>{{ notice }}</div>

      <DiscoverView
        v-if='view === "discover"'
        :sections='sections'
        :hero-pool='heroPool'
        :image-url='api.imageUrl'
        :scan-busy='scanBusy'
        @play='play'
        @detail='openDetail'
        @open-library='openLibrary'
        @rescan='rescan'
        @open-admin='openAdmin'
      />

      <LibraryView
        v-else-if='view === "library"'
        :title='libraryTitle'
        :items='sortedList'
        :total='total'
        :sort='sort'
        :search-term='search.trim()'
        :is-search='isSearch'
        :image-url='api.imageUrl'
        :scan-busy='scanBusy'
        @update:sort='sort = $event'
        @detail='openDetail'
        @clear-search='clearSearch'
        @reset-filters='resetFilters'
        @rescan='rescan'
        @back='goDiscover'
      />

      <MediaDetailView
        v-else-if='view === "detail"'
        :item='detailItem'
        :library-name='detailLibraryName'
        :image-url='api.imageUrl'
        :refresh-busy='refreshBusy'
        :refresh-error='error'
        :refresh-notice='notice'
        @back='goBack'
        @play='play'
        @refresh='refreshMetadata'
      />

      <PlayerView
        v-else-if='view === "player"'
        :item='playingItem'
        :transcode-enabled='false'
        @back='goBack'
      />

      <HistoryView
        v-else-if='view === "history"'
        :username='currentUser'
        @open-item='openHistoryItem'
        @back='goBack'
      />

      <AdminView
        v-else-if='view === "admin"'
        :initial-tab='adminTab'
        :libraries='libraries'
        :scan-busy='scanBusy'
        :error='error && view === "admin" ? error : ""'
        :username='currentUser'
        @rescan='rescan'
        @close='goBack'
      />
    </div>

    <nav class='mobile-bottom' aria-label='主导航'>
      <button class='mobile-tab' :class='{ active: view !== "admin" }' type='button' @click='mobileBrowse'>媒体</button>
      <button class='mobile-tab' type='button' @click='mobileSearch'>搜索</button>
      <button class='mobile-tab' :class='{ active: view === "history" }' type='button' @click='openHistory'>记录</button>
      <button class='mobile-tab' :class='{ active: view === "admin" }' type='button' @click='openAdmin("library")'>管理</button>
      <button class='mobile-tab' type='button' @click='logout'>退出</button>
    </nav>
  </div>

  <div class="theme-switcher" role="group" aria-label="外观切换">
    <button
      v-for="t in [['plain', '素宣'], ['star', '星图'], ['night', '夜卷']]"
      :key="t[0]"
      class="ts-btn"
      type="button"
      :aria-pressed="theme === t[0]"
      @click="applyTheme(t[0])"
    >{{ t[1] }}</button>
  </div>
</template>