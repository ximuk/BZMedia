<script setup>
import { computed } from 'vue';
import OrnamentIcon from './OrnamentIcon.vue';
const props = defineProps({ item: { type: Object, default: null }, imageUrl: { type: Function, required: true } });
const emit = defineEmits(['back', 'play']);
const meta = computed(() => {
  const it = props.item;
  if (!it) return '';
  return [it.ProductionYear, it.Type === 'Episode' ? `S${it.ParentIndexNumber || 1}E${it.IndexNumber || 1}` : '电影', it.Container, it.Size ? (it.Size / 1024 / 1024 / 1024).toFixed(2) + ' GB' : ''].filter(Boolean).join(' · ');
});
</script>
<template>
  <main class="page">
    <div class="page-head"><div class="ph-crumb"><button class="btn-ghost" type="button" @click="emit('back')">← 返回</button> / BZMedia</div></div>
    <div v-if="item" class="detail-hero">
      <div class="detail-poster"><img v-if="item.HasPrimaryImage" :src="imageUrl(item.Id)" :alt="item.Name"><span v-else class="mc-fallback"><OrnamentIcon :size="48" /></span></div>
      <div class="detail-info"><h1>{{ item.Name }}</h1><p class="detail-meta">{{ meta }}</p><p class="detail-desc">{{ item.Overview || '该文件来自本地媒体库，未包含额外简介。' }}</p><div class="detail-actions"><button class="btn btn-primary" type="button" @click="emit('play', item)">播放</button><button class="btn btn-secondary" type="button" @click="emit('back')">返回</button></div></div>
    </div>
  </main>
</template>