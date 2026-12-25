<script setup>
defineProps({ size: { type: [Number, String], default: 40 } });
</script>
<template>
  <svg :width="size" :height="size" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true">
    <path fill-rule="evenodd" d="M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z" />
  </svg>
</template>