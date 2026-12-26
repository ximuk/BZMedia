import { useEffect, useState } from 'react';
import { ApiError, clearSession } from '../api';
import MediaCard from '../components/MediaCard';
import { EmptyState, ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate } from '../router';
import type { ItemDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };

export default function FavoritesView() {
  const [items, setItems] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError('');
    endpoints.favorites().then((res) => {
      if (alive) setItems(res.items || []);
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载收藏列表');
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [tick]);

  return (
    <>
      <section className='page-head'><span className='eyebrow'>BZMedia · 个人</span><h1>我的收藏</h1></section>
      <section className='page'>
        {loading ? (
          <div className='skeleton-preview' style={{ display: 'block', padding: 0 }} aria-busy='true'>
            <div className='skeleton-grid'>
              {Array.from({ length: 4 }, (_, i) => <div className='skeleton-card' key={i}><div className='skeleton-poster' /><div className='skeleton-line' /><div className='skeleton-line short' /></div>)}
            </div>
          </div>
        ) : error ? (
          <ErrorState title='收藏列表加载失败' desc={error} onRetry={() => setTick((n) => n + 1)} actions={<a className='btn btn-secondary' href='#/' onClick={link('/')}>返回首页</a>} />
        ) : items.length === 0 ? (
          <EmptyState
            title='还没有收藏任何内容'
            desc='在卡片或详情页点按心形即可收藏，收藏会同步到当前账号。'
            actions={<>
              <a className='btn btn-primary' href='#/' onClick={link('/')}>去发现首页</a>
              <a className='btn btn-secondary' href='#/library' onClick={link('/library')}>浏览媒体库</a>
            </>}
          />
        ) : (
          <div className='section-head'><div><h2>已收藏</h2><span className='section-sub'>共 {items.length} 项</span></div></div>
        )}
        {!loading && !error && items.length > 0 && (
          <div className='card-grid'>
            {items.map((item) => <MediaCard key={item.id} item={item} onFavorite={() => setTick((n) => n + 1)} />)}
          </div>
        )}
      </section>
    </>
  );
}
