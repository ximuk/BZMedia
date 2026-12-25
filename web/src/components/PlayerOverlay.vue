<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import * as api from '../api.js';

const props = defineProps({
  item: { type: Object, required: true },
  transcodeEnabled: { type: Boolean, default: false },
});
const emit = defineEmits(['close']);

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

function onKey(e) { if (e.key === 'Escape') emit('close'); }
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
  <div class="player-backdrop" @click.self="emit('close')">
    <section class="player" role="dialog" aria-modal="true" :aria-label="'播放 ' + item.Name">
      <div class="player-head">
        <span class="player-title">{{ item.Name }}<span v-if="item.ParentIndexNumber"> · S{{ item.ParentIndexNumber }}E{{ item.IndexNumber }}</span></span>
        <div class="player-tools">
          <select v-model="quality" class="quality-select" aria-label="播放画质">
            <option value="auto">原画直连</option>
            <option value="720" :disabled="!transcodeEnabled">720p 转码{{ transcodeEnabled ? '' : '（待后端支持）' }}</option>
            <option value="480" :disabled="!transcodeEnabled">480p 转码{{ transcodeEnabled ? '' : '（待后端支持）' }}</option>
          </select>
          <button class="icon-btn" type="button" aria-label="关闭播放器" @click="emit('close')">关闭</button>
        </div>
      </div>

      <video
        :key="videoKey"
        ref="videoEl"
        class="player-video"
        :src="src"
        controls
        autoplay
        playsinline
        @timeupdate="onTimeUpdate"
        @error="failed = true"
      ></video>

      <p class="player-status">当前：{{ quality === 'auto' ? '原画直连（支持拖动进度）' : quality + 'p 转码' }} · 按 Esc 关闭</p>
      <div v-if="failed" class="banner banner-error player-error" role="alert">
        <span>视频加载失败，可能是文件不可读、格式不受浏览器支持或转码服务未启用。</span>
        <span style="display:flex;gap:8px">
          <button class="btn" type="button" @click="retry">重试</button>
          <button v-if="quality !== 'auto'" class="btn" type="button" @click="backToDirect">切回原画</button>
        </span>
      </div>
    </section>
  </div>
</template>
