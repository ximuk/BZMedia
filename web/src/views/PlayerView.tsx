import { useEffect, useRef, useState } from 'react';
import { ApiError, clearSession, formatDuration } from '../api';
import { ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate, parseRoute, useRoute } from '../router';
import type { ItemDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };
const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

export default function PlayerView() {
  const { params } = parseRoute(useRoute());
  const id = params.itemId || '';
  const [item, setItem] = useState<ItemDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [played, setPlayed] = useState(0);
  const videoRef = useRef<HTMLVideoElement>(null);
  const positionRef = useRef(0);
  const startRef = useRef(0);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError('');
    endpoints.item(id).then((res) => {
      if (!alive) return;
      setItem(res);
      const ticks = res.playbackProgress?.positionTicks || res.positionTicks || 0;
      startRef.current = ticks > 0 ? Math.round(ticks / 10000000) : 0;
      positionRef.current = startRef.current;
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载播放信息');
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [id]);

  useEffect(() => {
    if (!item) return;
    const report = async (isPaused: boolean) => {
      const seconds = Math.round(positionRef.current);
      try {
        await endpoints.progress(item.id, seconds * 10000000, isPaused);
      } catch (e) {
        if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
        notify(e instanceof ApiError ? '进度上报失败：' + e.message : '进度上报失败，播放不受影响');
      }
    };
    const timer = window.setInterval(() => {
      const video = videoRef.current;
      if (video && !video.paused && !video.ended) {
        positionRef.current = video.currentTime;
        setPlayed(video.currentTime);
        void report(false);
      }
    }, 10000);
    return () => {
      window.clearInterval(timer);
      const video = videoRef.current;
      if (video) positionRef.current = video.currentTime;
      if (positionRef.current > 0) void report(true);
    };
  }, [item]);

  if (loading) {
    return <section className='page' role='status'>正在加载播放器…</section>;
  }
  if (error || !item) {
    return <section className='page'><ErrorState title='无法打开播放器' desc={error || '媒体条目不存在'} onRetry={() => navigate('/item/' + id)} actions={<a className='btn btn-secondary' href={'#/item/' + id} onClick={link('/item/' + id)}>返回详情</a>} /></section>;
  }

  return (
    <div className='player-stage' style={{ position: 'fixed', inset: 0, zIndex: 50, background: 'var(--bg-deep)', display: 'grid', placeItems: 'center' }}>
      <a className='btn btn-secondary' href={'#/item/' + item.id} onClick={link('/item/' + item.id)} style={{ position: 'fixed', left: 'var(--space-4)', top: 'var(--space-4)', zIndex: 51 }}>← 返回详情</a>
      <video
        ref={videoRef}
        controls
        playsInline
        src={item.streamUrl}
        aria-label={item.name}
        style={{ width: '100%', height: '100%', maxHeight: '100vh', objectFit: 'contain', background: '#000' }}
        onLoadedMetadata={(e) => {
          const video = e.currentTarget;
          if (startRef.current > 0 && (!Number.isFinite(video.duration) || startRef.current < video.duration - 5)) {
            video.currentTime = startRef.current;
          }
        }}
        onTimeUpdate={(e) => { positionRef.current = e.currentTarget.currentTime; setPlayed(e.currentTarget.currentTime); }}
      />
      <span style={{ position: 'fixed', right: 'var(--space-5)', bottom: 'calc(var(--space-10) + 8px)', zIndex: 51, color: 'var(--text-muted)', fontSize: 'var(--text-xs)', background: 'var(--surface-glass)', padding: '4px 10px', borderRadius: 'var(--radius-pill)' }}>
        {item.name} · 已播放 {formatDuration(Math.round(played * 1000))}
      </span>
    </div>
  );
}
