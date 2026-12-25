<script setup>
import { computed, ref } from 'vue';

const props = defineProps({
  item: { type: Object, required: true },
  imageUrl: { type: Function, required: true },
});
const emit = defineEmits(['open']);
const imgFailed = ref(false);

const meta = computed(() => {
  const it = props.item;
  const parts = [];
  if (it.Type === 'Episode') {
    if (it.SeriesName) parts.push(it.SeriesName);
    if (it.ParentIndexNumber) parts.push('S' + it.ParentIndexNumber + (it.IndexNumber ? 'E' + it.IndexNumber : ''));
  } else {
    if (it.ProductionYear) parts.push(String(it.ProductionYear));
    if (it.Container) parts.push(it.Container);
  }
  return parts.join(' · ') || '详细信息';
});
</script>

<template>
  <button class="card" type="button" @click="emit('open', item)">
    <div class="card-poster">
      <img
        v-if="item.HasPrimaryImage && !imgFailed"
        class="card-img"
        :src="imageUrl(item.Id)"
        :alt="item.Name"
        loading="lazy"
        @error="imgFailed = true"
      />
      <span v-else>无封面</span>
    </div>
    <div class="card-body">
      <div class="card-title">{{ item.Name }}</div>
      <div class="card-meta">{{ meta }}</div>
    </div>
  </button>
</template>
