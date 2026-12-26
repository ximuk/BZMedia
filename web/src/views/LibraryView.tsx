import { useEffect, useMemo, useState } from 'react';
import { ApiError, clearSession, formatBytes, kindLabel, savedUser } from '../api';
import MediaCard from '../components/MediaCard';
import { EmptyState, ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate, parseRoute, useRoute } from '../router';
import type { ItemDto, UserDto, ViewDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };
type Kind = 'all' | 'Movie' | 'Episode';
type Sort = 'name' | 'year' | 'size';

export default function LibraryView() {
  const { params } = parseRoute(useRoute());
  const libraryId = params.libraryId;
  const [libraries, setLibraries] = useState<ViewDto[]>([]);
  const [items, setItems] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [kind, setKind] = useState<Kind>('all');
  const [sort, setSort] = useState<Sort>('name');
  const [keyword, setKeyword] = useState('');

  const load = async () => {
    setLoading(true);
    setError('');
    try {
      const [libs, entries] = await Promise.all([
        endpoints.libraries(),
        libraryId ? endpoints.libraryItems(libraryId, { pageSize: 500 }) : Promise.resolve(null),
      ]);
      setLibraries(libs.items || []);
      setItems(entries?.items || []);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载媒体库内容');
    } finally { setLoading(false); }
  };
  useEffect(() => { void load(); }, [libraryId]);

  const admin = savedUser<UserDto>()?.isAdministrator === true;
  const lib = libraries.find((l) => l.id === libraryId);
  const visible = useMemo(() => {
    const needle = keyword.trim().toLowerCase();
    const list = items.filter((item) => {
      if (kind !== 'all' && item.type !== kind) return false;
      if (!needle) return true;
      return item.name.toLowerCase().includes(needle)
        || (item.seriesName || '').toLowerCase().includes(needle)
        || (item.container || '').toLowerCase().includes(needle);
    });
    return list.sort((a, b) => {
      if (sort === 'year') return (b.productionYear || 0) - (a.productionYear || 0) || a.name.localeCompare(b.name, 'zh-CN');
      if (sort === 'size') return b.size - a.size || a.name.localeCompare(b.name, 'zh-CN');
      return a.name.localeCompare(b.name, 'zh-CN');
    });
  }, [items, kind, sort, keyword]);

  if (loading) {
    return (
      <section className='page' aria-busy='true'>
        <div className='skeleton-preview' style={{ display: 'block', padding: 0 }}>
          <div className='skeleton-grid'>
            {Array.from({ length: 8 }, (_, i) => (
              <div className='skeleton-card' key={i}><div className='skeleton-poster' /><div className='skeleton-line' /><div className='skeleton-line short' /></div>
            ))}
          </div>
        </div>
      </section>
    );
  }

  if (error) {
    return (
      <section className='page'>
        <ErrorState title='媒体库加载失败' desc={error} onRetry={load} actions={<a className='btn btn-secondary' href='#/' onClick={link('/')}>返回首页</a>} />
      </section>
    );
  }

  if (!libraryId) {
    return (
      <>
        <section className='page-head'><span className='eyebrow'>BZMedia · 媒体库</span><h1>媒体库</h1></section>
        <section className='page'>
          {libraries.length === 0 ? (
            <EmptyState
              title={admin ? '还没有媒体库' : '暂无可浏览的媒体库'}
              desc={admin ? '前往管理端「媒体库管理」添加本地目录并扫描后，即可在这里浏览媒体。' : '当前账号尚未分配可见媒体库，请联系管理员在管理控制台分配后再试。'}
              actions={admin ? <a className='btn btn-primary' href='#/admin/libraries' onClick={link('/admin/libraries')}>前往媒体库管理</a> : <button className='btn btn-primary' type='button' onClick={load}>重新加载</button>}
            />
          ) : (
            <div className='lib-grid'>
              {libraries.map((entry, i) => (
                <a key={entry.id} className='lib-card' href={'#/library/' + entry.id} onClick={link('/library/' + entry.id)}>
                  <span className='lib-banner'>
                    <span className='lib-tiles' data-v={String(i % 5)}><i /><i /><i /></span>
                    <span className='lib-veil' />
                    <span className='lib-caption'><strong>{entry.name}</strong><small>{kindLabel(entry.collectionType || entry.kind)} · {entry.itemCount} 项</small></span>
                  </span>
                  <span className='lib-name'>{entry.name}</span>
                </a>
              ))}
            </div>
          )}
        </section>
      </>
    );
  }

  return (
    <>
      <section className='page-head'><span className='eyebrow'>BZMedia · 媒体库</span><h1>{lib ? lib.name : '媒体库'}</h1></section>
      <section className='page'>
        <div className='lib-toolbar'>
          <div className='chip-row' role='group' aria-label='类型筛选'>
            {([['all', '全部'], ['Movie', '电影'], ['Episode', '剧集']] as const).map(([value, label]) => (
              <button key={value} className={'chip' + (kind === value ? ' active' : '')} type='button' aria-current={kind === value ? 'true' : undefined} onClick={() => setKind(value)}>{label}</button>
            ))}
          </div>
          <div className='lib-tools'>
            <input className='bz-input' type='search' aria-label='在当前媒体库内筛选' placeholder='筛选片名、剧集…' value={keyword} onChange={(e) => setKeyword(e.target.value)} />
            <label className='lib-sort'>排序
              <select aria-label='排序方式' value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
                <option value='name'>名称 A–Z</option>
                <option value='year'>年份（新→旧）</option>
                <option value='size'>大小（大→小）</option>
              </select>
            </label>
            <span className='lib-count'>共 {visible.length} 项</span>
          </div>
        </div>
        {items.length === 0 ? (
          <EmptyState
            title='该媒体库暂无视频'
            desc='当前目录未索引到可播放文件。可在管理端确认库路径，或重新扫描目录。'
            actions={admin ? <a className='btn btn-primary' href='#/admin/libraries' onClick={link('/admin/libraries')}>管理媒体库</a> : <a className='btn btn-primary' href='#/' onClick={link('/')}>返回首页</a>}
          />
        ) : visible.length === 0 ? (
          <EmptyState
            title='没有匹配的媒体'
            desc='尝试切换类型筛选或清空搜索关键词。'
            actions={<button className='btn btn-primary' type='button' onClick={() => { setKind('all'); setKeyword(''); }}>清除筛选</button>}
          />
        ) : (
          <>
            <div className='card-grid'>
              {visible.map((item) => <MediaCard key={item.id} item={item} />)}
            </div>
            <nav className='pager' aria-label='条目统计'><span>共 {visible.length} 个媒体条目 · 大小合计 {formatBytes(visible.reduce((sum, it) => sum + (it.size || 0), 0))}</span></nav>
          </>
        )}
      </section>
    </>
  );
}
