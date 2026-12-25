<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { NButton, NInput, useMessage } from 'naive-ui';
import { ApiError, request } from '../api';

interface DirEntry { name: string; path: string }
interface BrowseResult { path: string; parent: string | null; directories: DirEntry[] }

const emit = defineEmits<{ select: [path: string]; close: [] }>();
const message = useMessage();
const current = ref<BrowseResult | null>(null);
const input = ref('');
const loading = ref(false);
const error = ref('');

async function browse(path = ''): Promise<void> {
  loading.value = true;
  error.value = '';
  try {
    const query = path ? `?path=${encodeURIComponent(path)}` : '';
    current.value = await request<BrowseResult>('/System/DirectoryBrowse' + query);
    input.value = current.value.path;
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '无法读取服务器目录';
  } finally {
    loading.value = false;
  }
}

function choose(): void {
  const value = input.value.trim();
  if (!value) {
    message.warning('请先选择或输入目录');
    return;
  }
  emit('select', value);
  emit('close');
}

onMounted(() => browse());
</script>

<template>
  <div class="dir-picker" role="dialog" aria-modal="true" aria-label="浏览服务器目录">
    <div class="dir-picker-head">
      <div><strong>浏览服务器目录</strong><span class="muted-text">只读浏览，选择本地文件夹作为媒体库路径</span></div>
      <n-button size="small" quaternary @click="emit('close')">关闭</n-button>
    </div>
    <div class="dir-picker-path">
      <n-input v-model:value="input" placeholder="当前目录路径" />
      <n-button secondary :loading="loading" @click="browse(input.trim())">进入</n-button>
      <n-button quaternary :disabled="!current?.parent" @click="browse(current?.parent ?? '')">上级</n-button>
    </div>
    <div v-if="error" class="notice notice-error" role="alert">{{ error }}</div>
    <ul v-else class="dir-picker-list">
      <li v-for="dir in current?.directories ?? []" :key="dir.path">
        <button type="button" class="dir-picker-item" @dblclick="browse(dir.path)" @click="input = dir.path">
          <span class="dir-icon" aria-hidden="true">▸</span><span class="dir-name" :title="dir.path">{{ dir.name }}</span>
          <n-button size="tiny" quaternary @click.stop="browse(dir.path)">展开</n-button>
        </button>
      </li>
      <li v-if="current && !current.directories.length" class="muted-text dir-picker-empty">该目录下没有可显示的子文件夹</li>
    </ul>
    <div class="dir-picker-foot">
      <span class="muted-text">双击目录进入；网络路径或容器挂载目录可直接手填</span>
      <n-button type="primary" @click="choose">使用此路径</n-button>
    </div>
  </div>
</template>
