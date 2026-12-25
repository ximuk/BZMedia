<script setup lang="ts">
import { THEMES, theme, applyTheme } from '../theme';
</script>

<template>
  <aside class="theme-switcher" role="group" aria-label="外观切换">
    <span class="ts-label">外观</span>
    <button
      v-for="item in THEMES"
      :key="item.name"
      class="ts-btn"
      type="button"
      :title="item.title"
      :aria-pressed="theme === item.name"
      @click="applyTheme(item.name)"
    >{{ item.label }}</button>
  </aside>
</template>
