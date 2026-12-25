<script setup>
import MediaCard from './MediaCard.vue';

defineProps({
  title: { type: String, default: '媒体库' },
  items: { type: Array, default: () => [] },
  total: { type: Number, default: 0 },
  sort: { type: String, default: 'name' },
  searchTerm: { type: String, default: '' },
  isSearch: { type: Boolean, default: false },
  imageUrl: { type: Function, required: true },
  scanBusy: { type: Boolean, default: false },
});
const emit = defineEmits(['update:sort', 'detail', 'clear-search', 'reset-filters', 'rescan', 'back']);
</script>

<template>
  <div class='view view-library'>
    <div class='page-head'>
      <button class='page-back' type='button' @click='emit("back")'>‹ 返回发现</button>
      <div class='page-head-row'>
        <h1 class='page-title'>{{ title }}<span class='page-count'>{{ total }} 项</span></h1>
        <select :value='sort' class='sort-select' aria-label='排序方式' @change='emit("update:sort", $event.target.value)'>
          <option value='name'>按名称</option>
          <option value='year'>按年份（新 → 旧）</option>
        </select>
      </div>
    </div>

    <div v-if='!items.length' class='empty'>
      <div class='empty-mark' aria-hidden='true'>☁</div>
      <template v-if='isSearch'>
        <p class='empty-title'>没有匹配「{{ searchTerm }}」的影片</p>
        <p class='empty-text'>试试更短的关键词，或切换到「全部媒体」与其他类型筛选。</p>
        <div class='empty-actions'>
          <button class='btn btn-primary' type='button' @click='emit("clear-search")'>清除搜索</button>
          <button class='btn' type='button' @click='emit("reset-filters")'>查看全部</button>
        </div>
      </template>
      <template v-else>
        <p class='empty-title'>此媒体库还没有视频</p>
        <p class='empty-text'>将视频文件放入对应目录，再点「重新扫描」建立索引。</p>
        <div class='empty-actions'>
          <button class='btn btn-primary' type='button' :disabled='scanBusy' @click='emit("rescan")'>
            {{ scanBusy ? '扫描中…' : '重新扫描' }}
          </button>
          <button class='btn' type='button' @click='emit("back")'>返回发现</button>
        </div>
      </template>
    </div>

    <div v-else class='grid'>
      <MediaCard
        v-for='item in items'
        :key='item.Id'
        :item='item'
        :image-url='imageUrl'
        @open='emit("detail", $event)'
      />
    </div>
  </div>
</template>