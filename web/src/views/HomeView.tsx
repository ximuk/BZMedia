import { useEffect, useRef, useState } from 'react';
import { ApiError, clearSession, formatBytes, formatDuration, kindLabel, savedUser } from '../api';
import { EmptyState, ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { IPlay, MARK, OrnamentIcon } from '../icons';
import { navigate } from '../router';
import type { ItemDto, SeriesGroupDto, UserDto, ViewDto } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };

function progressMs(item: ItemDto): number {
  const ticks = item.playbackProgress?.positionTicks ?? item.positionTicks ?? 0;
  return ticks > 0 ? Math.round(ticks / 10000) : 0;
}

function heroDesc(group: SeriesGroupDto, libraryName: string): string {
  if (group.overview) return group.overview.length > 120 ? group.overview.slice(0, 119) + '…' : group.overview;
  const parts: string[] = [];
  if (group.type === 'Series') parts.push(`共 ${group.childCount} 集`);
  if (group.resolution) parts.push(group.resolution);
  if (group.runTimeTicks) parts.push('单集 ' + formatDuration(Math.round(group.runTimeTicks / 10000)));
  if (group.metadataSource) parts.push('元数据 ' + group.metadataSource);
  const lib = libraryName || group.libraryName;
  if (lib) parts.push(`来自「${lib}」`);
  const size = formatBytes(group.size);
  if (size !== '—') parts.push(size);
  return parts.length ? parts.join(' · ') + '。' : '本地媒体条目，点击播放或查看详情。';
}

