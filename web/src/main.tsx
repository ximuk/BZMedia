import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './design/tokens.css';
import './design/tokens-themes.css';
import './design/app.css';
import './design/home.css';
import './design/library.css';
import './design/favorites.css';
import './design/history.css';
import './design/search.css';
import './design/admin.css';
import './design/login.css';
import './design/comp-topbar.css';
import './design/comp-page-head.css';
import './design/comp-media-card.css';
import './design/web.css';
import './design/lux-layout.css';
import './design/player.css';
import { ThemeProvider } from './theme';
import App from './App';

createRoot(document.getElementById('root')!).render(
  <StrictMode><ThemeProvider><App /></ThemeProvider></StrictMode>,
);
