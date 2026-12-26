import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';

export type Theme = 'plain' | 'star' | 'night';
const THEME_KEY = 'bzmedia-theme';
const ThemeContext = createContext<{ theme: Theme; setTheme: (t: Theme) => void }>({ theme: 'plain', setTheme: () => {} });

function readTheme(): Theme {
  try {
    const t = localStorage.getItem(THEME_KEY);
    if (t === 'star' || t === 'night' || t === 'plain') return t;
  } catch { /* ignore */ }
  return 'plain';
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setThemeState] = useState<Theme>(readTheme);
  useEffect(() => { document.documentElement.dataset.theme = theme; }, [theme]);
  const setTheme = (t: Theme) => {
    setThemeState(t);
    document.documentElement.dataset.theme = t;
    try { localStorage.setItem(THEME_KEY, t); } catch { /* ignore */ }
  };
  return <ThemeContext.Provider value={{ theme, setTheme }}>{children}</ThemeContext.Provider>;
}

export function useTheme() { return useContext(ThemeContext); }

export function ThemeSwitcher() {
  const { theme, setTheme } = useTheme();
  return (
    <aside className="theme-switcher" role="group" aria-label="外观切换">
      <span className="ts-label">外观</span>
      <button className="ts-btn" type="button" data-theme-target="star" aria-pressed={theme === 'star'} title="白泽·星图" onClick={() => setTheme('star')}>星图</button>
      <button className="ts-btn" type="button" data-theme-target="night" aria-pressed={theme === 'night'} title="白泽·宣纸夜卷" onClick={() => setTheme('night')}>夜卷</button>
      <button className="ts-btn" type="button" data-theme-target="plain" aria-pressed={theme === 'plain'} title="浅色白泽·素宣" onClick={() => setTheme('plain')}>素宣</button>
    </aside>
  );
}