export default function HomeView() {
  const [libraries, setLibraries] = useState<ViewDto[]>([]);
  const [series, setSeries] = useState<SeriesGroupDto[]>([]);
  const [recent, setRecent] = useState<ItemDto[]>([]);
  const [continueItems, setContinueItems] = useState<ItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [heroIndex, setHeroIndex] = useState(0);
  const stripRef = useRef<HTMLDivElement>(null);
  const posterRef = useRef<HTMLDivElement>(null);

  const load = async () => {
    setLoading(true);
    setError('');
    try {
      const [home, cw] = await Promise.all([endpoints.home(), endpoints.continueWatching()]);
      setLibraries(home.libraries || []);
      setSeries(home.series || []);
      setRecent(home.recentlyAdded || []);
      setContinueItems(cw.items || []);
      setHeroIndex(0);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
      setError(e instanceof ApiError ? e.message : '无法加载首页内容，请检查服务是否在线');
    } finally { setLoading(false); }
  };
  useEffect(() => { void load(); }, []);

  const admin = savedUser<UserDto>()?.isAdministrator === true;
  const heroItems = series.slice(0, 4);
  const active = heroItems[heroIndex] || heroItems[0];
  const shift = (delta: number) => {
    if (heroItems.length === 0) return;
    setHeroIndex((i) => (i + delta + heroItems.length) % heroItems.length);
  };

  if (loading) {
    return (
      <section className='page' aria-busy='true' aria-label='正在加载媒体内容'>
        <div className='skeleton-preview' style={{ display: 'block', padding: 0 }}>
          <div className='skeleton-grid'>
            {Array.from({ length: 8 }, (_, i) => (
              <div className='skeleton-card' key={i}>
                <div className='skeleton-poster' /><div className='skeleton-line' /><div className='skeleton-line short' />
              </div>
            ))}
          </div>
        </div>
      </section>
    );
  }

  if (error) {
    return (
      <section className='page lux-home'>
        <ErrorState title='无法加载首页内容' desc={error} onRetry={load} />
      </section>
    );
  }

  if (libraries.length === 0 && series.length === 0 && recent.length === 0) {
    return (
      <section className='page'>
        <EmptyState
          title={admin ? '还没有媒体库' : '暂无可浏览的媒体库'}
          desc={admin ? '前往管理端「媒体库管理」添加本地目录并扫描后，即可在这里浏览媒体。' : '当前账号尚未分配可见媒体库，请联系管理员在管理控制台分配后再试。'}
          actions={admin ? (
            <>
              <a className='btn btn-primary' href='#/admin/libraries' onClick={link('/admin/libraries')}>前往媒体库管理</a>
              <button className='btn btn-secondary' type='button' onClick={load}>重新加载</button>
            </>
          ) : <button className='btn btn-primary' type='button' onClick={load}>重新加载</button>}
        />
      </section>
    );
  }

  return (
    <section className='page lux-home'>
      {active && (
        <section className='hero' aria-label='精选媒体'>
          <div className='hero-stage' aria-hidden='true'>
            <span className='hero-watermark'>BZMedia</span>
            <span className='hero-wm-sub' aria-hidden='true'></span>
          </div>
          <div className='hero-cloud' aria-hidden='true'>
            <svg width='520' height='360' viewBox='0 0 520 360' fill='none'>
              <path d='M-20 250c60-95 118-75 160-20 38-110 104-155 178-174-28 82-68 144-126 190 38-5 75 10 112 43-92 24-176 7-234-34-36 38-68 52-90 45Z' strokeWidth='1.6' className='cloud-path' />
              <path d='M-10 290c70-40 130-28 184 10 26-70 76-112 146-136-22 60-56 106-104 138 30-4 60 6 88 26-72 18-138 6-186-24-32 26-62 36-86 30Z' className='cloud-accent' strokeWidth='1' />
              <circle cx='392' cy='72' r='34' strokeWidth='1.2' className='cloud-ring' />
              <g transform='translate(326,142) scale(0.62)'><path d={MARK} fillRule='evenodd' className='hero-mark' /></g>
              <circle cx='332' cy='58' r='1.5' className='cloud-dot-b' />
            </svg>
          </div>
          <div className='hero-copy'>
            <h2 className='hero-title'>{active.name}</h2>
            <p className='hero-meta'>
              {active.productionYear || '年份未知'} <span>·</span> {active.type === 'Series' ? `剧集 · 共 ${active.childCount} 集` : '电影'}
              {(active.resolution || formatBytes(active.size) !== '—') && <> <span>·</span> {active.resolution || formatBytes(active.size)}</>}
            </p>
            <p className='hero-desc'>{heroDesc(active, '')}</p>
            <div className='hero-actions'>
              <a className='btn btn-primary' href={'#/watch/' + active.id} onClick={link('/watch/' + active.id)}><IPlay width={16} height={16} />播放</a>
              <a className='btn btn-secondary' href={'#/item/' + active.id} onClick={link('/item/' + active.id)}>查看详情</a>
            </div>
          </div>
          <div className='hero-controls'>
            <button className='hero-arrow' type='button' aria-label='上一条精选' onClick={() => shift(-1)}>‹</button>
            <div className='hero-dots' role='tablist' aria-label='精选切换'>
              {heroItems.map((it, i) => (
                <button key={it.groupId} className='hero-dot' type='button' role='tab' aria-label={`第 ${i + 1} 条`} aria-selected={i === heroIndex} onClick={() => setHeroIndex(i)} />
              ))}
            </div>
            <button className='hero-arrow' type='button' aria-label='下一条精选' onClick={() => shift(1)}>›</button>
          </div>
        </section>
      )}

      {libraries.length > 0 && (
        <section className='home-section' aria-labelledby='sec-libs'>
          <div className='section-head'><h2 id='sec-libs'>我的媒体库</h2><div className='section-meta'><span className='section-sub'>{libraries.length} 个库</span><a className='section-link' href='#/library' onClick={link('/library')}>全部媒体 <span aria-hidden='true'>→</span></a></div></div>
          <div className='lib-grid'>
            {libraries.map((lib, i) => (
              <a key={lib.id} className='lib-card' href={'#/library/' + lib.id} onClick={link('/library/' + lib.id)}>
                <span className='lib-banner'>
                  <span className='lib-tiles' data-v={String(i % 5)}><i /><i /><i /></span>
                  <span className='lib-veil' />
                  <span className='lib-caption'><strong>{lib.name}</strong><small>{kindLabel(lib.collectionType || lib.kind)} · {lib.itemCount} 项</small></span>
                </span>
              </a>
            ))}
          </div>
        </section>
      )}

      {continueItems.length > 0 && (
        <section className='home-section' aria-labelledby='sec-continue'>
          <div className='section-head'><h2 id='sec-continue'>继续观看 <a className='head-chevron' href='#/history' onClick={link('/history')} aria-label='查看全部观看记录'>›</a></h2><div className='section-meta'><span className='section-sub'>共 {continueItems.length} 项</span><a className='section-link' href='#/history' onClick={link('/history')}>全部记录 <span aria-hidden='true'>→</span></a></div></div>
          <div className='rail'>
            <div className='rail-track strip-track' ref={stripRef}>
              {continueItems.map((item, i) => {
                const watched = progressMs(item);
                return (
                  <a key={item.id} className='strip-card' href={'#/item/' + item.id} onClick={link('/item/' + item.id)}>
                    <span className='strip-art' data-v={String(i % 5)}>
                      {item.imageUrl && <img src={item.imageUrl} alt='' loading='lazy' style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', objectFit: 'cover' }} />}
                      <span className='strip-veil' />
                      <span className='strip-badge'>{watched > 0 ? '已观看 ' + formatDuration(watched) : '继续观看'}</span>
                    </span>
                    <span className='strip-title'>{item.name}</span>
                    <span className='strip-sub'>{(item.seriesName || kindLabel(item.type)) + (watched > 0 ? ' · 已观看 ' + formatDuration(watched) : '')}</span>
                  </a>
                );
              })}
            </div>
            <button className='row-next' type='button' aria-label='向右浏览继续观看' onClick={() => stripRef.current?.scrollBy({ left: 320, behavior: 'smooth' })}>›</button>
          </div>
        </section>
      )}

      {series.length > 0 && (
        <section className='home-section' aria-labelledby='sec-new'>
          <div className='section-head'><h2 id='sec-new'>最新更新 <a className='head-chevron' href='#/library' onClick={link('/library')} aria-label='查看全部媒体'>›</a></h2><div className='section-meta'><span className='section-sub'>最近索引的 {series.length} 部作品</span><a className='section-link' href='#/library' onClick={link('/library')}>完整列表 <span aria-hidden='true'>→</span></a></div></div>
          <div className='rail'>
            <div className='rail-track poster-track' ref={posterRef}>
              {series.map((group, i) => (
                <a key={group.groupId} className='poster-card' href={'#/item/' + group.id} onClick={link('/item/' + group.id)}>
                  <span className='poster-art' data-v={String(i % 5)}>
                    {group.imageUrl ? (
                      <img src={group.imageUrl} alt='' loading='lazy' style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', objectFit: 'cover' }} />
                    ) : <span className='poster-mark' aria-hidden='true'><OrnamentIcon size={28} /></span>}
                    <span className='poster-count'>{group.type === 'Series' ? group.childCount + ' 集' : '电影'}</span>
                  </span>
                  <span className='poster-title'>{group.name}</span>
                  <span className='poster-sub'>{[group.productionYear, group.resolution].filter(Boolean).join(' · ')}</span>
                </a>
              ))}
            </div>
            <button className='row-next' type='button' aria-label='向右浏览最新更新' onClick={() => posterRef.current?.scrollBy({ left: 320, behavior: 'smooth' })}>›</button>
          </div>
        </section>
      )}
    </section>
  );
}
