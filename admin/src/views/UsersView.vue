<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import {
  NButton,
  NDataTable,
  NInput,
  NModal,
  NSwitch,
  NTag,
  createDiscreteApi,
  type DataTableColumns,
} from 'naive-ui';
import { h } from 'vue';
import { ApiError, request, type ItemsResult, type LibraryView, type LocalUser } from '../api';
import BrandMark from '../components/BrandMark.vue';

const props = defineProps<{ allowedLibraries: string[] }>();
const { message, dialog } = createDiscreteApi(['message', 'dialog']);
const rows = ref<LocalUser[]>([]);
const libraries = ref<LibraryView[]>([]);
const loading = ref(false);
const error = ref('');
const unauthorized = ref(false);
const showModal = ref(false);
const editing = ref<LocalUser | null>(null);
const saving = ref(false);
const form = reactive({ name: '', password: '', isAdministrator: false, isDisabled: false, libraryIds: [] as string[] });

const columns: DataTableColumns<LocalUser> = [
  { title: '用户名', key: 'Name', width: 150 },
  { title: '状态', key: 'IsDisabled', width: 100, render: (row) => row.IsDisabled ? h(NTag, { type: 'warning', size: 'small' }, { default: () => '已禁用' }) : h(NTag, { type: 'success', size: 'small' }, { default: () => '启用' }) },
  { title: '角色', key: 'IsAdministrator', width: 100, render: (row) => row.IsAdministrator ? '管理员' : '普通用户' },
  { title: '可见媒体库', key: 'LibraryIds', ellipsis: { tooltip: true }, render: (row) => {
    const names = (row.LibraryIds ?? []).map((id) => libraries.value.find((lib) => lib.Id === id)?.Name ?? id);
    return names.length ? names.join(' · ') : '未分配';
  } },
  { title: '密码', key: 'HasPassword', width: 100, render: (row) => row.HasPassword ? '已设置' : '空密码' },
  { title: '用户 ID', key: 'Id', ellipsis: { tooltip: true } },
  {
    title: '操作',
    key: 'actions',
    width: 180,
    render: (row) => h('div', { style: 'display:flex;gap:8px;' }, [
      h(NButton, { size: 'small', quaternary: true, onClick: () => openEdit(row) }, { default: () => '编辑' }),
      h(NButton, { size: 'small', quaternary: true, type: 'error', onClick: () => confirmDelete(row) }, { default: () => '删除' }),
    ]),
  },
];

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  unauthorized.value = false;
  try {
    const [users, views] = await Promise.all([
      request<LocalUser[]>('/Users'),
      request<ItemsResult<LibraryView>>('/Library/MediaFolders'),
    ]);
    rows.value = users;
    libraries.value = views.Items ?? [];
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else error.value = err instanceof Error ? err.message : '加载用户列表失败';
  } finally {
    loading.value = false;
  }
}

function openCreate(): void {
  editing.value = null;
  form.name = '';
  form.password = '';
  form.isAdministrator = false;
  form.isDisabled = false;
  form.libraryIds = [...props.allowedLibraries];
  showModal.value = true;
}

function openEdit(user: LocalUser): void {
  editing.value = user;
  form.name = user.Name;
  form.password = '';
  form.isAdministrator = user.IsAdministrator;
  form.isDisabled = user.IsDisabled;
  form.libraryIds = [...(user.LibraryIds ?? [])];
  showModal.value = true;
}

async function save(): Promise<void> {
  saving.value = true;
  try {
    if (!editing.value) {
      await request('/Users', {
        method: 'POST',
        body: { Name: form.name.trim(), Pw: form.password, IsAdministrator: form.isAdministrator, LibraryIds: form.libraryIds },
      });
      message.success('用户已创建');
    } else {
      const body: Record<string, unknown> = {
        Name: form.name.trim(),
        IsAdministrator: form.isAdministrator,
        IsDisabled: form.isDisabled,
        LibraryIds: form.libraryIds,
      };
      if (form.password) body.Pw = form.password;
      await request('/Users/' + encodeURIComponent(editing.value.Id), { method: 'PUT', body });
      message.success('用户已更新');
    }
    showModal.value = false;
    await load();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
    else message.error(err instanceof Error ? err.message : '保存失败');
  } finally {
    saving.value = false;
  }
}

