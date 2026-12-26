import { useEffect, useState, type ReactNode } from 'react';
import { clearSession, ApiError } from '../api';
import { endpoints } from '../endpoints';
import { navigate, parseRoute, useRoute } from '../router';
import { ThemeSwitcher } from '../theme';
import type { UserDto, ViewDto } from '../types';
import {
  IActivity, IGrid, IHistory, IHome, ILogout, IRefresh, ISearch, ISettings, IStar, IUsers, MarkIcon,
} from '../icons';

const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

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

export default function AppShell({ user, onLogout, children }: { user: UserDto; onLogout: () => void; children: ReactNode }) {
  const route = useRoute();
  const { path } = parseRoute(route);
  const [libraries, setLibraries] = useState<ViewDto[]>([]);
  const [toast, setToast] = useState('');
  const [quickSearch, setQuickSearch] = useState('');
  const [scanning, setScanning] = useState(false);

  useEffect(() => {
    const handler = (e: Event) => {
      const message = (e as CustomEvent<string>).detail;
      setToast(message);
      window.setTimeout(() => setToast((cur) => (cur === message ? '' : cur)), 2800);
    };
    window.addEventListener('bz-toast', handler);
    return () => window.removeEventListener('bz-toast', handler);
  }, []);

  useEffect(() => {
    endpoints.libraries().then((res) => setLibraries(res.items)).catch(() => setLibraries([]));
  }, [user.id]);

  const rescan = async () => {
    if (!user.isAdministrator || scanning) return;
    setScanning(true);
    try {
      const res = await endpoints.triggerScan();
      notify(`扫描完成，共 ${res.items} 个媒体文件`);
      endpoints.libraries().then((r) => setLibraries(r.items)).catch(() => {});
      window.dispatchEvent(new CustomEvent('bz-refresh'));
    } catch (e) {
      notify(e instanceof ApiError ? e.message : '扫描失败');
    } finally { setScanning(false); }
  };

  const logout = async () => {
    try { await endpoints.logout(); } catch { /* 忽略网络错误 */ }
    clearSession();
    onLogout();
    navigate('/login');
  };

  const nav = (target: string, label: string, icon: ReactNode, active: boolean, count?: number) => (
    <a className={'bz-nav-item' + (active ? ' active' : '')} href={'#' + target} onClick={(e) => { e.preventDefault(); navigate(target); }}>
      {icon}<span>{label}</span>{count !== undefined && <span className="nav-count">{count}</span>}
    </a>
  );

  const meta = titleFor(path);
  const adminActive = path.startsWith('/admin');

  return (
    <div className="app-shell">
      <ThemeSwitcher />
      <aside className="bz-sidebar" aria-label="侧边导航">
        <a className="bz-brand" href="#/" onClick={(e) => { e.preventDefault(); navigate('/'); }}>
          <span className="bz-mark"><MarkIcon size={22} /></span>
          <span><strong>BZMedia</strong><small>个人媒体中心</small></span>
        </a>
        <button className="bz-side-search" type="button" onClick={() => navigate('/search')}>
          <ISearch /><span>搜索媒体…</span><kbd>/</kbd>
        </button>
        <div className="bz-nav-group">
          <span className="bz-nav-title">浏览</span>
          {nav('/', '首页', <IHome />, path === '/')}
          {nav('/favorites', '收藏', <IStar />, path === '/favorites')}
          {nav('/history', '观看历史', <IHistory />, path === '/history')}
        </div>
        <div className="bz-nav-group">
          <span className="bz-nav-title">媒体库</span>
          {nav('/library', '全部媒体库', <IGrid />, path === '/library')}
          {libraries.map((lib) => nav('/library/' + lib.id, lib.name, <IGrid />, path === '/library/:id' && parseRoute(route).params.libraryId === lib.id, lib.itemCount))}
        </div>
        <div className="bz-nav-group">
          <span className="bz-nav-title">服务端</span>
          {nav('/search', '搜索', <ISearch />, path === '/search')}
          {user.isAdministrator && nav('/admin', '管理控制台', <ISettings />, adminActive)}
          {user.isAdministrator && nav('/admin/activity', '活动记录', <IActivity />, path === '/admin/activity')}
        </div>
        <div className="bz-side-foot">
          <div className="bz-side-user">
            <span className="tb-avatar">{user.name.slice(0, 1).toUpperCase()}</span>
            <span><strong>{user.name}</strong><small>{user.isAdministrator ? '管理员' : '普通用户'}</small></span>
          </div>
          {user.isAdministrator && <button className="bz-side-btn" type="button" onClick={rescan} disabled={scanning}><IRefresh />{scanning ? '正在扫描…' : '重新扫描'}</button>}
          <button className="bz-side-btn" type="button" onClick={logout}><ILogout />退出登录</button>
        </div>
      </aside>
      <div className="app-main">
        <header className="bz-topbar">
          <h1>{meta.title}</h1>
          <span className="tb-sub">{meta.sub}</span>
          <div className="tb-actions">
            <form className="bz-toolbar" style={{ margin: 0, flex: 1, minWidth: 0 }} onSubmit={(e) => { e.preventDefault(); navigate('/search?q=' + encodeURIComponent(quickSearch)); }}>
              <input className="bz-input" style={{ flex: 1, minWidth: 0 }} type="search" placeholder="搜索片名、剧集…" value={quickSearch} onChange={(e) => setQuickSearch(e.target.value)} aria-label="搜索媒体" />
            </form>
            {user.isAdministrator && <button className="btn btn-secondary" type="button" onClick={rescan} disabled={scanning}><IRefresh /><span>{scanning ? '扫描中' : '重新扫描'}</span></button>}
            <span className="tb-user" title="当前登录账号"><span className="tb-avatar">{user.name.slice(0, 1).toUpperCase()}</span><span>{user.name}</span></span>
          </div>
        </header>
        <div className="bz-content">{children}</div>
      </div>
      <nav className="bz-tabbar" aria-label="移动端导航">
        <a className={path === '/' ? 'active' : ''} href="#/"><IHome /><span>首页</span></a>
        <a className={path.startsWith('/library') ? 'active' : ''} href="#/library"><IGrid /><span>媒体库</span></a>
        <a className={path === '/favorites' ? 'active' : ''} href="#/favorites"><IStar /><span>收藏</span></a>
        <a className={path === '/history' ? 'active' : ''} href="#/history"><IHistory /><span>历史</span></a>
        <a className={adminActive ? 'active' : ''} href={user.isAdministrator ? '#/admin' : '#/search'}>{user.isAdministrator ? <IUsers /> : <ISearch />}<span>{user.isAdministrator ? '管理' : '搜索'}</span></a>
      </nav>
      {toast && <div className="bz-toast" role="status">{toast}</div>}
    </div>
  );
}
