import { useEffect, useState } from 'react';
import { ApiError, clearSession, formatBytes, formatDate, formatDuration, kindLabel } from '../api';
import MediaCard from '../components/MediaCard';
import { ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { IHeart, IPlay } from '../icons';
import { navigate, parseRoute, useRoute } from '../router';
import type { ItemDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };
const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

export default function DetailView() {
  const { params } = parseRoute(useRoute());
  const id = params.itemId || '';
  const [item, setItem] = useState<ItemDto | null>(null);
  const [similar, setSimilar] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [favBusy, setFavBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError('');
    Promise.all([endpoints.item(id), endpoints.similar(id)]).then(([detail, sim]) => {
      if (!alive) return;
      setItem(detail);
      setSimilar(sim.items || []);
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载媒体详情');
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [id]);

  const toggleFav = async () => {
    if (!item || favBusy) return;
    setFavBusy(true);
    try {
      if (item.isFavorite) await endpoints.unfavorite(item.id);
      else await endpoints.favorite(item.id, true);
      const next = !item.isFavorite;
      setItem({ ...item, isFavorite: next });
      notify(next ? `已收藏「${item.name}」` : `已取消收藏「${item.name}」`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      notify(e instanceof ApiError ? e.message : '收藏操作失败');
    } finally { setFavBusy(false); }
  };

  if (loading) {
    return <section className='page' aria-busy='true'><div className='skeleton-preview' style={{ display: 'block', padding: 0 }}><div className='skeleton-grid'><div className='skeleton-card'><div className='skeleton-poster' /><div className='skeleton-line' /></div></div></div></section>;
  }
  if (error || !item) {
    return <section className='page'><ErrorState title='无法加载媒体详情' desc={error || '媒体条目不存在'} onRetry={() => navigate('/')} actions={<a className='btn btn-secondary' href='#/' onClick={link('/')}>返回首页</a>} /></section>;
  }

  const meta = [
    item.productionYear ? String(item.productionYear) : '',
    item.type === 'Episode' ? '剧集' : '电影',
    item.seriesName || '',
    item.type === 'Episode' && item.parentIndexNumber && item.indexNumber
      ? `S${String(item.parentIndexNumber).padStart(2, '0')}E${String(item.indexNumber).padStart(2, '0')}`
      : '',
    formatBytes(item.size),
    item.container || '',
  ].filter(Boolean).join(' · ');
  const watched = item.playbackProgress?.positionTicks || item.positionTicks || 0;
  const gradId = 'detailCloud-' + item.id.replace(/[^a-zA-Z0-9_-]/g, '');

  return (
    <section className='page'>
      <div className='surface' style={{ display: 'grid', gridTemplateColumns: 'minmax(180px, 260px) minmax(0, 1fr)', gap: 'var(--space-8)', padding: 'var(--space-8)', alignItems: 'start' }}>
        <div className='media-card' style={{ width: 'min(100%, 260px)' }}>
          <div className='mc-poster'>
            {item.imageUrl ? (
              <img src={item.imageUrl} alt={item.name} style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }} />
            ) : (
              <svg className='mc-fallback' viewBox='0 0 160 225' preserveAspectRatio='xMidYMid meet' aria-hidden='true'>
                <defs><linearGradient id={gradId} x1='0' y1='0' x2='1' y2='1'><stop offset='0' className='fb-s1' /><stop offset='1' className='fb-s2' /></linearGradient></defs>
                <rect width='160' height='225' fill={`url(#${gradId})`} />
                <path d='M-10 166c26-38 49-30 66-8 16-45 43-64 74-72-12 34-28 60-52 79 16-2 31 4 46 18-38 10-72 3-94-14-15 16-28 21-40 17Z' fill='none' className='fb-cloud' strokeWidth='2' />
                <circle cx='130' cy='40' r='10' fill='none' className='fb-seal' strokeWidth='1.4' />
              </svg>
            )}
            <span className='mc-type'>{item.type === 'Episode' ? '剧集' : '电影'}</span>
          </div>
        </div>
        <div style={{ minWidth: 0 }}>
          <span style={{ fontSize: 'var(--text-xs)', color: 'var(--accent)', letterSpacing: '.06em' }}>{kindLabel(item.type)}</span>
          <h1 style={{ margin: 'var(--space-2) 0', fontFamily: 'var(--font-display)', fontSize: 'var(--text-2xl)', letterSpacing: '.02em' }}>{item.name}</h1>
          <p style={{ margin: 0, color: 'var(--text-muted)', fontSize: 'var(--text-sm)' }}>{meta || '暂无元信息'}</p>
          {item.updatedAt && <p style={{ margin: 'var(--space-2) 0 0', color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>索引更新于 {formatDate(item.updatedAt)}</p>}
          {watched > 0 && <p style={{ margin: 'var(--space-2) 0 0', color: 'var(--text-secondary)', fontSize: 'var(--text-xs)' }}>上次观看至 {formatDuration(Math.round(watched / 10000))}{item.playbackProgress?.updatedAt ? ' · ' + formatDate(item.playbackProgress.updatedAt) : ''}</p>}
          <div style={{ display: 'flex', gap: 'var(--space-3)', flexWrap: 'wrap', marginTop: 'var(--space-6)' }}>
            <a className='btn btn-primary' href={'#/watch/' + item.id} onClick={link('/watch/' + item.id)}><IPlay width={16} height={16} />播放</a>
            <button className='btn btn-secondary' type='button' onClick={() => void toggleFav()} disabled={favBusy} aria-pressed={item.isFavorite}>
              <IHeart width={16} height={16} />{item.isFavorite ? '已收藏' : '收藏'}
            </button>
            <a className='btn btn-ghost' href='#/' onClick={link('/')}>返回首页</a>
          </div>
        </div>
      </div>
      {similar.length > 0 && (
        <section className='home-section' style={{ marginTop: 'var(--space-8)' }}>
          <div className='section-head'><div><h2>相似推荐</h2><span className='section-sub'>共 {similar.length} 项</span></div></div>
          <div className='card-grid'>{similar.map((s) => <MediaCard key={s.id} item={s} />)}</div>
        </section>
      )}
    </section>
  );
}
