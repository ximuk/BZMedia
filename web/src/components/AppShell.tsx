import { useEffect, useState, type ReactNode } from 'react';
import { MarkIcon } from '../icons';
import { navigate, parseRoute, useRoute } from '../router';

const NAV_ITEMS = [
  { key: '/', label: '首页', href: '/' },
  { key: '/library', label: '媒体库', href: '/library' },
  { key: '/favorites', label: '收藏', href: '/favorites' },
  { key: '/history', label: '历史', href: '/history' },
  { key: '/search', label: '搜索', href: '/search' },
];

function isActive(key: string, path: string): boolean {
  if (key === '/library') return path === '/library' || path === '/library/:id';
  return path === key;
}

function titleFor(path: string): { title: string; sub: string } {
  switch (path) {
    case '/': return { title: '发现首页', sub: '精选、最近更新与继续观看' };
    case '/library': case '/library/:id': return { title: '媒体库', sub: '按库浏览本地媒体内容' };
    case '/favorites': return { title: '我的收藏', sub: '已标记的影片与剧集' };
    case '/history': return { title: '观看历史', sub: '播放记录与继续观看' };
    case '/search': return { title: '搜索', sub: '按片名、文件名或剧集名查找' };
    case '/item/:id': return { title: '媒体详情', sub: '条目信息与相似推荐' };
    case '/watch/:id': return { title: '播放', sub: '本地媒体直连播放' };
    case '/admin': case '/admin/:section': return { title: 'BZMedia 控制台', sub: '媒体库、账号与服务端管理' };
    default: return { title: 'BZMedia', sub: '个人媒体中心' };
  }
}

export default function AppShell({ children }: { children: ReactNode }) {
  const route = useRoute();
  const { path } = parseRoute(route);
  const [toast, setToast] = useState('');
  const adminActive = path.startsWith('/admin');
  const meta = titleFor(path);

  useEffect(() => {
    const handler = (e: Event) => {
      const message = (e as CustomEvent<string>).detail;
      setToast(message);
      window.setTimeout(() => setToast((cur) => (cur === message ? '' : cur)), 2800);
    };
    window.addEventListener('bz-toast', handler);
    return () => window.removeEventListener('bz-toast', handler);
  }, []);

  return (
    <div className="app-shell">
      <header className="bz-header">
        <div className="bz-header-row">
          <a className="bz-brand" href="#/" aria-label="BZMedia 首页"
             onClick={(e) => { e.preventDefault(); navigate('/'); }}>
            <span className="bz-logo-mark"><MarkIcon size={20} /></span>
            <span className="bz-brand-name">BZMedia</span>
          </a>
          <nav className="bz-navbar" aria-label="顶部导航">
            {NAV_ITEMS.map((item) => {
              const active = isActive(item.key, path);
              return (
                <a key={item.key} className={'bz-nav-item' + (active ? ' active' : '')}
                   href={'#' + item.href} aria-current={active ? 'page' : undefined}
                   onClick={(e) => { e.preventDefault(); navigate(item.href); }}>
                  {item.label}
                </a>
              );
            })}
          </nav>
          <a className={'bz-account' + (adminActive ? ' active' : '')} href="#/admin/settings"
             aria-current={adminActive ? 'page' : undefined}
             onClick={(e) => { e.preventDefault(); navigate('/admin/settings'); }}>
            账号设置</a>
        </div>
      </header>
      <div className="app-main">
        {!adminActive && <div className="bz-pagebar"><h1>{meta.title}</h1><span className="tb-sub">{meta.sub}</span></div>}
        <div className="bz-content">{children}</div>
      </div>
      {toast && <div className="bz-toast" role="status">{toast}</div>}
    </div>
  );
}
