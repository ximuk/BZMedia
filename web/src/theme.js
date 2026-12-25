import { reactive } from 'vue';

export const THEME_KEY = 'bzmedia-theme';
export const THEMES = ['plain', 'star', 'night'];

function initialTheme() {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    return THEMES.includes(saved) ? saved : 'plain';
  } catch {
    return 'plain';
  }
}

export const appearance = reactive({ theme: initialTheme() });

export function applyTheme(name) {
  if (!THEMES.includes(name)) return;
  appearance.theme = name;
  document.documentElement.dataset.theme = name;
  try { localStorage.setItem(THEME_KEY, name); } catch { /* 忽略存储错误 */ }
}

applyTheme(appearance.theme);
