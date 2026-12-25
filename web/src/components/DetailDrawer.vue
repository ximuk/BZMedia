<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

const props = defineProps({
  item: { type: Object, default: null },
  imageUrl: { type: Function, required: true },
  refreshBusy: { type: Boolean, default: false },
  refreshError: { type: String, default: '' },
  refreshNotice: { type: String, default: '' },
});
const emit = defineEmits(['close', 'play', 'refresh']);
const imgFailed = ref(false);

watch(() => props.item, () => { imgFailed.value = false; });

function onKey(e) { if (e.key === 'Escape') emit('close'); }
onMounted(() => window.addEventListener('keydown', onKey));
onUnmounted(() => window.removeEventListener('keydown', onKey));

const info = computed(() => {
  const it = props.item || {};
  const rows = [];
  if (it.SeriesName) rows.push(['剧名', it.SeriesName]);
  if (it.ParentIndexNumber) rows.push(['季集', 'S' + it.ParentIndexNumber + (it.IndexNumber ? 'E' + it.IndexNumber : '')]);
  if (it.ProductionYear) rows.push(['年份', String(it.ProductionYear)]);
  if (it.Container) rows.push(['格式', it.Container]);
  if (it.Size) rows.push(['大小', (Number(it.Size) / 1024 / 1024 / 1024).toFixed(2) + ' GB']);
  return rows;
});
</script>

<template>
  <div v-if="item" class="backdrop" @click.self="emit('close')">
    <section class="drawer" role="dialog" aria-modal="true" :aria-label="item.Name">
      <div class="drawer-head">
        <span class="drawer-kicker">媒体详情</span>
        <button class="icon-btn" type="button" aria-label="关闭详情" @click="emit('close')">关闭</button>
      </div>

      <div class="drawer-cover">
        <img
          v-if="item.HasPrimaryImage && !imgFailed"
          :src="imageUrl(item.Id)"
          :alt="item.Name"
          @error="imgFailed = true"
        />
        <span v-else>无封面</span>
      </div>

      <div>
        <h2 class="drawer-title">{{ item.Name }}</h2>
        <div class="drawer-tags" style="margin-top:10px">
          <span class="tag">{{ item.Type === 'Episode' ? '剧集' : '电影' }}</span>
          <span v-if="item.ProductionYear" class="tag">{{ item.ProductionYear }}</span>
          <span v-if="item.Container" class="tag">{{ item.Container }}</span>
        </div>
      </div>

      <p v-if="info.length" class="drawer-meta">
        <span v-for="row in info" :key="row[0]" style="display:block">{{ row[0] }}：{{ row[1] }}</span>
      </p>

      <div class="drawer-actions">
        <button class="btn btn-primary btn-full" type="button" @click="emit('play', item)">播放</button>
        <button class="btn btn-full" type="button" :disabled="refreshBusy" @click="emit('refresh', item)">
          {{ refreshBusy ? '刷新中…' : '刷新元数据（在线刮削）' }}
        </button>
      </div>

      <div v-if="refreshError" class="banner banner-error" role="alert" style="margin:0">{{ refreshError }}</div>
      <div v-else-if="refreshNotice" class="banner banner-info" style="margin:0">{{ refreshNotice }}</div>
      <p class="drawer-note">在线刮削需要后端接入外部元数据服务；未启用时刷新会返回明确提示，不影响原文件播放。</p>
    </section>
  </div>
</template>
