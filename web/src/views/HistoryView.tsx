import { useEffect, useState } from 'react';
import { ApiError, clearSession, formatDate, formatDuration } from '../api';
import MediaCard from '../components/MediaCard';
import { EmptyState, ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate } from '../router';
import type { ItemDto, PlaybackRecord } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };
const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

function actionLabel(action: string): string {
  switch (action.toLowerCase()) {
    case 'start': case 'play': return '开始播放';
    case 'pause': return '暂停';
    case 'resume': return '继续播放';
    case 'stop': return '停止播放';
    case 'complete': return '播放完成';
    case 'progress': return '进度更新';
    default: return action || '播放';
  }
}

export default function HistoryView() {
  const [records, setRecords] = useState<PlaybackRecord[]>([]);
  const [continueItems, setContinueItems] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError('');
    Promise.all([endpoints.watchHistory({ pageSize: 100 }), endpoints.continueWatching()]).then(([hist, cw]) => {
      if (!alive) return;
      setRecords(hist.items || []);
      setContinueItems(cw.items || []);
    }).catch((e: unknown) => {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载观看历史');
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [tick]);

  const removeContinue = async (id: string) => {
    try {
      await endpoints.removeContinueWatching(id);
      notify('已移除继续观看记录');
      setTick((n) => n + 1);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      notify(e instanceof ApiError ? e.message : '移除失败');
    }
  };

  const continueIds = new Set(continueItems.map((it) => it.id));
  const empty = records.length === 0 && continueItems.length === 0;

  return (
    <>
      <section className='page-head'><span className='eyebrow'>BZMedia · 个人</span><h1>观看历史</h1></section>
      <section className='page'>
        {loading ? (
          <div className='skeleton-preview' style={{ display: 'block', padding: 0 }} aria-busy='true'>
            <div className='skeleton-grid'>
              {Array.from({ length: 4 }, (_, i) => <div className='skeleton-card' key={i}><div className='skeleton-poster' /><div className='skeleton-line' /><div className='skeleton-line short' /></div>)}
            </div>
          </div>
        ) : error ? (
          <ErrorState title='播放记录加载失败' desc={error} onRetry={() => setTick((n) => n + 1)} actions={<a className='btn btn-secondary' href='#/' onClick={link('/')}>返回首页</a>} />
        ) : empty ? (
          <EmptyState
            title='还没有播放记录'
            desc='从发现首页或媒体库打开影片开始播放后，这里会按时间倒序显示最近看过的条目。'
            actions={<>
              <a className='btn btn-primary' href='#/' onClick={link('/')}>去发现首页</a>
              <a className='btn btn-secondary' href='#/library' onClick={link('/library')}>浏览媒体库</a>
            </>}
          />
        ) : (
          <>
            {continueItems.length > 0 && (
              <div style={{ marginBottom: 'var(--space-8)' }}>
                <div className='section-head'><div><h2>继续观看</h2><span className='section-sub'>共 {continueItems.length} 项</span></div></div>
                <div className='card-grid'>
                  {continueItems.map((item) => <MediaCard key={item.id} item={item} />)}
                </div>
              </div>
            )}
            <div className='section-head'><div><h2>最近播放</h2><span className='section-sub'>{records.length} 条记录 · 按播放时间倒序</span></div></div>
            {records.length === 0 ? (
              <p className='section-sub'>暂无播放记录条目。</p>
            ) : (
              <div className='surface bz-table-wrap'>
                <table className='bz-table'>
                  <thead><tr><th>媒体名称</th><th>动作</th><th>播放进度</th><th>时间</th><th>操作</th></tr></thead>
                  <tbody>
                    {records.map((rec) => (
                      <tr key={rec.id}>
                        <td><a href={'#/item/' + rec.item_id} onClick={link('/item/' + rec.item_id)}>{rec.item_name}</a></td>
                        <td><span className='bz-badge muted'>{actionLabel(rec.action)}</span></td>
                        <td>{rec.position_ticks > 0 ? formatDuration(Math.round(rec.position_ticks / 10000)) : '—'}</td>
                        <td>{formatDate(rec.at)}</td>
                        <td>
                          <div className='bz-actions'>
                            <a className='bz-mini-btn' href={'#/item/' + rec.item_id} onClick={link('/item/' + rec.item_id)}>详情</a>
                            {continueIds.has(rec.item_id) && <button className='bz-mini-btn danger' type='button' onClick={() => void removeContinue(rec.item_id)}>移除继续观看</button>}
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>
        )}
      </section>
    </>
  );
}