function confirmDelete(user: LocalUser): void {
  dialog.warning({
    title: '删除用户',
    content: `确定删除账号「${user.Name}」吗？此操作不可撤销。`,
    positiveText: '删除',
    negativeText: '取消',
    onPositiveClick: async () => {
      try {
        await request('/Users/' + encodeURIComponent(user.Id), { method: 'DELETE' });
        message.success('用户已删除');
        await load();
      } catch (err) {
        if (err instanceof ApiError && err.status === 401) unauthorized.value = true;
        else message.error(err instanceof Error ? err.message : '删除失败');
      }
    },
  });
}

onMounted(load);
</script>

<template>
  <div>
    <div v-if="unauthorized" class="state-box" role="alert">
      <div class="state-ornament"><BrandMark :size="40" /></div><h3>登录状态已失效</h3><p>请重新登录以管理用户。</p>
      <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
    </div>
    <div v-else-if="error" class="state-box" role="alert">
      <div class="state-ornament"><BrandMark :size="40" /></div><h3>无法获取用户列表</h3><p>{{ error }}</p>
      <div class="state-actions"><n-button type="primary" @click="load">重新加载</n-button></div>
    </div>
    <div v-else>
      <div class="panel-toolbar">
        <div class="section-sub">按账号隔离可见媒体库；管理员只能分配自己可见的库，未分配媒体库的账号无法浏览或播放</div>
        <div class="panel-filters"><n-button secondary @click="load" :loading="loading">刷新</n-button><n-button type="primary" @click="openCreate">新增用户</n-button></div>
      </div>
      <div class="surface" style="padding: 12px;">
        <n-data-table :columns="columns" :data="rows" :loading="loading" :bordered="false" :pagination="{ pageSize: 12 }" :row-key="(row: LocalUser) => row.Id" />
      </div>
      <div class="notice" style="margin-top: 16px;"><strong>说明：</strong>账号与可见库持久化于 data/state.json；后端始终保留至少一个启用中的管理员账号，禁止删除或禁用最后一个。</div>
      <n-modal v-model:show="showModal" preset="card" :title="editing ? '编辑用户' : '新增用户'" style="width: min(92vw, 520px);">
        <div style="display: grid; gap: 14px;">
          <label><span class="muted-text">用户名</span><n-input v-model:value="form.name" placeholder="请输入用户名" /></label>
          <label><span class="muted-text">{{ editing ? '新密码（留空表示不修改）' : '密码（可留空）' }}</span><n-input v-model:value="form.password" type="password" show-password-on="click" placeholder="请输入密码" /></label>
          <div style="display: flex; align-items: center; justify-content: space-between;"><span>管理员</span><n-switch v-model:value="form.isAdministrator" /></div>
          <div v-if="editing" style="display: flex; align-items: center; justify-content: space-between;"><span>禁用账号</span><n-switch v-model:value="form.isDisabled" /></div>
          <div>
            <span class="muted-text">可见媒体库（可多选）</span>
            <div style="display: grid; gap: 6px; margin-top: 6px; max-height: 180px; overflow-y: auto;">
              <label v-for="lib in libraries" :key="lib.Id" style="display: flex; align-items: center; gap: 8px;">
                <input type="checkbox" :value="lib.Id" v-model="form.libraryIds" />
                <span>{{ lib.Name }}（{{ lib.CollectionType === 'tvshows' ? '剧集' : '电影' }}）</span>
              </label>
              <span v-if="!libraries.length" class="muted-text">当前账号没有可分配的媒体库</span>
            </div>
          </div>
        </div>
        <template #footer>
          <div style="display: flex; justify-content: flex-end; gap: 8px;">
            <n-button @click="showModal = false">取消</n-button>
            <n-button type="primary" :loading="saving" @click="save">保存</n-button>
          </div>
        </template>
      </n-modal>
    </div>
  </div>
</template>
