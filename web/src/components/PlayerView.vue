<script setup>
import { NButton } from 'naive-ui';
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import * as api from '../api.js';
const props = defineProps({ item: { type: Object, default: null } });
const emit = defineEmits(['back']);
const videoEl = ref(null);
const src = computed(() => props.item ? api.streamUrl(props.item.Id) : '');
watch(() => props.item, (it) => {
  if (!it) return;
  api.reportPlayback('started', it.Id, 0).catch(() => {});
}, { immediate: true });
function onTimeUpdate() {
  if (videoEl.value && props.item) {
    api.reportPlayback('progress', props.item.Id, Math.round((videoEl.value.currentTime || 0) * 10000000)).catch(() => {});
  }
}
function onEnded() {
  if (props.item) api.reportPlayback('stopped', props.item.Id, 0).catch(() => {});
}
function close() {
  if (props.item) api.reportPlayback('stopped', props.item.Id, Math.round((videoEl.value?.currentTime || 0) * 10000000)).catch(() => {});
  emit('back');
}
onBeforeUnmount(() => { if (props.item) api.reportPlayback('stopped', props.item.Id, 0).catch(() => {}); });
</script>
<template>
  <main class="player-stage">
    <div class="section-head"><h2>{{ item ? item.Name : '播放器' }}</h2><n-button secondary size="small" @click="close">返回</n-button></div>
    <video ref="videoEl" controls autoplay :src="src" @timeupdate="onTimeUpdate" @ended="onEnded"></video>
  </main>
</template>
