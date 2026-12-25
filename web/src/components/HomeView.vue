<script setup>
import { computed, ref } from 'vue';
import { NButton, NEmpty, NSpin } from 'naive-ui';
import { useMessage } from 'naive-ui';
import { appearance } from '../theme.js';
const props = defineProps({
  libraries: { type: Array, default: () => [] },
  items: { type: Array, default: () => [] },
  loading: { type: Boolean, default: false },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['open-library', 'detail', 'play', 'history', 'search', 'rescan', 'admin']);
const message = useMessage();
const heroIndex = ref(0);
const heroPool = computed(() => props.items.slice(0, 6));
const heroItem = computed(() => heroPool.value[heroIndex.value % Math.max(heroPool.value.length, 1)] || null);
const stripItems = computed(() => props.items.filter((it) => it.Type !== 'Episode').slice(0, 12));
const latestItems = computed(() => props.items.filter((it) => it.Type === 'Episode').slice(0, 12));
const heroMeta = computed(() => {
  const it = heroItem.value;
  if (!it) return '年份 · 类型 · 评分';
  return [it.ProductionYear, it.Type === 'Episode' ? '剧集' : '电影', it.Container].filter(Boolean).join(' · ');
});
function stepHero(delta) {
  if (!heroPool.value.length) return;
  heroIndex.value = (heroIndex.value + delta + heroPool.value.length) % heroPool.value.length;
}
function scrollRail(event, delta) {
  const track = event.currentTarget.parentElement.querySelector('.rail-track');
  if (track) track.scrollBy({ left: delta, behavior: 'smooth' });
}
function notify(text) { message.info(text); }
</script>
<template>
  <main class="page">
    <section v-if="loading" class="state-box" aria-busy="true">
      <n-spin size="large" /><p>正在读取个人媒体库…</p>
    </section>
    <div v-else-if="!libraries.length && !items.length" class="state-box" role="status">
      <div class="state-ornament"><svg width="40" height="40" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z"/></svg></div>
      <h3>媒体库还没有视频</h3>
      <p>在 config.toml 中配置电影或剧集目录，然后点击「重新扫描」建立索引。</p>
      <div class="state-actions">
        <n-button type="primary" :loading="scanBusy" @click="emit('rescan')">重新扫描</n-button>
        <n-button secondary @click="emit('admin')">查看库配置</n-button>
      </div>
    </div>
    <template v-else>
      <section class="hero" aria-label="随机精选">
        <div class="hero-stage" aria-hidden="true">
          <span class="hero-watermark">白泽 media</span><span class="hero-wm-sub">BAIZE MEDIA</span>
        </div>
        <div class="hero-cloud" aria-hidden="true"><svg width="520" height="360" viewBox="0 0 520 360" fill="none"><path d="M-20 250c60-95 118-75 160-20 38-110 104-155 178-174-28 82-68 144-126 190 38-5 75 10 112 43-92 24-176 7-234-34-36 38-68 52-90 45Z" stroke-width="1.6" class="cloud-path"/><path d="M-10 290c70-40 130-28 184 10 26-70 76-112 146-136-22 60-56 106-104 138 30-4 60 6 88 26-72 18-138 6-186-24-32 26-62 36-86 30Z" class="cloud-accent" stroke-width="1"/><circle cx="392" cy="72" r="34" stroke-width="1.2" class="cloud-ring"/><g transform="translate(326,142) scale(0.62)"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z" class="hero-mark"/></g><circle cx="332" cy="58" r="1.5" class="cloud-dot-b"/></svg></div>
        <div class="hero-copy">
          <h2 class="hero-title">{{ heroItem ? heroItem.Name : '媒体标题占位' }}</h2>
          <p class="hero-meta">{{ heroMeta }}</p>
          <p class="hero-desc">{{ heroItem && heroItem.Overview ? heroItem.Overview : '从本地已索引媒体中随机展示，封面与基础元信息直接来自 BZMedia 服务。' }}</p>
          <div class="hero-actions">
            <n-button v-if="heroItem" type="primary" @click="emit('play', heroItem)">播放</n-button>
            <n-button v-if="heroItem" secondary @click="emit('detail', heroItem)">查看详情</n-button>
            <n-button v-else type="primary" @click="emit('rescan')">重新扫描</n-button>
          </div>
        </div>
        <div class="hero-controls">
          <button class="hero-arrow" type="button" aria-label="上一条精选" @click="stepHero(-1)">‹</button>
          <div class="hero-dots" role="tablist" aria-label="精选切换">
            <button v-for="(_, i) in Math.max(heroPool.length, 4)" :key="i" class="hero-dot" type="button" :aria-label="'第 ' + (i + 1) + ' 条'" :aria-selected="heroIndex % Math.max(heroPool.length, 4) === i" @click="heroIndex = i"></button>
          </div>
          <button class="hero-arrow" type="button" aria-label="下一条精选" @click="stepHero(1)">›</button>
        </div>
      </section>

      <section class="home-section" aria-labelledby="sec-libs">
        <div class="section-head">
          <div><h2 id="sec-libs">我的媒体库</h2><span class="section-sub">按当前账号分配可见范围</span></div>
          <button class="section-link" type="button" @click="emit('open-library', '')">浏览全部 <span aria-hidden="true">→</span></button>
        </div>
        <div class="lib-grid">
          <button v-for="(lib, idx) in libraries" :key="lib.Id" class="lib-card" type="button" @click="emit('open-library', lib.Id)">
            <span class="lib-banner">
              <span class="lib-tiles" :data-v="idx % 5"><i></i><i></i><i></i></span>
              <span class="lib-veil"></span>
              <span class="lib-caption"><strong>{{ lib.Name }}</strong><small>{{ lib.CollectionType || 'LIBRARY' }}</small></span>
            </span>
            <span class="lib-name">{{ lib.Name }}</span>
          </button>
        </div>
      </section>

      <section class="home-section" aria-labelledby="sec-continue">
        <div class="section-head">
          <div><h2 id="sec-continue">继续观看 <button class="head-chevron" type="button" aria-label="查看全部观看记录" @click="emit('history')">›</button></h2><span class="section-sub">最近媒体条目</span></div>
          <button class="section-link" type="button" @click="emit('history')">全部记录 <span aria-hidden="true">→</span></button>
        </div>
        <div class="rail"><div class="rail-track strip-track">
          <button v-for="(it, idx) in stripItems" :key="it.Id" class="strip-card" type="button" @click="emit('detail', it)">
            <span class="strip-art" :data-v="idx % 5">
              <img v-if="it.HasPrimaryImage" :src="imageUrl(it.Id)" :alt="it.Name" loading="lazy">
              <span class="strip-veil"></span><span class="strip-badge">{{ it.Type === 'Episode' ? '剧集' : '电影' }}</span>
            </span>
            <span class="strip-title">{{ it.Name }}</span>
            <span class="strip-sub">{{ it.ProductionYear || '年份' }} · {{ it.Container || '视频' }}</span>
          </button>
        </div><button class="row-next" type="button" aria-label="向右浏览" @click="scrollRail($event, 420)">›</button></div>
      </section>

      <section class="home-section" aria-labelledby="sec-new">
        <div class="section-head">
          <div><h2 id="sec-new">最新更新剧集 <button class="head-chevron" type="button" aria-label="查看全部剧集" @click="emit('search')">›</button></h2><span class="section-sub">按最近索引排列</span></div>
          <button class="section-link" type="button" @click="emit('search')">完整列表 <span aria-hidden="true">→</span></button>
        </div>
        <div class="rail"><div class="rail-track poster-track">
          <button v-for="(it, idx) in latestItems" :key="it.Id" class="poster-card" type="button" @click="emit('detail', it)">
            <span class="poster-art" :data-v="idx % 5">
              <img v-if="it.HasPrimaryImage" :src="imageUrl(it.Id)" :alt="it.Name" loading="lazy">
              <span v-else class="poster-mark"><svg width="28" height="28" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z"/></svg></span>
              <span v-if="it.IndexNumber" class="poster-count">E{{ it.IndexNumber }}</span>
            </span>
            <span class="poster-title">{{ it.Name }}</span>
          </button>
        </div><button class="row-next" type="button" aria-label="向右浏览" @click="scrollRail($event, 300)">›</button></div>
      </section>
      <n-empty v-if="!stripItems.length && !latestItems.length" description="当前可见媒体库暂无视频" />
    </template>
  </main>
</template>
