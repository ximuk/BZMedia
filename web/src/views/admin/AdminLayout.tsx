import { useEffect, useState, type MouseEvent, type ReactNode } from 'react';
import { ApiError, clearSession, savedUser } from '../../api';
import { IHome } from '../../icons';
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
  { keys: ['', 'dashboard'], label: '仪表盘', href: '#/admin' },
  { keys: ['libraries'], label: '媒体库', href: '#/admin/libraries' },
  { keys: ['users'], label: '用户与权限', href: '#/admin/users' },
  { keys: ['jobs'], label: '任务与日志', href: '#/admin/jobs' },
  { keys: ['activity'], label: '活动记录', href: '#/admin/activity' },
  { keys: ['settings'], label: '服务器设置', href: '#/admin/settings' },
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
      <div className="admin-head">
        <div>
          <h1>管理</h1>
          <p>BZMedia 管理控制台 · 仅管理员可访问</p>
        </div>
        {me ? <span className="bz-badge">{me.name} · 管理员</span> : null}
      </div>
      <nav className="admin-subnav" aria-label="管理端导航">
        {NAV.map((item) => {
          const active = item.keys.includes(section);
          return (
            <a
              key={item.label}
              href={item.href}
              className={active ? 'active' : ''}
              aria-current={active ? 'page' : undefined}
              onClick={(e) => go(e, item.href)}
            >
              {item.label}
            </a>
          );
        })}
      </nav>
      {state === 'loading' ? (
        <div className="state-box" style={{ marginTop: 'var(--space-6)' }}><p>正在验证管理员身份…</p></div>
      ) : state === 'denied' ? (
        <div className="state-box" style={{ marginTop: 'var(--space-6)' }} role="alert">
          <div className="state-ornament" aria-hidden="true"><IHome width={30} height={30} /></div>
          <h3>需要管理员权限</h3>
          <p>当前账号不是管理员，无法访问 BZMedia 管理端。请联系管理员提升权限后重试。</p>
          <div className="state-actions">
            <button className="btn btn-primary" type="button" onClick={() => navigate('/')}>返回首页</button>
          </div>
        </div>
      ) : state === 'error' ? (
        <div className="state-box" style={{ marginTop: 'var(--space-6)' }} role="alert">
          <h3>无法验证管理员身份</h3>
          <p>{message}</p>
          <div className="state-actions">
            <button className="btn btn-primary" type="button" onClick={() => window.location.reload()}>重新加载</button>
            <button className="btn btn-secondary" type="button" onClick={() => navigate('/')}>返回首页</button>
          </div>
        </div>
      ) : children}
    </div>
  );
}