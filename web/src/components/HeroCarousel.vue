<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

const props = defineProps({
  items: { type: Array, default: () => [] },
  imageUrl: { type: Function, required: true },
});
const emit = defineEmits(['play', 'detail']);

const active = ref(0);
const paused = ref(false);
const failed = ref({});
const slides = computed(() => (props.items || []).slice(0, 6));
const current = computed(() => slides.value[active.value] || null);
let timer = null;

function startTimer() {
  clearInterval(timer);
  if (slides.value.length > 1 && !paused.value) {
    timer = setInterval(() => { active.value = (active.value + 1) % slides.value.length; }, 6000);
  }
}

function go(index) {
  if (!slides.value.length) return;
  active.value = (index + slides.value.length) % slides.value.length;
  startTimer();
}
function prev() { go(active.value - 1); }
function next() { go(active.value + 1); }
function onImgError(id) { failed.value = { ...failed.value, [id]: true }; }

watch(slides, () => { active.value = 0; failed.value = {}; startTimer(); });
watch(paused, startTimer);
onMounted(startTimer);
onUnmounted(() => clearInterval(timer));

const kindLabel = (item) => (item.Type === 'Episode' ? '剧集' : '电影');
const subtitle = computed(() => {
  const it = current.value;
  if (!it) return '';
  const parts = [];
  if (it.ProductionYear) parts.push(String(it.ProductionYear));
  if (it.ParentIndexNumber) parts.push('S' + it.ParentIndexNumber + (it.IndexNumber ? 'E' + it.IndexNumber : ''));
  if (it.Container) parts.push(it.Container);
  return parts.join(' · ');
});
</script>

<template>
  <section
    v-if="current"
    class="hero"
    aria-label="随机精选"
    @mouseenter="paused = true"
    @mouseleave="paused = false"
    @focusin="paused = true"
    @focusout="paused = false"
  >
    <div class="hero-media" aria-hidden="true">
      <img
        v-if="current.HasPrimaryImage && !failed[current.Id]"
        :key="current.Id"
        class="hero-bg"
        :src="imageUrl(current.Id)"
        :alt="''"
        @error="onImgError(current.Id)"
      />
      <svg class="hero-cloud" viewBox="0 0 420 180" fill="none" xmlns="http://www.w3.org/2000/svg">
        <path d="M18 132c26 0 34-22 60-22 18 0 22 14 40 14 26 0 30-38 58-38 22 0 24 20 44 20 20 0 24-30 48-30 24 0 28 18 48 18 22 0 28-24 52-24 18 0 24 12 34 12" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
        <path d="M46 152c24 0 28-14 50-14 18 0 22 10 38 10 22 0 26-22 48-22 20 0 22 14 42 14 20 0 24-20 46-20 20 0 24 12 44 12" stroke="currentColor" stroke-width="0.8" stroke-linecap="round" opacity=".6"/>
      </svg>
    </div>
    <div class="hero-shade" aria-hidden="true"></div>

    <div class="hero-content">
      <div class="hero-kicker">
        <span class="hero-kicker-mark" aria-hidden="true">✦</span>
        <span>BZMedia 精选 · 随机放映</span>
        <span class="hero-kicker-index">{{ String(active + 1).padStart(2, '0') }} / {{ String(slides.length).padStart(2, '0') }}</span>
      </div>
      <h2 class="hero-title">{{ current.Name }}</h2>
      <div class="hero-meta">
        <span class="hero-chip">{{ kindLabel(current) }}</span>
        <span v-if="subtitle">{{ subtitle }}</span>
        <span class="hero-sep" aria-hidden="true">·</span>
        <span class="hero-lib">{{ current._libraryName || '媒体库' }}</span>
      </div>
      <div class="hero-actions">
        <button class="btn btn-primary hero-play" type="button" @click="emit('play', current)">▶ 播放</button>
        <button class="btn hero-detail" type="button" @click="emit('detail', current)">查看详情</button>
      </div>
    </div>

    <div v-if="slides.length > 1" class="hero-controls">
      <button class="hero-arrow" type="button" aria-label="上一条精选" @click="prev">‹</button>
      <div class="hero-dots" role="tablist" aria-label="精选切换">
        <button
          v-for="(slide, idx) in slides"
          :key="slide.Id"
          class="hero-dot"
          :class="{ active: idx === active }"
          type="button"
          :aria-label="'切换到 ' + slide.Name"
          :aria-selected="idx === active"
          role="tab"
          @click="go(idx)"
        ></button>
      </div>
      <button class="hero-arrow" type="button" aria-label="下一条精选" @click="next">›</button>
    </div>
  </section>
</template>