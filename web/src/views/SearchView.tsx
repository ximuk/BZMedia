import { useEffect, useState, type FormEvent } from 'react';
import { ApiError, clearSession, kindLabel, savedUser } from '../api';
import MediaCard from '../components/MediaCard';
import { EmptyState, ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate, parseRoute, useRoute } from '../router';
import type { ItemDto, UserDto, ViewDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };

export default function SearchView() {
  const route = useRoute();
  const { query } = parseRoute(route);
  const [draft, setDraft] = useState(query.get('q') || '');
  const [q, setQ] = useState(query.get('q') || '');
  const [kind, setKind] = useState('');
  const [libraryId, setLibraryId] = useState('');
  const [libraries, setLibraries] = useState<ViewDto[]>([]);
  const [items, setItems] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    const next = query.get('q') || '';
    setDraft(next);
    setQ(next);
  }, [route]);

  useEffect(() => {
    let alive = true;
    endpoints.libraries().then((res) => { if (alive) setLibraries(res.items || []); }).catch(() => { if (alive) setLibraries([]); });
    return () => { alive = false; };
  }, []);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError('');
    endpoints.search({ q, libraryId: libraryId || undefined, type: kind || undefined, pageSize: 200 }).then((res) => {
      if (alive) setItems(res.items || []);
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '搜索请求失败');
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [q, kind, libraryId, retry]);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const next = draft.trim();
    setQ(next);
    if (next) navigate('/search?q=' + encodeURIComponent(next));
  };

  const admin = savedUser<UserDto>()?.isAdministrator === true;
  const libName = libraries.find((l) => l.id === libraryId)?.name || '';

  return (
    <>
      <section className='page-head'><span className='eyebrow'>BZMedia · 发现</span><h1>搜索</h1></section>
      <section className='page'>
        <form className='search-bar' onSubmit={submit}>
          <svg className='search-icon' width='20' height='20' viewBox='0 0 24 24' fill='none' aria-hidden='true'><circle cx='10.5' cy='10.5' r='6.5' stroke='currentColor' strokeWidth='1.7' /><path d='m15.5 15.5 5 5' stroke='currentColor' strokeWidth='1.7' strokeLinecap='round' /></svg>
          <input type='search' aria-label='搜索媒体' value={draft} onChange={(e) => setDraft(e.target.value)} placeholder='输入片名、剧集名或文件名关键词…' autoComplete='off' />
          <button className='btn btn-primary' type='submit'>搜索</button>
        </form>
        <div className='search-filters'>
          <div className='chip-row' role='group' aria-label='类型筛选'>
            {([['', '全部类型'], ['Movie', '电影'], ['Episode', '剧集']] as const).map(([value, label]) => (
              <button key={value || 'all'} className={'chip' + (kind === value ? ' active' : '')} type='button' aria-current={kind === value ? 'true' : undefined} onClick={() => setKind(value)}>{label}</button>
            ))}
          </div>
          <div className='chip-row' role='group' aria-label='媒体库筛选'>
            <button className={'chip' + (libraryId === '' ? ' active' : '')} type='button' aria-current={libraryId === '' ? 'true' : undefined} onClick={() => setLibraryId('')}>全部媒体库</button>
            {libraries.map((lib) => (
              <button key={lib.id} className={'chip' + (libraryId === lib.id ? ' active' : '')} type='button' aria-current={libraryId === lib.id ? 'true' : undefined} onClick={() => setLibraryId(lib.id)}>{lib.name}</button>
            ))}
          </div>
        </div>
        {loading ? (
          <div className='skeleton-preview' style={{ display: 'block', padding: 0 }} aria-busy='true'>
            <div className='skeleton-grid'>
              {Array.from({ length: 6 }, (_, i) => <div className='skeleton-card' key={i}><div className='skeleton-poster' /><div className='skeleton-line' /><div className='skeleton-line short' /></div>)}
            </div>
          </div>
        ) : error ? (
          <ErrorState title='搜索请求失败' desc={error} onRetry={() => setRetry((n) => n + 1)} actions={<a className='btn btn-secondary' href='#/' onClick={link('/')}>返回首页</a>} />
        ) : items.length === 0 ? (
          <EmptyState
            title='没有找到匹配的媒体'
            desc={q ? '当前搜索按片名、剧集名与文件名匹配，可尝试更短的关键词，或调整媒体库与类型筛选。' : '当前范围内没有可浏览的媒体条目。'}
            actions={<>
              <button className='btn btn-primary' type='button' onClick={() => { setQ(''); setDraft(''); setKind(''); setLibraryId(''); navigate('/search'); }}>清除筛选</button>
              <a className='btn btn-secondary' href='#/library' onClick={link('/library')}>浏览全部媒体</a>
              {admin && <a className='btn btn-ghost' href='#/admin/libraries' onClick={link('/admin/libraries')}>管理媒体库</a>}
            </>}
          />
        ) : (
          <>
            <div className='section-head'><div><h2>搜索结果</h2><span className='section-sub'>{q ? `关键词「${q}」· ` : ''}{libName ? `媒体库「${libName}」· ` : ''}共 {items.length} 条结果 · {kind ? kindLabel(kind) : '全部类型'}</span></div></div>
            <div className='card-grid'>
              {items.map((item) => <MediaCard key={item.id} item={item} />)}
            </div>
          </>
        )}
      </section>
    </>
  );
}
