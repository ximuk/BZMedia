<script setup lang="ts">
import { computed, ref } from 'vue';
function kindLabel(value: string | undefined): string {
  return value === 'tvshows' ? 'TV' : value === 'mixed' ? 'MIXED' : value === 'homevideos' ? 'HOME' : 'MOVIES';
}
import OrnamentIcon from './OrnamentIcon.vue';
const props = defineProps({
  libraries: { type: Array, default: () => [] },
  items: { type: Array, default: () => [] },
  loading: { type: Boolean, default: false },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
  isAdmin: { type: Boolean, default: false },
});
const emit = defineEmits(['open-library', 'detail', 'play', 'history', 'search', 'rescan', 'admin']);
const heroIndex = ref(0);
const heroItems = computed(() => props.items.slice(0, 4));
const hero = computed(() => heroItems.value[heroIndex.value] || null);
const episodes = computed(() => props.items.filter((it) => it.Type === 'Episode'));
const continueItems = computed(() => props.items.slice(0, 8));
const newEpisodes = computed(() => (episodes.value.length ? episodes.value : props.items).slice(0, 10));
function meta(it) {
  return [it.ProductionYear, it.Type === 'Episode' ? '剧集' : '电影', it.Container].filter(Boolean).join(' · ');
}
function episodeLabel(it) {
  if (it.Type !== 'Episode') return '最新';
  return it.ParentIndexNumber ? `S${it.ParentIndexNumber}E${it.IndexNumber || 1}` : 'EP';
}
function stepHero(delta) {
  if (!heroItems.value.length) return;
  heroIndex.value = (heroIndex.value + delta + heroItems.value.length) % heroItems.value.length;
}
function scrollRail(event, delta) {
  const track = event.currentTarget.parentElement.querySelector('.rail-track');
  if (track) track.scrollBy({ left: delta, behavior: 'smooth' });
}
</script>
<template>
  <main class="page">
    <div :data-state="loading ? 'loading' : (items.length ? 'default' : 'empty')">
      <div class="toast" role="status" hidden>索引已更新</div>
      <div class="skeleton-preview only-loading" aria-label="正在加载媒体库" aria-busy="true">
        <div class="skeleton-grid"><div v-for="n in 8" :key="n" class="skeleton-card"><div class="skeleton-poster"></div><div class="skeleton-line"></div><div class="skeleton-line short"></div></div></div>
      </div>
      <div class="only-empty state-box" role="status">
        <div class="state-ornament" aria-hidden="true"><OrnamentIcon :size="40" /></div>
        <h3>当前账号暂无可见媒体库</h3><p v-if="isAdmin">尚未配置媒体库目录。前往管理端「媒体库管理」添加本地目录并保存，即可自动扫描并在此浏览内容。</p><p v-else>请让管理员在管理端为本账号分配媒体库可见权限。</p>
        <div class="state-actions"><button class="btn btn-primary" type="button" :data-loading="scanBusy ? 'true' : null" @click="emit('rescan')">重新扫描</button><button v-if="isAdmin" class="btn btn-secondary" type="button" @click="emit('admin')">管理媒体库</button></div>
      </div>
      <div class="hide-on-error hide-on-empty hide-on-401">
        <section class="hero" aria-label="随机精选">
          <div class="hero-stage" aria-hidden="true"><span class="hero-watermark">白泽 media</span><span class="hero-wm-sub">BAIZE MEDIA</span></div>
          <div class="hero-cloud" aria-hidden="true"><svg width="520" height="360" viewBox="0 0 520 360" fill="none"><path d="M-20 250c60-95 118-75 160-20 38-110 104-155 178-174-28 82-68 144-126 190 38-5 75 10 112 43-92 24-176 7-234-34-36 38-68 52-90 45Z" stroke-width="1.6" class="cloud-path"/><path d="M-10 290c70-40 130-28 184 10 26-70 76-112 146-136-22 60-56 106-104 138 30-4 60 6 88 26-72 18-138 6-186-24-32 26-62 36-86 30Z" class="cloud-accent" stroke-width="1"/><circle cx="392" cy="72" r="34" stroke-width="1.2" class="cloud-ring"/><g transform="translate(326,142) scale(0.62)"><path fill-rule="evenodd" d="M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z" class="hero-mark"/></g><circle cx="332" cy="58" r="1.5" class="cloud-dot-b"/></svg></div>
          <div class="hero-copy">
            <h2 class="hero-title">{{ hero ? hero.Name : '媒体标题占位' }}</h2>
            <p class="hero-meta">{{ hero ? meta(hero) : '年份 · 类型 · 评分' }}</p>
            <p class="hero-desc">{{ hero ? (hero.Overview || '此处为精选简介占位文本，用于展示通栏 Hero 的排版、行宽与视觉层次。') : '此处为精选简介占位文本，用于展示通栏 Hero 的排版、行宽与视觉层次，不代表任何具体媒体内容。' }}</p>
            <div class="hero-actions">
              <button v-if="hero" class="btn btn-primary" type="button" @click="emit('play', hero)"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m8 5 11 7-11 7V5Z" fill="currentColor"/></svg>播放</button>
              <button v-if="hero" class="btn btn-secondary" type="button" @click="emit('detail', hero)">查看详情</button>
              <button v-else class="btn btn-primary" type="button" @click="emit('rescan')">重新扫描</button>
            </div>
          </div>
          <div class="hero-controls"><button class="hero-arrow" type="button" aria-label="上一条精选" @click="stepHero(-1)">‹</button><div class="hero-dots" role="tablist" aria-label="精选切换"><button v-for="(_, i) in (heroItems.length || 4)" :key="i" class="hero-dot" type="button" :aria-label="'第 ' + (i + 1) + ' 条'" :aria-selected="heroIndex === i" @click="heroIndex = i"></button></div><button class="hero-arrow" type="button" aria-label="下一条精选" @click="stepHero(1)">›</button></div>
        </section>
        <section class="home-section" aria-labelledby="sec-libs">
          <div class="section-head"><div><h2 id="sec-libs">我的媒体库</h2><span class="section-sub">{{ libraries.length ? '共 ' + libraries.length + ' 个可见媒体库' : '横幅网格布局占位' }}</span></div><button class="section-link" type="button" @click="emit('open-library', '')">管理媒体库 <span aria-hidden="true">→</span></button></div>
          <div class="lib-grid">
            <button v-for="(lib, i) in libraries" :key="lib.Id" class="lib-card" type="button" @click="emit('open-library', lib.Id)"><span class="lib-banner"><span class="lib-tiles" :data-v="i % 5"><i></i><i></i><i></i></span><span class="lib-veil"></span><span class="lib-caption"><strong>{{ lib.Name }}</strong><small>{{ kindLabel(lib) }}</small></span></span><span class="lib-name">{{ lib.Name }}</span></button>
          </div>
        </section>
        <section class="home-section" aria-labelledby="sec-continue">
          <div class="section-head"><div><h2 id="sec-continue">继续观看 <button class="head-chevron" type="button" aria-label="查看全部观看记录" @click="emit('history')">›</button></h2><span class="section-sub">横向卡片行布局占位</span></div><button class="section-link" type="button" @click="emit('history')">全部记录 <span aria-hidden="true">→</span></button></div>
          <div class="rail"><div class="rail-track strip-track">
            <button v-for="(it, i) in continueItems" :key="it.Id" class="strip-card" type="button" @click="emit('detail', it)"><span class="strip-art" :data-v="i % 5"><span class="strip-veil"></span><span class="strip-badge">{{ it.Type === 'Episode' ? '剧集' : '电影' }}</span></span><span class="strip-title">{{ it.Name }}</span><span class="strip-sub">{{ meta(it) }}</span></button>
          </div><button class="row-next" type="button" aria-label="向右浏览继续观看" @click="scrollRail($event, 320)">›</button></div>
        </section>
        <section class="home-section" aria-labelledby="sec-new">
          <div class="section-head"><div><h2 id="sec-new">最新更新剧集 <button class="head-chevron" type="button" aria-label="查看全部剧集" @click="emit('open-library', '')">›</button></h2><span class="section-sub">横向海报行布局占位</span></div><button class="section-link" type="button" @click="emit('open-library', '')">完整列表 <span aria-hidden="true">→</span></button></div>
          <div class="rail"><div class="rail-track poster-track">
            <button v-for="(it, i) in newEpisodes" :key="it.Id" class="poster-card" type="button" @click="emit('detail', it)"><span class="poster-art" :data-v="i % 5"><span class="poster-mark" aria-hidden="true"><OrnamentIcon :size="28" /></span><span class="poster-count">{{ episodeLabel(it) }}</span></span><span class="poster-title">{{ it.Name }}</span></button>
          </div><button class="row-next" type="button" aria-label="向右浏览最新剧集" @click="scrollRail($event, 320)">›</button></div>
        </section>
      </div>
    </div>
  </main>
</template>