import { computed, createApp, defineAsyncComponent, h } from 'vue';
import {
  NConfigProvider, NDialogProvider, NMessageProvider,
  darkTheme, lightTheme,
} from 'naive-ui';
import './theme.css';
import './style.css';
import { appearance } from './theme.js';

const AsyncApp = defineAsyncComponent(() => import('./App.vue'));

const palette = computed(() => {
  const s = getComputedStyle(document.documentElement);
  const get = (name, fallback) => (s.getPropertyValue(name) || fallback).trim();
  return {
    primaryColor: get('--accent', '#1d6a62'),
    primaryColorHover: get('--accent-strong', '#154f49'),
    primaryColorPressed: get('--accent-strong', '#154f49'),
    primaryColorSuppl: get('--accent', '#1d6a62'),
    bodyColor: get('--bg-base', '#f7f4ec'),
    cardColor: get('--surface-1', '#fffdf8'),
    modalColor: get('--surface-1', '#fffdf8'),
    popoverColor: get('--surface-1', '#fffdf8'),
    tableColor: get('--surface-1', '#fffdf8'),
    borderColor: get('--line-strong', 'rgba(26,54,48,.28)'),
    textColorBase: get('--text-primary', '#15302b'),
    textColor1: get('--text-primary', '#15302b'),
    textColor2: get('--text-secondary', '#2c4a43'),
    textColor3: get('--text-muted', '#4a625a'),
    borderRadius: '6px',
    borderRadiusSmall: '4px',
    fontSize: '14px',
    fontFamily: get('--font-sans', 'system-ui, sans-serif'),
  };
});

const Root = {
  setup() {
    return () => h(
      NConfigProvider,
      {
        theme: appearance.theme === 'plain' ? lightTheme : darkTheme,
        themeOverrides: { common: palette.value },
      },
      () => h(NMessageProvider, null, () => h(NDialogProvider, null, () => h(AsyncApp))),
    );
  },
};

createApp(Root).mount('#app');
