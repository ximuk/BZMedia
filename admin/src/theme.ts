import { ref } from 'vue';

export type ThemeName = 'plain' | 'star' | 'night';

export const THEMES: { name: ThemeName; label: string; title: string }[] = [
  { name: 'star', label: '星图', title: '白泽·星图' },
  { name: 'night', label: '夜卷', title: '白泽·宣纸夜卷' },
  { name: 'plain', label: '素宣', title: '浅色白泽·素宣' },
];

const KEY = 'bzmedia-theme';

function initial(): ThemeName {
  try {
    const saved = localStorage.getItem(KEY);
    if (saved === 'star' || saved === 'night' || saved === 'plain') return saved;
  } catch {
    /* 隐私模式下忽略本地存储错误 */
  }
  return 'plain';
}

export const theme = ref<ThemeName>(initial());

export function applyTheme(name: ThemeName): void {
  theme.value = name;
  document.documentElement.dataset.theme = name;
  try {
    localStorage.setItem(KEY, name);
  } catch {
    /* 忽略本地存储错误 */
  }
}

applyTheme(theme.value);
