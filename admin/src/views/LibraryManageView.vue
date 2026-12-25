<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import { NButton, NInput, NModal, NSelect, useMessage } from 'naive-ui';
import { ApiError, request, type ItemsResult } from '../api';
import BrandMark from '../components/BrandMark.vue';
import DirectoryPicker from '../components/DirectoryPicker.vue';

interface ManagedLibrary {
  Id: string;
  Name: string;
  Kind: 'movie' | 'tv';
  CollectionType: string;
  Path: string;
}

interface LibrariesResponse extends ItemsResult<ManagedLibrary> {
  ok: boolean;
  IndexedItems: number;
}

const message = useMessage();
const loading = ref(false);
const saving = ref(false);
const error = ref('');
const unauthorized = ref(false);
const libraries = ref<ManagedLibrary[]>([]);
const indexedItems = ref(0);
const showModal = ref(false);
const editingId = ref<string | null>(null);
const form = reactive({ name: '', kind: 'movie' as 'movie' | 'tv', path: '' });
const showPicker = ref(false);
const kindOptions = [
  { label: '电影', value: 'movie' },
  { label: '剧集', value: 'tv' },
];

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  unauthorized.value = false;
  try {
    const data = await request<LibrariesResponse>('/Library/Libraries');
    libraries.value = data.Items ?? [];
    indexedItems.value = data.IndexedItems ?? 0;
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else error.value = err instanceof Error ? err.message : '无法读取媒体库配置';
  } finally {
    loading.value = false;
  }
}

function openCreate(): void {
  editingId.value = null;
  form.name = '';
  form.kind = 'movie';
  form.path = '';
  showModal.value = true;
  showPicker.value = false;
}

function openEdit(lib: ManagedLibrary): void {
  editingId.value = lib.Id;
  form.name = lib.Name;
  form.kind = lib.Kind;
  form.path = lib.Path;
  showModal.value = true;
  showPicker.value = false;
}

async function save(): Promise<void> {
  saving.value = true;
  try {
    const body = { name: form.name.trim(), kind: form.kind, path: form.path.trim() };
    if (editingId.value) {
      await request(`/Library/Libraries/${encodeURIComponent(editingId.value)}`, { method: 'PUT', body });
      message.success('媒体库已更新并重建索引');
    } else {
      await request('/Library/Libraries', { method: 'POST', body });
      message.success('媒体库已添加并扫描');
    }
    showModal.value = false;
    await load();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    message.error(err instanceof Error ? err.message : '保存失败');
  } finally {
    saving.value = false;
  }
}

async function remove(lib: ManagedLibrary): Promise<void> {
  try {
    await request(`/Library/Libraries/${encodeURIComponent(lib.Id)}`, { method: 'DELETE' });
    message.success(`已删除媒体库「${lib.Name}」及其索引`);
    await load();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    message.error(err instanceof Error ? err.message : '删除失败');
  }
}

onMounted(load);
</script>

<template>
  <div v-if="unauthorized" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div>
    <h3>登录状态已失效</h3><p>管理接口返回 401，请重新登录以继续维护。</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else-if="error" class="state-box" role="alert">
    <div class="state-ornament"><BrandMark :size="40" /></div>
    <h3>无法读取媒体库配置</h3><p>{{ error }}</p>
    <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
  </div>
  <div v-else>
    <div class="admin-hero surface">
      <div>
        <div class="admin-kicker">媒体库目录 · 持久化配置</div>
        <h2>媒体库管理</h2>
        <p>全新安装默认为 0 个媒体库。填写服务器上的本地目录后保存，配置写入 data/libraries.json 并立即扫描；编辑或删除会同步更新索引与账号可见库。</p>
        <p class="muted-text">当前已配置 {{ libraries.length }} 个媒体库，共索引 {{ indexedItems }} 个媒体条目。</p>
      </div>
      <div class="lib-toolbar-actions"><n-button secondary :loading="loading" @click="load">扫描媒体库文件</n-button><n-button type="primary" @click="openCreate">新增媒体库</n-button></div>
    </div>
    <section class="admin-section" aria-labelledby="managed-lib-title">
      <div class="section-head"><div><h2 id="managed-lib-title">已配置目录</h2><span class="section-sub">目录路径由服务器扫描使用；可填绝对路径或相对 BZMedia 工作目录的路径</span></div></div>
      <div class="surface lib-manage-table">
        <div class="lib-manage-row lib-manage-row-head"><span>库名称</span><span>类型</span><span>本地目录</span><span>操作</span></div>
        <div v-for="lib in libraries" :key="lib.Id" class="lib-manage-row">
          <span class="lib-name">{{ lib.Name }}</span>
          <span>{{ lib.CollectionType === 'tvshows' ? '剧集' : '电影' }}</span>
          <span class="lib-path" :title="lib.Path">{{ lib.Path }}</span>
          <span class="lib-ops"><n-button size="small" quaternary @click="openEdit(lib)">编辑</n-button><n-button size="small" quaternary type="error" @click="remove(lib)">删除</n-button></span>
        </div>
        <div v-if="!libraries.length" class="lib-empty">
          <div class="state-ornament"><BrandMark :size="40" /></div>
          <strong>还没有媒体库</strong>
          <p>点击「新增媒体库」，选择内容类型、填写显示名称并浏览本地目录；保存后立即开始扫描。</p>
        </div>
      </div>
    </section>
    <n-modal v-model:show="showModal" preset="card" :title="editingId ? '编辑媒体库' : '新增媒体库'" style="width: min(540px, 92vw)">
      <form class="lib-form" @submit.prevent="save">
        <label><span>显示名称</span><n-input v-model:value="form.name" placeholder="例如：电影 / 剧集" /></label>
        <label><span>内容类型</span><n-select v-model:value="form.kind" :options="kindOptions" /></label>
        <label><span>文件夹路径</span><div class="lib-path-row"><n-input v-model:value="form.path" placeholder="例如：D:\Media\Movies 或 ./media/movies" /><n-button secondary title="浏览服务器目录" @click="showPicker = true">浏览…</n-button></div></label>
        <p class="muted-text">目录必须已存在于运行 BZMedia 的主机上；选择或输入路径后保存，立即扫描并持久化。</p>
        <div class="lib-form-actions"><n-button quaternary @click="showModal = false">取消</n-button><n-button type="primary" :loading="saving" attr-type="submit">保存并扫描</n-button></div>
      </form>
      <DirectoryPicker v-if="showPicker" @select="(p) => (form.path = p)" @close="showPicker = false" />
    </n-modal>
  </div>
</template>