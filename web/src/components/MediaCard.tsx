import { useEffect, useState, type MouseEvent } from 'react';
import { ApiError, clearSession, formatBytes, formatDuration } from '../api';
import { endpoints } from '../endpoints';
import { IHeart } from '../icons';
import { navigate } from '../router';
import type { ItemDto } from '../types';

const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

function itemSub(item: ItemDto): string {
  const parts: string[] = [];
  if (item.productionYear) parts.push(String(item.productionYear));
  if (item.seriesName) parts.push(item.seriesName);
  else if (item.type === 'Episode' && item.parentIndexNumber && item.indexNumber) {
    parts.push(`S${String(item.parentIndexNumber).padStart(2, '0')}E${String(item.indexNumber).padStart(2, '0')}`);
  }
  if (item.resolution) parts.push(item.resolution);
  if (item.runTimeTicks) parts.push(formatDuration(Math.round(item.runTimeTicks / 10000)));
  const size = formatBytes(item.size);
  if (size !== '—') parts.push(size);
  return parts.join(' · ') || '本地媒体';
}

export default function MediaCard({ item, onFavorite }: { item: ItemDto; onFavorite?: (item: ItemDto) => void }) {
  const [fav, setFav] = useState(item.isFavorite);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setFav(item.isFavorite); }, [item.id, item.isFavorite]);

  const href = '#/item/' + item.id;
  const toggle = async (e: MouseEvent<HTMLButtonElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (busy) return;
    setBusy(true);
    try {
      if (fav) await endpoints.unfavorite(item.id);
      else await endpoints.favorite(item.id, true);
      const next = !fav;
      setFav(next);
      notify(next ? `已收藏「${item.name}」` : `已取消收藏「${item.name}」`);
      onFavorite?.(item);
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) {
        clearSession();
        navigate('/login');
        return;
      }
      notify(err instanceof ApiError ? err.message : '收藏操作失败');
    } finally { setBusy(false); }
  };

  const gradId = 'mcCloud-' + item.id.replace(/[^a-zA-Z0-9_-]/g, '');
  return (
    <article className="media-card" data-fav={fav ? 'true' : 'false'}>
      <a className="mc-link" href={href} onClick={(e) => { e.preventDefault(); navigate('/item/' + item.id); }} aria-label={`查看 ${item.name} 详情`}>
        <span className="mc-poster">
          {item.imageUrl ? (
            <img src={item.imageUrl} alt="" loading="lazy" style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }} />
          ) : (
            <svg className="mc-fallback" viewBox="0 0 160 225" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
              <defs><linearGradient id={gradId} x1="0" y1="0" x2="1" y2="1"><stop offset="0" className="fb-s1" /><stop offset="1" className="fb-s2" /></linearGradient></defs>
              <rect width="160" height="225" fill={`url(#${gradId})`} />
              <path d="M-10 166c26-38 49-30 66-8 16-45 43-64 74-72-12 34-28 60-52 79 16-2 31 4 46 18-38 10-72 3-94-14-15 16-28 21-40 17Z" fill="none" className="fb-cloud" strokeWidth="2" />
              <circle cx="130" cy="40" r="10" fill="none" className="fb-seal" strokeWidth="1.4" />
            </svg>
          )}
          <span className="mc-type">{item.type === 'Episode' ? '剧集' : '电影'}</span>
        </span>
        <span className="mc-meta"><strong className="mc-title">{item.name}</strong><span className="mc-sub">{itemSub(item)}</span></span>
      </a>
      <button className="mc-fav" type="button" aria-label={(fav ? '取消收藏 ' : '收藏 ') + item.name} aria-pressed={fav} disabled={busy} onClick={toggle}>
        <IHeart width={18} height={18} />
      </button>
    </article>
  );
}