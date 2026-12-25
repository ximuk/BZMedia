<script setup>
import { computed, ref, watch } from 'vue';

const props = defineProps({
  item: { type: Object, default: null },
  libraryName: { type: String, default: '' },
  imageUrl: { type: Function, required: true },
  refreshBusy: { type: Boolean, default: false },
  refreshError: { type: String, default: '' },
  refreshNotice: { type: String, default: '' },
});
const emit = defineEmits(['back', 'play', 'refresh']);
const imgFailed = ref(false);

watch(() => props.item, () => { imgFailed.value = false; });

const info = computed(() => {
  const it = props.item || {};
  const rows = [];
  if (it.SeriesName) rows.push(['剧名', it.SeriesName]);
  if (it.ParentIndexNumber) rows.push(['季集', 'S' + it.ParentIndexNumber + (it.IndexNumber ? 'E' + it.IndexNumber : '')]);
  if (it.ProductionYear) rows.push(['年份', String(it.ProductionYear)]);
  if (it.Container) rows.push(['格式', it.Container]);
  if (it.Size) rows.push(['大小', (Number(it.Size) / 1024 / 1024 / 1024).toFixed(2) + ' GB']);
  if (props.libraryName) rows.push(['所属库', props.libraryName]);
  return rows;
});
</script>

<template>
  <div v-if='item' class='view view-detail'>
    <div class='page-head'>
      <button class='page-back' type='button' @click='emit("back")'>‹ 返回上一页</button>
      <div class='detail-crumb'>BZMedia / {{ libraryName || '媒体库' }} / {{ item.Name }}</div>
    </div>

    <div class='detail-layout'>
      <div class='detail-cover'>
        <img
          v-if='item.HasPrimaryImage && !imgFailed'
          :src='imageUrl(item.Id)'
          :alt='item.Name'
          @error='imgFailed = true'
        />
        <div v-else class='detail-cover-fallback'>
          <span class='detail-cover-cloud' aria-hidden='true'>☁</span>
          <span>暂无封面</span>
        </div>
      </div>

      <div class='detail-info'>
        <span class='detail-kicker'>媒体详情 · MEDIA DETAIL</span>
        <h1 class='detail-title'>{{ item.Name }}</h1>
        <div class='detail-tags'>
          <span class='tag'>{{ item.Type === 'Episode' ? '剧集' : '电影' }}</span>
          <span v-if='item.ProductionYear' class='tag'>{{ item.ProductionYear }}</span>
          <span v-if='item.Container' class='tag'>{{ item.Container }}</span>
          <span v-if='libraryName' class='tag'>{{ libraryName }}</span>
        </div>
        <dl v-if='info.length' class='detail-meta-list'>
          <div v-for='row in info' :key='row[0]' class='detail-meta-row'>
            <dt>{{ row[0] }}</dt>
            <dd>{{ row[1] }}</dd>
          </div>
        </dl>
        <div class='detail-actions'>
          <button class='btn btn-primary btn-detail-play' type='button' @click='emit("play", item)'>▶ 播放</button>
          <button class='btn' type='button' :disabled='refreshBusy' @click='emit("refresh", item)'>
            {{ refreshBusy ? '刷新中…' : '刷新元数据（在线刮削）' }}
          </button>
        </div>
        <div v-if='refreshError' class='banner banner-error' role='alert' style='margin:0'>{{ refreshError }}</div>
        <div v-else-if='refreshNotice' class='banner banner-info' style='margin:0'>{{ refreshNotice }}</div>
        <p class='detail-note'>在线刮削需要后端接入外部元数据服务；未启用时刷新会返回明确提示，不影响原文件播放。</p>
      </div>
    </div>
  </div>
</template>