import { useEffect, useState, type MouseEvent, type ReactNode } from 'react';
import { ApiError, clearSession, savedUser } from '../../api';
import { IActivity, IBell, IFolder, IHistory, IHome, IList, IPlugin, ISettings, IUsers } from '../../icons';
import { navigate } from '../../router';
import type { UserDto } from '../../types';
import { endpoints } from '../../endpoints';

export function toast(text: string) {
  window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));
}

export function handleAdminError(e: unknown, fallback = '操作失败，请稍后重试') {
  if (e instanceof ApiError && e.status === 401) {
    clearSession();
    navigate('/login');
    return;
  }
  toast(e instanceof Error ? e.message : fallback);
}

export function currentAdmin(): UserDto | null {
  return savedUser<UserDto>();
}

const NAV = [
  { keys: ['', 'dashboard'], label: '仪表盘', href: '#/admin', Icon: IActivity },
  { keys: ['libraries'], label: '媒体库', href: '#/admin/libraries', Icon: IFolder },
  { keys: ['plugins'], label: '插件库', href: '#/admin/plugins', Icon: IPlugin },
  { keys: ['notifications'], label: '通知', href: '#/admin/notifications', Icon: IBell },
  { keys: ['users'], label: '用户与权限', href: '#/admin/users', Icon: IUsers },
  { keys: ['jobs'], label: '任务与日志', href: '#/admin/jobs', Icon: IList },
  { keys: ['activity'], label: '活动记录', href: '#/admin/activity', Icon: IHistory },
  { keys: ['settings'], label: '服务器设置', href: '#/admin/settings', Icon: ISettings },
];

export default function AdminLayout({ section, children }: { section: string; children: ReactNode }) {
  const [state, setState] = useState<'loading' | 'ok' | 'denied' | 'error'>('loading');
  const [message, setMessage] = useState('');
  const [me, setMe] = useState<UserDto | null>(() => savedUser<UserDto>());

  useEffect(() => {
    let alive = true;
    endpoints.me().then((user) => {
      if (!alive) return;
      setMe(user);
      setState(user.isAdministrator ? 'ok' : 'denied');
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) {
        clearSession();
        navigate('/login');
        return;
      }
      setMessage(e instanceof Error ? e.message : '无法验证管理员身份');
      setState('error');
    });
    return () => { alive = false; };
  }, []);

  function go(e: MouseEvent<HTMLAnchorElement>, href: string) {
    e.preventDefault();
    navigate(href.replace(/^#/, ''));
  }

  return (
    <div className="bz-admin-page">
      <aside className="admin-sidebar" aria-label="管理端导航">
        <div className="admin-sidebar-head">
          <span className="admin-sidebar-mark"><IActivity width={18} height={18} /></span>
          <div><strong>BZMedia 控制台</strong><small>服务器管理</small></div>
        </div>
        <nav className="admin-sidebar-nav">
          {NAV.map(({ keys, label, href, Icon }) => {
            const active = keys.includes(section);
            return (
              <a key={label} href={href} className={'admin-side-link' + (active ? ' active' : '')}
                 aria-current={active ? 'page' : undefined} onClick={(e) => go(e, href)}>
                <Icon width={16} height={16} /><span>{label}</span>
              </a>
            );
          })}
        </nav>
        {me ? <div className="admin-sidebar-foot">{me.name} · 管理员</div> : null}
      </aside>
      <main className="admin-main">
        {state === 'loading' ? (
          <div className="state-box"><p>正在验证管理员身份…</p></div>
        ) : state === 'denied' ? (
          <div className="state-box" role="alert">
            <div className="state-ornament" aria-hidden="true"><IHome width={30} height={30} /></div>
            <h3>需要管理员权限</h3>
            <p>当前账号不是管理员，无法访问 BZMedia 管理端。请联系管理员提升权限后重试。</p>
            <div className="state-actions">
              <button className="btn btn-primary" type="button" onClick={() => navigate('/')}>返回首页</button>
            </div>
          </div>
        ) : state === 'error' ? (
          <div className="state-box" role="alert">
            <h3>无法验证管理员身份</h3>
            <p>{message}</p>
            <div className="state-actions">
              <button className="btn btn-primary" type="button" onClick={() => window.location.reload()}>重新加载</button>
              <button className="btn btn-secondary" type="button" onClick={() => navigate('/')}>返回首页</button>
            </div>
          </div>
        ) : children}
      </main>
    </div>
  );
}
