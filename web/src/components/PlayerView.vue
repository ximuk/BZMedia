<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import * as api from '../api.js';

const props = defineProps({
  item: { type: Object, required: true },
  transcodeEnabled: { type: Boolean, default: false },
});
const emit = defineEmits(['back']);

const quality = ref('auto');
const videoKey = ref(0);
const failed = ref(false);
const videoEl = ref(null);
let lastReport = 0;

const src = computed(() => {
  if (props.transcodeEnabled && quality.value !== 'auto') {
    return api.transcodeUrl(props.item.Id, Number(quality.value));
  }
  return api.streamUrl(props.item.Id);
});

function onKey(e) { if (e.key === 'Escape') emit('back'); }
function retry() { failed.value = false; videoKey.value += 1; }
function backToDirect() { quality.value = 'auto'; retry(); }
function onTimeUpdate() {
  const now = Date.now();
  if (now - lastReport < 10000) return;
  lastReport = now;
  api.reportPlayback('progress', props.item.Id, Math.round((videoEl.value?.currentTime || 0) * 10000000)).catch(() => {});
}

watch(() => props.item.Id, () => { quality.value = 'auto'; failed.value = false; });
onMounted(() => {
  window.addEventListener('keydown', onKey);
  api.reportPlayback('started', props.item.Id).catch(() => {});
});
onUnmounted(() => {
  window.removeEventListener('keydown', onKey);
  api.reportPlayback('stopped', props.item.Id).catch(() => {});
});
</script>

<template>
  <div class='view view-player'>
    <div class='page-head'>
      <button class='page-back' type='button' @click='emit("back")'>‹ 返回详情</button>
      <div class='player-title-inline'>{{ item.Name }}<span v-if='item.ParentIndexNumber'> · S{{ item.ParentIndexNumber }}E{{ item.IndexNumber }}</span></div>
      <select v-model='quality' class='quality-select' aria-label='播放画质'>
        <option value='auto'>原画直连</option>
        <option value='720' :disabled='!transcodeEnabled'>720p 转码{{ transcodeEnabled ? '' : '（待后端支持）' }}</option>
        <option value='480' :disabled='!transcodeEnabled'>480p 转码{{ transcodeEnabled ? '' : '（待后端支持）' }}</option>
      </select>
    </div>
    <div class='player-stage'>
      <video
        :key='videoKey'
        ref='videoEl'
        class='player-video'
        :src='src'
        controls
        autoplay
        playsinline
        @timeupdate='onTimeUpdate'
        @error='failed = true'
      ></video>
    </div>
    <p class='player-status'>当前：{{ quality === 'auto' ? '原画直连（支持拖动进度）' : quality + 'p 转码' }} · 按 Esc 返回</p>
    <div v-if='failed' class='banner banner-error player-error' role='alert'>
      <span>视频加载失败，可能是文件不可读、格式不受浏览器支持或转码服务未启用。</span>
      <span style='display:flex;gap:8px'>
        <button class='btn' type='button' @click='retry'>重试</button>
        <button v-if="quality !== 'auto'" class='btn' type='button' @click='backToDirect'>切回原画</button>
      </span>
    </div>
  </div>
</template>