<script setup>
import HeroCarousel from './HeroCarousel.vue';
import MediaCard from './MediaCard.vue';

defineProps({
  sections: { type: Array, default: () => [] },
  heroPool: { type: Array, default: () => [] },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['play', 'detail', 'open-library', 'rescan', 'open-admin']);
</script>

<template>
  <div class='view view-discover'>
    <HeroCarousel
      v-if='heroPool.length'
      :items='heroPool'
      :image-url='imageUrl'
      @play='emit("play", $event)'
      @detail='emit("detail", $event)'
    />

    <div v-if='!sections.length || sections.every((s) => !s.items.length)' class='empty empty-discover'>
      <div class='empty-mark' aria-hidden='true'>☁</div>
      <p class='empty-title'>媒体库还没有视频</p>
      <p class='empty-text'>将视频文件放入 <code>media/movies</code> 或 <code>media/tv</code>（以 config.toml 配置为准），再点「重新扫描」建立索引。</p>
      <div class='empty-actions'>
        <button class='btn btn-primary' type='button' :disabled='scanBusy' @click='emit("rescan")'>
          {{ scanBusy ? '扫描中…' : '重新扫描' }}
        </button>
        <button class='btn' type='button' @click='emit("open-admin", "library")'>查看媒体库配置</button>
      </div>
    </div>

    <template v-else>
      <div class='discover-heading'>
        <span class='discover-heading-mark' aria-hidden='true'></span>
        <h2>按媒体库浏览</h2>
        <span class='discover-heading-sub'>LIBRARY COLLECTIONS</span>
      </div>
      <section v-for='sec in sections' :key='sec.id' class='library-section'>
        <div class='library-section-head'>
          <div class='library-section-title'>
            <span class='library-section-mark' aria-hidden='true'></span>
            <h3>{{ sec.name }}</h3>
            <span class='library-section-count'>{{ sec.items.length }} 项</span>
          </div>
          <button class='library-section-link' type='button' @click='emit("open-library", sec.id)'>完整列表 ›</button>
        </div>
        <div v-if='sec.items.length' class='grid'>
          <MediaCard
            v-for='item in sec.items'
            :key='item.Id'
            :item='item'
            :image-url='imageUrl'
            @open='emit("detail", $event)'
          />
        </div>
        <p v-else class='library-section-empty'>该媒体库暂无视频，放入文件后重新扫描即可显示。</p>
      </section>
    </template>
  </div>
</template>